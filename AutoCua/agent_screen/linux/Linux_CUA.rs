//! Agent screen on Linux: a screen of its own for the agent, with no monitor,
//! kept by the app itself.
//!
//! The screen is Xvfb, the X server that keeps its screen in memory and shows
//! it on no monitor. It is a display server of its own beside your desktop
//! (Wayland or X11, any desktop): a program started on it has its windows
//! there and nowhere else.
//!
//! Shared with your desktop: the same user, files, internet and installed
//! apps. Its own: its windows, its focus, its pointer, its keyboard, its
//! clipboard and its picture. Your pointer and keyboard are another server's,
//! so nothing done on it can move or take them.
//!
//! This file only makes the Agent screen and keeps it: its folder, the key a
//! program needs to open on it, Xvfb itself, its wallpaper, its picture, the
//! list of its windows, for the scan, and the size of an app's window on it:
//! each fills the screen (`fill_windows`). Not here yet: the apps on it, its
//! film, and what the controller's tools do on it (the clicks, typed text,
//! keys). Where Xvfb comes from, and the yes it is fetched after, is Python's
//! part (agent_screen/linux/service.py). The switch_app tool, which is Rust
//! (linux/controller/tool/switch_app.rs), gets its connection to the screen
//! here (`connect`), and the list of its windows.
//!
//! This file is a part of the app's one Rust module (AutoCua.agent_native, as
//! AutoCua.agent_native.agent_screen; lib.rs names the file, Linux only), as
//! the Windows one is (agent_screen/windows/Win_CUA.rs). So nothing is built
//! at run time, and the one program started is Xvfb.
//!
//! No crates of its own: the Rust standard library, libc for Linux's own
//! calls, the module's image crate to read the wallpaper's JPEG, and pyo3 for
//! the functions Python calls (agent_screen/linux/service.py):
//!     start(xvfb, width, height)
//!                 make the Agent screen (once), give its display, its key
//!                 file and its size
//!     wallpaper(file)
//!                 show a picture as its wallpaper (with none it is black)
//!     shot()      one picture of it
//!     mark()      a number that changes whenever its pixels change
//!     windows()   its windows on show, bottom one first: place, size, app, title,
//!                 and the window a dialog belongs to
//!     running()   the key file of the one that is up, or nothing
//!     stop()      end it and take its folder away
//! One thread of the app starts Xvfb and stays for as long as it runs (`keep`).
//! A second one makes each app's window fill the screen (`fill_windows`).
//! When the app ends, however it ends, Linux ends Xvfb.
//!
//! Light. Seen on Ubuntu 26.04 (2026-12-20), at 1920x1080:
//!   - Up in about 0.1 seconds, and ended in about 0.01 (on mains power).
//!   - Xvfb holds 67 MB. Of that, 19 MB are its own alone, 8 of them the
//!     picture file; the rest is libraries it shares with other programs
//!     (see `make` for the largest).
//!   - Its wallpaper: 8 MB more in Xvfb, its one copy of it, and a quarter of
//!     a second, once, at the start (on battery). This app keeps about 4 MB
//!     of that work.
//!   - While nothing changes on it, nothing runs: in 30 seconds neither Xvfb
//!     nor this app's thread for it was woken once (0 ms of processor), with
//!     nothing on it and with a window open on it.
//!   - A picture costs Xvfb nothing, and this app 9 ms on battery: 5.5 here
//!     and the rest for Python's image. `mark` costs 2.3 ms. None is taken
//!     but when one is asked for. After its first pictures the app keeps
//!     about 14 MB, 6 for the bytes and 8 for Python's image: room the C
//!     library holds for the next one. It does not grow.
//!   - The film (service.py) while someone watches a still screen: 4% of one
//!     core on battery. With nobody watching, nothing runs for it.
//!   - The fill of its windows (seen 2026-12-29): its thread sleeps until a
//!     window opens. With three apps open it was not woken once in 20
//!     seconds, and a window that opens and closes costs it 0.3 ms.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};

/// How long Xvfb gets to come up before the start counts as lost.
const START_WAIT: Duration = Duration::from_secs(10);

/// How long Xvfb gets to end when it is asked to, and again once it is killed.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// The kind of key an X server asks of a program that connects (see `write_key`).
const KEY_KIND: &[u8] = b"MIT-MAGIC-COOKIE-1";

const NOT_STARTED: &str = "the Agent screen is not started";
const ENDED: &str = "the Agent screen has ended";

/// The Agent screen while the app has one.
struct Screen {
    /// Its folder: the key, the picture file and what Xvfb says.
    folder: PathBuf,
    /// Its name as an X display (":2").
    display: String,
    /// The file that holds its key.
    key: PathBuf,
    /// The key itself, for this app's own connection to it (`open_x`).
    secret: [u8; 16],
    /// Xvfb's picture file: the screen's pixels as they are now.
    pixels: PathBuf,
    layout: Layout,
    program: Arc<Program>,
}

/// Where the pixels are in the picture file (see `read_layout`).
#[derive(Clone, Copy)]
struct Layout {
    /// The place of the first pixel's first byte.
    start: u64,
    width: usize,
    height: usize,
    /// The bytes of one row.
    row: usize,
    /// A pixel's four bytes are blue, green, red, unused. Else: unused, red, green, blue.
    blue_first: bool,
}

/// Xvfb as a program of this app.
struct Program {
    id: libc::pid_t,
    /// The process that started it. A copy of the app made by fork has this
    /// record too, and Xvfb is not that copy's to end.
    owner: libc::pid_t,
    /// Set by `keep` once it has ended, under this lock: while it is not set,
    /// `id` is still Xvfb's own.
    ended: Mutex<bool>,
    told: Condvar,
}

static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

/// What a lock guards, also after a thread that held it panicked: each value
/// here is whole after every step.
fn hold<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Program {
    fn has_ended(&self) -> bool {
        *hold(&self.ended)
    }

    /// End Xvfb: asked first, so that it takes its socket and its picture file
    /// away itself, and killed if it does not go. False in a copy of the app
    /// made by fork, where nothing is done.
    fn end(&self) -> bool {
        if unsafe { libc::getpid() } != self.owner {
            return false;
        }
        let mut ended = hold(&self.ended);
        for signal in [libc::SIGTERM, libc::SIGKILL] {
            if *ended {
                break;
            }
            // By its id, and never another program's: until `ended` is set
            // Xvfb is still in the process table under it (see `keep`).
            unsafe { libc::kill(self.id, signal) };
            ended = match self.told.wait_timeout_while(ended, STOP_WAIT, |ended| !*ended) {
                Ok((ended, _)) => ended,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        true
    }
}

/// The Agent screen's folder, made for this user alone: in the user's runtime
/// folder, which only this user can open and which is kept in memory. Xvfb
/// writes every change of the screen into the picture file there, and on a
/// disk that would be written out again and again. With no runtime folder it
/// is the temp folder, which may be a disk.
fn make_folder() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    // mkdtemp puts six letters of its own in place of the X, and makes the
    // folder for this user only (mode 0700).
    let mut name = base.join("autocua-agent-screen-XXXXXX").into_os_string().into_vec();
    name.push(0);
    if unsafe { libc::mkdtemp(name.as_mut_ptr().cast()) }.is_null() {
        return Err(format!("the Agent screen's folder could not be made in {}: {}",
                           base.display(), io::Error::last_os_error()));
    }
    name.pop();
    Ok(PathBuf::from(OsString::from_vec(name)))
}

/// The Agent screen's key, written to a file only this user can read: Xvfb
/// lets a program in only when it shows this key, and a program finds it by
/// XAUTHORITY. Without one, Xvfb lets in every program of every user of this
/// computer, which could then read the screen and type on it (seen: with the
/// key, a program that does not have it is refused).
///
/// The file is one entry in the X authority format: five fields, each a
/// 2-byte length and its bytes, but for the first, a bare number. That one,
/// 65535, with the two empty fields after it, says "for any display", so the
/// key needs no display number in it. Gives back the key.
fn write_key(file: &Path) -> Result<[u8; 16], String> {
    let written = || -> io::Result<[u8; 16]> {
        let mut key = [0u8; 16];
        File::open("/dev/urandom")?.read_exact(&mut key)?;
        let mut entry = 0xFFFFu16.to_be_bytes().to_vec();
        for part in [&b""[..], &b""[..], KEY_KIND, &key[..]] {
            entry.extend_from_slice(&(part.len() as u16).to_be_bytes());
            entry.extend_from_slice(part);
        }
        OpenOptions::new().write(true).create_new(true).mode(0o600).open(file)?.write_all(&entry)?;
        Ok(key)
    };
    written().map_err(|why| format!("the Agent screen's key could not be written: {why}"))
}

/// Starts Xvfb, and stays for as long as it runs: this thread's whole job.
///
/// Linux ends Xvfb (SIGTERM) when its parent goes: that is asked for between
/// fork and exec (PR_SET_PDEATHSIG). It covers the app being killed, where
/// `stop` never runs. To Linux the parent is the thread that started it, not
/// the app, so that thread must not end while Xvfb runs: an agent run's own
/// thread ends with the run. So this thread, which only waits.
///
/// Xvfb gets a session of its own: Ctrl+C in a terminal run reaches the agent
/// alone, and the Agent screen stays up for the next run.
fn keep(mut command: Command, write_end: OwnedFd, tell: Sender<Result<Arc<Program>, String>>) {
    let passed = write_end.as_raw_fd();
    let app = unsafe { libc::getpid() };
    // Run in the new process before it becomes Xvfb: only calls that are safe
    // between fork and exec.
    unsafe {
        command.pre_exec(move || {
            libc::setsid();
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong) != 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() != app {
                libc::_exit(0); // the app ended meanwhile: nobody is left whose end would end this
            }
            // The pipe's ends close on exec. This one is Xvfb's to write its display number into.
            if libc::fcntl(passed, libc::F_SETFD, 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let started = command.spawn();
    // Xvfb has its own copies now: the reader sees the pipe close if it ends.
    drop(write_end);
    drop(command);
    let mut child = match started {
        Ok(child) => child,
        Err(why) => {
            let _ = tell.send(Err(why.to_string()));
            return;
        }
    };
    let program = Arc::new(Program { id: child.id() as libc::pid_t, owner: app, ended: Mutex::new(false), told: Condvar::new() });
    let _ = tell.send(Ok(program.clone()));
    drop(tell);
    // Its end is waited for without taking it out of the process table
    // (WNOWAIT): its id stays its own until `ended` is set below, so `end`
    // can never signal another program that was given the same id.
    loop {
        let mut state: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let waited = unsafe { libc::waitid(libc::P_PID, program.id as libc::id_t, &mut state, libc::WEXITED | libc::WNOWAIT) };
        if waited == 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            break;
        }
    }
    let mut ended = hold(&program.ended);
    let _ = child.wait(); // now it leaves the process table
    *ended = true;
    drop(ended);
    program.told.notify_all();
}

/// The display number Xvfb writes into the pipe once it is up, or nothing
/// when it ended first (its end of the pipe closed) or took too long.
fn read_number(read_end: &OwnedFd, until: Instant) -> Option<String> {
    let mut number = Vec::new();
    while !number.ends_with(b"\n") {
        let left = until.saturating_duration_since(Instant::now()).as_millis();
        let mut wait = libc::pollfd { fd: read_end.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ready = unsafe { libc::poll(&mut wait, 1, left.min(i32::MAX as u128) as libc::c_int) };
        if ready < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if ready <= 0 {
            return None;
        }
        let mut piece = [0u8; 16];
        let got = unsafe { libc::read(read_end.as_raw_fd(), piece.as_mut_ptr().cast(), piece.len()) };
        if got <= 0 {
            return None;
        }
        number.extend_from_slice(&piece[..got as usize]);
    }
    let number = String::from_utf8(number).ok()?.trim().to_string();
    (!number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit())).then_some(number)
}

/// Xvfb's last words, for an error's words.
fn said(folder: &Path) -> String {
    let said = fs::read(folder.join("log")).unwrap_or_default();
    let said = String::from_utf8_lossy(&said).split_whitespace().collect::<Vec<_>>().join(" ");
    if said.is_empty() {
        return "Xvfb said nothing".to_string();
    }
    // its last 300 characters
    let from = said.char_indices().rev().nth(299).map_or(0, |(at, _)| at);
    said[from..].to_string()
}

/// Where the pixels are in the picture file. Read once: Xvfb writes the head
/// when it starts and never changes it.
///
/// The file is an X window dump: a head of 25 numbers, 4 bytes each with the
/// high byte first, then a name, then the colour table (12 bytes an entry),
/// then the rows. Of the 25: 0 is the length of head and name, 4 and 5 the
/// width and height, 7 the byte order of a pixel, 11 the bits of a pixel, 12
/// the bytes of a row, 19 the entries of the table.
fn read_layout(pixels: &Path) -> Result<Layout, String> {
    let mut head = [0u8; 100];
    File::open(pixels)
        .and_then(|mut file| file.read_exact(&mut head))
        .map_err(|_| "the Agent screen started without its picture file".to_string())?;
    let number = |at: usize| u32::from_be_bytes([head[at * 4], head[at * 4 + 1], head[at * 4 + 2], head[at * 4 + 3]]) as usize;
    if number(11) != 32 {
        return Err(format!("the Agent screen's picture has {} bits a pixel, and 32 are read here", number(11)));
    }
    let layout = Layout {
        start: (number(0) + number(19) * 12) as u64,
        width: number(4),
        height: number(5),
        row: number(12),
        blue_first: number(7) == 0,
    };
    if layout.width == 0 || layout.height == 0 || layout.row < layout.width * 4 {
        return Err("the Agent screen's picture file does not say its size".to_string());
    }
    Ok(layout)
}

/// The socket file of an X display, by its number.
fn socket_of(number: u32) -> String {
    format!("/tmp/.X11-unix/X{number}")
}

/// The first display number nobody holds: no lock file and no socket file of
/// its number is there. Xvfb is given its number and is not left to pick one.
/// Left to pick (-displayfd with no number) it reads no lock file: it takes
/// the first number whose other socket name, the one that is no file, is free,
/// and puts its own socket file in place of the one that is there. A desktop
/// whose own X server has the file alone would lose its display to the Agent
/// screen (seen in a closed-off test; GNOME's has both names). A socket file
/// left by a server that was killed keeps its number taken until the next boot.
fn free_number() -> Result<u32, String> {
    (0..1000)
        .find(|number| !Path::new(&format!("/tmp/.X{number}-lock")).exists() && !Path::new(&socket_of(*number)).exists())
        .ok_or_else(|| "the Agent screen could not be started: no display number is free".to_string())
}

/// Makes the Agent screen in its folder, on the display number given: the
/// key, then Xvfb.
fn make(folder: &Path, xvfb: &Path, number: u32, width: u32, height: u32) -> Result<Screen, String> {
    let key = folder.join("key");
    let secret = write_key(&key)?;
    // What Xvfb says goes to a file, not a pipe: a pipe nobody reads fills up and holds Xvfb.
    let log = File::create(folder.join("log")).map_err(|why| format!("the Agent screen's folder could not be written: {why}"))?;
    let mut ends: [RawFd; 2] = [-1; 2];
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(format!("the Agent screen could not be started: {}", io::Error::last_os_error()));
    }
    let (read_end, write_end) = unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
    // GLX, the X server's part of OpenGL, is left on, as Xvfb has it by itself.
    // It is the largest thing Xvfb holds: 44 of its 67 MB are the library its
    // software OpenGL is made with (libLLVM), shared with other programs. Seen
    // without it (-extension GLX): Xvfb holds 19 MB (13 of its own, not 19),
    // is up in half the time, and GTK apps still open on it. But a program
    // that needs GLX would not run on it, so it stays.
    let mut command = Command::new(xvfb);
    command
        .arg(format!(":{number}"))
        .arg("-displayfd").arg(write_end.as_raw_fd().to_string()) // it writes its number here once it is up
        .args(["-screen", "0"]).arg(format!("{width}x{height}x24"))
        .arg("-fbdir").arg(folder) // its pixels live in a file there: the picture is read from it
        .arg("-auth").arg(&key)
        .args(["-nolisten", "tcp"]) // reached on this computer only
        .arg("-noreset") // it stays as it is when its last program closes
        .arg("-nocursor") // its own pointer is never drawn (see `picture`)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log);
    let (tell, told) = channel();
    std::thread::Builder::new()
        .name("agent-screen".to_string())
        .spawn(move || keep(command, write_end, tell))
        .map_err(|why| format!("the Agent screen could not be started: {why}"))?;
    let program = match told.recv() {
        Ok(Ok(program)) => program,
        Ok(Err(why)) => return Err(format!("the Agent screen did not start: {why}")),
        Err(_) => return Err("the Agent screen did not start: its thread ended".to_string()),
    };
    let up = read_number(&read_end, Instant::now() + START_WAIT)
        .ok_or_else(|| format!("the Agent screen did not start: {}", said(folder)))
        .and_then(|_| {
            let pixels = folder.join("Xvfb_screen0"); // Xvfb's own name for the picture file of its screen 0
            let layout = read_layout(&pixels)?;
            Ok(Screen { folder: folder.to_path_buf(), display: format!(":{number}"), key, secret, pixels, layout, program: program.clone() })
        });
    if up.is_err() {
        program.end();
    }
    up
}

/// What Python gets of a screen: its display, its key file, its width and height.
type Facts = (String, OsString, usize, usize);

impl Screen {
    fn facts(&self) -> Facts {
        (self.display.clone(), self.key.clone().into_os_string(), self.layout.width, self.layout.height)
    }
}

/// The Agent screen, made when there is none or when the one before has ended.
fn start_screen(xvfb: &Path, width: u32, height: u32) -> Result<Facts, String> {
    let mut screen = hold(&SCREEN);
    if let Some(up) = screen.as_ref() {
        if !up.program.has_ended() {
            return Ok(up.facts());
        }
    }
    if let Some(gone) = screen.take() {
        let _ = fs::remove_dir_all(&gone.folder);
    }
    let mut tries = 0;
    loop {
        let number = free_number()?;
        let folder = make_folder()?;
        match make(&folder, xvfb, number, width, height) {
            Ok(up) => {
                // From here on an app's window fills it (`fill_windows`). Where that could not be
                // set up, the screen is as good: a window then stays as its app opens it.
                let _ = watch_windows(&up.display, &up.secret, up.layout.width, up.layout.height);
                let facts = up.facts();
                *screen = Some(up);
                return Ok(facts);
            }
            Err(why) => {
                let _ = fs::remove_dir_all(&folder);
                tries += 1;
                // Another X server took the number in between (two apps that
                // start at once): its socket file is there now, and the next
                // free number is tried.
                if tries == 3 || !Path::new(&socket_of(number)).exists() {
                    return Err(why);
                }
            }
        }
    }
}

/// How many of the picture file's rows are read at once: a part of the file,
/// so the app never holds all of it (half a megabyte at 1920 wide).
const ROWS_AT_ONCE: usize = 64;

/// Where the Agent screen that is up keeps its pixels: its picture file, and
/// their layout in it.
fn view() -> Result<(PathBuf, Layout), String> {
    match hold(&SCREEN).as_ref() {
        Some(up) if !up.program.has_ended() => Ok((up.pixels.clone(), up.layout)),
        Some(_) => Err(ENDED.to_string()),
        None => Err(NOT_STARTED.to_string()),
    }
}

/// The picture file's rows, top row first, read ROWS_AT_ONCE at a time and
/// each part handed to `take` with the number of its first row. They are the
/// pixels Xvfb keeps in its picture file, so reading them asks Xvfb nothing
/// and is safe from any thread.
fn read_rows(pixels: &Path, layout: Layout, mut take: impl FnMut(usize, &[u8])) -> Result<(), String> {
    let file = File::open(pixels).map_err(|_| ENDED.to_string())?;
    let mut part = vec![0u8; layout.row * ROWS_AT_ONCE.min(layout.height)];
    let mut first = 0;
    while first < layout.height {
        let rows = &mut part[..layout.row * ROWS_AT_ONCE.min(layout.height - first)];
        file.read_exact_at(rows, layout.start + (first * layout.row) as u64).map_err(|_| ENDED.to_string())?;
        take(first, rows);
        first += ROWS_AT_ONCE;
    }
    Ok(())
}

/// Its picture as it is now, written into `picture`: its pixels, top row
/// first, three bytes each: red, green, blue. The Agent screen's own pointer
/// is not in it (-nocursor; seen without: the pointer's arrow was in the file
/// at its point).
fn fill(pixels: &Path, layout: Layout, picture: &mut [u8]) -> Result<(), String> {
    // Where red, green and blue are among a pixel's four bytes.
    let (red, green, blue) = if layout.blue_first { (2, 1, 0) } else { (1, 2, 3) };
    let across = layout.width * 3; // the bytes of one row of the picture
    read_rows(pixels, layout, |first, rows| {
        for (row, line) in rows.chunks_exact(layout.row).zip(picture[first * across..].chunks_exact_mut(across)) {
            for (pixel, colour) in row.chunks_exact(4).zip(line.chunks_exact_mut(3)) {
                colour[0] = pixel[red];
                colour[1] = pixel[green];
                colour[2] = pixel[blue];
            }
        }
    })
}

/// A number that changes whenever the screen's pixels change: a hash of them
/// in four lanes, each word mixed in by a step that can be undone, so a change
/// of one word always changes the number. Nothing is made of the pixels, so it
/// costs far less than a picture: the film asks it first.
fn mark_of(pixels: &Path, layout: Layout) -> Result<u64, String> {
    const MIX: u64 = 0x9E37_79B9_7F4A_7C15; // odd: multiplying by it can be undone
    let mut lanes = [1u64, 2, 3, 4];
    read_rows(pixels, layout, |_, rows| {
        let mut words = rows.chunks_exact(32);
        for four in &mut words {
            for (lane, word) in lanes.iter_mut().zip(four.chunks_exact(8)) {
                *lane = (*lane ^ u64::from_le_bytes(word.try_into().unwrap())).wrapping_mul(MIX);
            }
        }
        for (at, byte) in words.remainder().iter().enumerate() {
            lanes[at % 4] = (lanes[at % 4] ^ u64::from(*byte)).wrapping_mul(MIX);
        }
    })?;
    Ok(lanes.iter().fold(0, |mark, lane| mark.rotate_left(16) ^ lane))
}

// ---------------------------------------------------------------- the wallpaper

/// How long Xvfb gets for each part of the wallpaper.
const X_WAIT: Duration = Duration::from_secs(10);

// The requests the wallpaper takes, by their numbers in X's protocol.
const CHANGE_WINDOW_ATTRIBUTES: u8 = 2;
const GET_INPUT_FOCUS: u8 = 43;
const CREATE_PIXMAP: u8 = 53;
const FREE_PIXMAP: u8 = 54;
const CREATE_GC: u8 = 55;
const FREE_GC: u8 = 60;
const CLEAR_AREA: u8 = 61;
const PUT_IMAGE: u8 = 72;

/// The zero bytes that make `length` bytes a whole number of X's 4-byte words.
fn pad(length: usize) -> usize {
    (4 - length % 4) % 4
}

/// One request of X's protocol, its numbers low byte first: its number, its
/// one-byte field, its length in words, then its other fields.
pub(crate) fn request(code: u8, detail: u8, fields: &[&[u8]]) -> Vec<u8> {
    let fields = fields.concat();
    let mut ask = vec![code, detail];
    ask.extend_from_slice(&(((4 + fields.len()) / 4) as u16).to_le_bytes());
    ask.extend_from_slice(&fields);
    ask
}

/// The wallpaper's picture from its file (a JPEG), made to cover `width` x
/// `height` the way a wallpaper is: as large as it must be, its middle kept.
/// Gives back the picture (red, green and blue a pixel) and where the screen's
/// part of it starts. Each pixel is the average of the file's pixels under it
/// (`thumbnail`): a filtered resize first makes a copy of the picture in
/// floating point, 63 MB for the app's.
fn fitted(file: &Path, width: usize, height: usize) -> Result<(image::RgbImage, usize, usize), String> {
    let picture = fs::read(file)
        .map_err(|why| why.to_string())
        .and_then(|bytes| image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).map_err(|why| why.to_string()))
        .map_err(|why| format!("the wallpaper {} could not be read: {why}", file.display()))?
        .into_rgb8();
    let (wide, high) = (picture.width() as f64, picture.height() as f64);
    let scale = f64::max(width as f64 / wide, height as f64 / high);
    let (wide, high) = (((wide * scale).round() as usize).max(width), ((high * scale).round() as usize).max(height));
    let covering = image::imageops::thumbnail(&picture, wide as u32, high as u32);
    Ok((covering, (wide - width) / 2, (high - height) / 2))
}

/// A connection of this app to the Agent screen's X server, let in with its
/// key (see `write_key`), and what the server said of itself: its answer
/// after the first 8 bytes. `lost` words a connection that broke, `refused`
/// what the server said when it did not let this app in.
fn open_x(display: &str, secret: &[u8; 16], lost: &dyn Fn(io::Error) -> String, refused: &dyn Fn(&str) -> String) -> Result<(UnixStream, Vec<u8>), String> {
    let number = display.trim_start_matches(':').parse::<u32>().map_err(|_| NOT_STARTED.to_string())?;
    let mut x = UnixStream::connect(socket_of(number)).map_err(lost)?;
    x.set_read_timeout(Some(X_WAIT)).and_then(|_| x.set_write_timeout(Some(X_WAIT))).map_err(lost)?;

    // Hello: numbers low byte first ('l'), protocol 11.0, and the key (see `write_key`).
    let mut hello = vec![b'l', 0, 11, 0, 0, 0];
    hello.extend_from_slice(&(KEY_KIND.len() as u16).to_le_bytes());
    hello.extend_from_slice(&(secret.len() as u16).to_le_bytes());
    hello.extend_from_slice(&[0, 0]);
    hello.extend_from_slice(KEY_KIND);
    hello.resize(hello.len() + pad(KEY_KIND.len()), 0);
    hello.extend_from_slice(secret);
    x.write_all(&hello).map_err(lost)?;
    let mut head = [0u8; 8];
    x.read_exact(&mut head).map_err(lost)?;
    let mut said = vec![0u8; u16::from_le_bytes([head[6], head[7]]) as usize * 4];
    x.read_exact(&mut said).map_err(lost)?;
    if head[0] != 1 {
        let why = said.get(..head[1] as usize).unwrap_or(&said);
        return Err(refused(String::from_utf8_lossy(why).trim()));
    }
    Ok((x, said))
}

/// Hands the wallpaper to the Agent screen's X server, as a program on it
/// would (`xsetroot` does the same): the screen's part of `picture`, from
/// `left`, `top`, goes into a pixmap, and the pixmap becomes the background
/// of the root window, the one under all others. Xvfb keeps it for as long as
/// it is that background, also once this connection has closed (-noreset
/// keeps it with no program connected), and paints it wherever no window is,
/// also where one has just closed.
fn hand_over(display: &str, secret: &[u8; 16], picture: &image::RgbImage, left: usize, top: usize, width: usize, height: usize) -> Result<(), String> {
    let lost = |why: io::Error| format!("the Agent screen did not take its wallpaper: {why}");
    let refused = |why: &str| format!("the Agent screen did not let its wallpaper in: {why}");
    let (mut x, said) = open_x(display, secret, &lost, &refused)?;
    // What it said of itself: the number of `size` bytes at `at`, low byte first.
    let number = |at: usize, size: usize| -> Result<usize, String> {
        said.get(at..at + size)
            .map(|bytes| bytes.iter().rev().fold(0, |number, byte| number << 8 | *byte as usize))
            .ok_or_else(|| "the Agent screen's answer to its wallpaper was cut short".to_string())
    };
    // The ids a program gives what it makes: `base` with some of `mask`'s bits.
    let (base, mask) = (number(4, 4)? as u32, number(8, 4)? as u32);
    let longest = number(18, 2)? * 4; // the longest request it takes, in bytes
    let vendor = number(16, 2)?;
    let low_first = number(22, 1)? == 0; // a pixel's bytes go lowest first
    // Its picture formats, 8 bytes each (depth, bits a pixel, ...), then its first screen.
    let formats = 32 + vendor + pad(vendor);
    let bits = (0..number(21, 1)?).map(|n| formats + n * 8).find(|at| number(*at, 1) == Ok(24)).map(|at| number(at + 1, 1));
    let screen = formats + number(21, 1)? * 8;
    let root = number(screen, 4)? as u32;
    if number(screen + 38, 1)? != 24 || bits != Some(Ok(32)) || mask.count_ones() < 2 {
        return Err("the Agent screen's pixels are not laid out the way its wallpaper is".to_string());
    }
    let pixmap = base | (1u32 << mask.trailing_zeros()) & mask;
    let gc = base | (2u32 << mask.trailing_zeros()) & mask; // the tool the pixmap is drawn with
    let (wide, high) = ((width as u16).to_le_bytes(), (height as u16).to_le_bytes());
    let mut asks = request(CREATE_PIXMAP, 24, &[&pixmap.to_le_bytes(), &root.to_le_bytes(), &wide, &high]);
    asks.extend(request(CREATE_GC, 0, &[&gc.to_le_bytes(), &pixmap.to_le_bytes(), &0u32.to_le_bytes()]));
    x.write_all(&asks).map_err(lost)?;

    // The picture, a strip of its rows at a time: as many as the longest request holds.
    let rows_at_once = longest.saturating_sub(24) / (width * 4);
    if rows_at_once == 0 {
        return Err("the Agent screen is too wide for its wallpaper".to_string());
    }
    let (pixels, across) = (picture.as_raw(), picture.width() as usize * 3);
    let mut strip = Vec::with_capacity(24 + rows_at_once * width * 4);
    for first in (0..height).step_by(rows_at_once) {
        let rows = rows_at_once.min(height - first);
        strip.clear();
        strip.extend_from_slice(&[PUT_IMAGE, 2]); // 2: each pixel whole, as the screen keeps it (ZPixmap)
        strip.extend_from_slice(&((6 + rows * width) as u16).to_le_bytes());
        strip.extend_from_slice(&pixmap.to_le_bytes());
        strip.extend_from_slice(&gc.to_le_bytes());
        strip.extend_from_slice(&wide);
        strip.extend_from_slice(&(rows as u16).to_le_bytes());
        strip.extend_from_slice(&[0, 0]); // its place: x
        strip.extend_from_slice(&(first as u16).to_le_bytes()); // and y
        strip.extend_from_slice(&[0, 24, 0, 0]); // no bits left out at the start, depth 24
        for row in first..first + rows {
            let start = (top + row) * across + left * 3;
            for colour in pixels[start..start + width * 3].chunks_exact(3) {
                let (red, green, blue) = (colour[0], colour[1], colour[2]);
                strip.extend_from_slice(&if low_first { [blue, green, red, 0] } else { [0, red, green, blue] });
            }
        }
        x.write_all(&strip).map_err(lost)?;
    }

    // The pixmap becomes the root window's background, which holds it from
    // then on, so this connection lets go of it and of its drawing tool. The
    // root window is painted again, and an answer is asked for: once it comes,
    // Xvfb has done all of it.
    let mut asks = request(CHANGE_WINDOW_ATTRIBUTES, 0, &[&root.to_le_bytes(), &1u32.to_le_bytes(), &pixmap.to_le_bytes()]);
    asks.extend(request(FREE_PIXMAP, 0, &[&pixmap.to_le_bytes()]));
    asks.extend(request(FREE_GC, 0, &[&gc.to_le_bytes()]));
    asks.extend(request(CLEAR_AREA, 0, &[&root.to_le_bytes(), &[0u8; 8]])); // all of it: from 0, 0, to its edges
    asks.extend(request(GET_INPUT_FOCUS, 0, &[]));
    x.write_all(&asks).map_err(lost)?;
    loop {
        let mut answer = [0u8; 32];
        x.read_exact(&mut answer).map_err(lost)?;
        match answer[0] {
            0 => return Err(format!("the Agent screen refused its wallpaper: X's error {} on request {}", answer[1], answer[10])),
            1 => return Ok(()), // the answer asked for
            _ => {}             // an event: none was asked for
        }
    }
}

/// The Agent screen's own wallpaper, from its file (see `wallpaper`).
fn show_wallpaper(file: &Path) -> Result<(), String> {
    let (display, secret, width, height) = match hold(&SCREEN).as_ref() {
        Some(up) if !up.program.has_ended() => (up.display.clone(), up.secret, up.layout.width, up.layout.height),
        Some(_) => return Err(ENDED.to_string()),
        None => return Err(NOT_STARTED.to_string()),
    };
    let (picture, left, top) = fitted(file, width, height)?;
    hand_over(&display, &secret, &picture, left, top, width, height)
}

// ---------------------------------------------------------------- its windows

// The requests that list its windows, by their numbers in X's protocol.
const GET_WINDOW_ATTRIBUTES: u8 = 3;
const GET_GEOMETRY: u8 = 14;
const QUERY_TREE: u8 = 15;
const INTERN_ATOM: u8 = 16;
const GET_PROPERTY: u8 = 20;
const QUERY_EXTENSION: u8 = 98;
// X-Resource's request for what X knows of a client (XResQueryClientIds), and
// what is asked: its process (LocalClientPID).
const QUERY_CLIENT_IDS: u8 = 4;
const CLIENT_PID: u32 = 2;
// X's own numbers for a window's old title (WM_NAME), for text in Latin-1
// (STRING), and for the window a dialog says it belongs to (WM_TRANSIENT_FOR).
const WM_NAME: u32 = 39;
const STRING: u32 = 31;
const WM_TRANSIENT_FOR: u32 = 68;

/// A window on the Agent screen, as `windows` gives it: its id, its place and
/// size (its inside, without the border X may draw around it), the process
/// it is of, its title, whether it is a menu or tip of an app (X's
/// override-redirect: no window manager would place it), and the window it
/// says it belongs to, as a dialog does (0: none). The process is the
/// one X knows by its connection (X-Resource), else the one it says it is of
/// (_NET_WM_PID, which GTK and Qt windows say): an app in a sandbox of its own
/// (Flatpak) says a number that is only good in there.
pub(crate) type Window = (u32, i32, i32, u32, u32, Option<u32>, String, bool, u32);

/// The answers to `count` requests sent on `x`, in their order: a reply's
/// bytes, or nothing where X answered with an error (a window that closed in
/// between). Every request here has an answer, given in the order asked.
/// Events, of which none were asked for, are passed over.
fn answers(x: &mut UnixStream, count: usize) -> io::Result<Vec<Option<Vec<u8>>>> {
    let mut got = Vec::with_capacity(count);
    while got.len() < count {
        let mut answer = vec![0u8; 32];
        x.read_exact(&mut answer)?;
        match answer[0] {
            0 => got.push(None),
            1 => {
                let more = u32::from_le_bytes(answer[4..8].try_into().unwrap()) as usize * 4;
                answer.resize(32 + more, 0);
                x.read_exact(&mut answer[32..])?;
                got.push(Some(answer));
            }
            _ => {} // an event
        }
    }
    Ok(got)
}

/// The windows on the Agent screen that are on show, bottom one first: the
/// root window's children that are mapped. With no window manager on it,
/// these are the apps' own windows, a main one as big as the screen
/// (`fill_windows`) and a dialog where its app put it, and their menus and
/// tips.
pub(crate) fn list_windows() -> Result<Vec<Window>, String> {
    let (display, secret) = match hold(&SCREEN).as_ref() {
        Some(up) if !up.program.has_ended() => (up.display.clone(), up.secret),
        Some(_) => return Err(ENDED.to_string()),
        None => return Err(NOT_STARTED.to_string()),
    };
    let lost = |why: io::Error| format!("the Agent screen did not list its windows: {why}");
    let refused = |why: &str| format!("the Agent screen did not let its windows be listed: {why}");
    let (mut x, said) = open_x(&display, &secret, &lost, &refused)?;
    let short = || "the Agent screen's answer to its windows was cut short".to_string();
    let number = |bytes: &[u8], at: usize, size: usize| -> Result<u32, String> {
        bytes.get(at..at + size)
            .map(|bytes| bytes.iter().rev().fold(0, |number, byte| number << 8 | *byte as u32))
            .ok_or_else(short)
    };
    // The root window: the first of its first screen, after its picture formats (see `hand_over`).
    let vendor = number(&said, 16, 2)? as usize;
    let screen = 32 + vendor + pad(vendor) + number(&said, 21, 1)? as usize * 8;
    let root = number(&said, screen, 4)?;

    // The numbers of the newer names (only if some app has used them, so none
    // is made here), the root window's children, and X-Resource's number.
    let mut asks = Vec::new();
    for (code, detail, name) in [(INTERN_ATOM, 1, &b"_NET_WM_PID"[..]), (INTERN_ATOM, 1, &b"_NET_WM_NAME"[..]), (QUERY_EXTENSION, 0, &b"X-Resource"[..])] {
        let length = (name.len() as u16).to_le_bytes();
        asks.extend(request(code, detail, &[&length, &[0u8, 0], name, &vec![0u8; pad(name.len())]]));
    }
    asks.extend(request(QUERY_TREE, 0, &[&root.to_le_bytes()]));
    x.write_all(&asks).map_err(lost)?;
    let got = answers(&mut x, 4).map_err(lost)?;
    let atom = |at: usize| got[at].as_ref().map_or(Ok(0), |reply| number(reply, 8, 4));
    let (pid, net_name) = (atom(0)?, atom(1)?);
    let resource = match got[2].as_ref() {
        Some(reply) if number(reply, 8, 1)? == 1 => Some(number(reply, 9, 1)? as u8),
        _ => None,
    };
    let tree = got[3].as_ref().ok_or_else(|| "the Agent screen did not list its windows".to_string())?;
    let children = (0..number(tree, 16, 2)? as usize).map(|n| number(tree, 32 + n * 4, 4)).collect::<Result<Vec<_>, _>>()?;

    // Of each: whether it is on show, its place and size, what it says of
    // itself, and the process X knows it by. All asked at once, and answered
    // in one go. A name no app has used is number 0, which X answers with an
    // error: nothing.
    let asked = if resource.is_some() { 7 } else { 6 };
    let mut asks = Vec::new();
    for window in &children {
        let window = window.to_le_bytes();
        let property = |name: u32, words: u32| request(GET_PROPERTY, 0, &[&window, &name.to_le_bytes(), &0u32.to_le_bytes(), &0u32.to_le_bytes(), &words.to_le_bytes()]);
        asks.extend(request(GET_WINDOW_ATTRIBUTES, 0, &[&window]));
        asks.extend(request(GET_GEOMETRY, 0, &[&window]));
        asks.extend(property(pid, 1));
        asks.extend(property(net_name, 256)); // a title of up to 1 KB
        asks.extend(property(WM_NAME, 256));
        asks.extend(property(WM_TRANSIENT_FOR, 1));
        if let Some(code) = resource {
            asks.extend(request(code, QUERY_CLIENT_IDS, &[&1u32.to_le_bytes(), &window, &CLIENT_PID.to_le_bytes()]));
        }
    }
    x.write_all(&asks).map_err(lost)?;
    let got = answers(&mut x, children.len() * asked).map_err(lost)?;

    // A property's value: its format (8, 16 or 32 bits a unit), its type, and its bytes.
    let value = |reply: &Option<Vec<u8>>| -> Option<(u32, u32, Vec<u8>)> {
        let reply = reply.as_ref()?;
        let format = number(reply, 1, 1).ok()?;
        let length = number(reply, 16, 4).ok()? as usize * (format as usize / 8);
        Some((format, number(reply, 8, 4).ok()?, reply.get(32..32 + length)?.to_vec()))
    };
    // The process in X-Resource's answer: its first id, if that is a process
    // (its mask, then its length in bytes: one number).
    let known = |reply: &Option<Vec<u8>>| -> Option<u32> {
        let reply = reply.as_ref()?;
        if number(reply, 8, 4).ok()? == 0 || number(reply, 36, 4).ok()? != CLIENT_PID || number(reply, 40, 4).ok()? != 4 {
            return None;
        }
        number(reply, 44, 4).ok()
    };
    let mut windows = Vec::new();
    for (window, answer) in children.iter().zip(got.chunks_exact(asked)) {
        let (Some(state), Some(place)) = (&answer[0], &answer[1]) else {
            continue; // it closed in between
        };
        // Mapped, and all its parents too (2), and a window that is drawn (class 1, not 2: input only).
        if number(state, 26, 1)? != 2 || number(state, 12, 2)? == 2 {
            continue;
        }
        let popup = number(state, 27, 1)? == 1;
        let border = number(place, 20, 2)? as i32;
        let (left, top) = (number(place, 12, 2)? as u16 as i16 as i32 + border, number(place, 14, 2)? as u16 as i16 as i32 + border);
        let (width, height) = (number(place, 16, 2)?, number(place, 18, 2)?);
        // A number a property holds: its first, 32 bits wide.
        let first = |reply: &Option<Vec<u8>>| -> Option<u32> {
            value(reply).filter(|(format, _, bytes)| *format == 32 && bytes.len() >= 4)
                .map(|(_, _, bytes)| u32::from_le_bytes(bytes[..4].try_into().unwrap()))
        };
        let process = answer.get(6).and_then(known).or_else(|| first(&answer[2]));
        let owner = first(&answer[5]).unwrap_or(0);
        let title = match (value(&answer[3]), value(&answer[4])) {
            (Some((8, _, bytes)), _) if !bytes.is_empty() => String::from_utf8_lossy(&bytes).into_owned(),
            (_, Some((8, kind, bytes))) if kind == STRING => bytes.iter().map(|byte| *byte as char).collect(),
            (_, Some((8, _, bytes))) => String::from_utf8_lossy(&bytes).into_owned(),
            _ => String::new(),
        };
        windows.push((*window, left, top, width, height, process, title, popup, owner));
    }
    Ok(windows)
}

/// A connection to the Agent screen's X server for a tool of the controller
/// that is Rust (switch_app, linux/controller/tool/switch_app.rs), let in
/// with the screen's key as this file's own are, and the root window, the
/// one under all others. `lost` and `refused` word what goes wrong, as for
/// `open_x`.
pub(crate) fn connect(lost: &dyn Fn(io::Error) -> String, refused: &dyn Fn(&str) -> String) -> Result<(UnixStream, u32), String> {
    let (display, secret) = match hold(&SCREEN).as_ref() {
        Some(up) if !up.program.has_ended() => (up.display.clone(), up.secret),
        Some(_) => return Err(ENDED.to_string()),
        None => return Err(NOT_STARTED.to_string()),
    };
    let (x, said) = open_x(&display, &secret, lost, refused)?;
    let number = |at: usize, size: usize| -> Result<usize, String> {
        said.get(at..at + size)
            .map(|bytes| bytes.iter().rev().fold(0, |number, byte| number << 8 | *byte as usize))
            .ok_or_else(|| "the Agent screen's answer to a tool was cut short".to_string())
    };
    // The root window: the first of its first screen, after its picture formats (see `hand_over`).
    let vendor = number(16, 2)?;
    let root = number(32 + vendor + pad(vendor) + number(21, 1)? * 8, 4)?;
    Ok((x, root as u32))
}

// ---------------------------------------------------------------- an app's window fills it

// The requests that make a window fill the screen, by their numbers in X's protocol.
const CONFIGURE_WINDOW: u8 = 12;
const CHANGE_PROPERTY: u8 = 18;
// The event X sends when a window comes on show (MapNotify), and the one
// event that can be longer than 32 bytes (GenericEvent).
const MAP_NOTIFY: u8 = 19;
const GENERIC_EVENT: u8 = 35;
// X's own numbers for a list of names (ATOM), and for what a window says of
// the sizes it can have (WM_NORMAL_HINTS).
const ATOM: u32 = 4;
const WM_NORMAL_HINTS: u32 = 40;
// The names the fill reads and writes. `fill_windows` gets their numbers in this order.
const FILL_NAMES: [&[u8]; 5] = [
    b"_NET_WM_STATE",
    b"_NET_WM_STATE_MAXIMIZED_VERT",
    b"_NET_WM_STATE_MAXIMIZED_HORZ",
    b"_NET_WM_WINDOW_TYPE",
    b"_NET_WM_WINDOW_TYPE_NORMAL",
];

/// Has each app's window fill the Agent screen from now on (see `fill_windows`): X is
/// asked to tell of every window that comes on show, and the thread that
/// takes it from there is started. `start_screen` does this before it gives
/// the screen to anyone, so no window is missed.
fn watch_windows(display: &str, secret: &[u8; 16], width: usize, height: usize) -> Result<(), String> {
    let lost = |why: io::Error| format!("the Agent screen's windows could not be made to fill it: {why}");
    let refused = |why: &str| format!("the Agent screen did not let its windows be made to fill it: {why}");
    let short = || "the Agent screen's answer to the fill of its windows was cut short".to_string();
    let (mut x, said) = open_x(display, secret, &lost, &refused)?;
    let number = |at: usize, size: usize| -> Result<usize, String> {
        said.get(at..at + size)
            .map(|bytes| bytes.iter().rev().fold(0, |number, byte| number << 8 | *byte as usize))
            .ok_or_else(short)
    };
    // The root window: the first of its first screen, after its picture formats (see `hand_over`).
    let vendor = number(16, 2)?;
    let root = number(32 + vendor + pad(vendor) + number(21, 1)? * 8, 4)? as u32;
    // X tells this connection of what happens to the root window's children
    // (0x800: the events wanted; 0x80000: SubstructureNotify), and each name
    // gets its number. It only listens: every request of an app is done as
    // the app asked, with this thread or without it.
    let mut asks = request(CHANGE_WINDOW_ATTRIBUTES, 0, &[&root.to_le_bytes(), &0x800u32.to_le_bytes(), &0x8_0000u32.to_le_bytes()]);
    for name in FILL_NAMES {
        asks.extend(request(INTERN_ATOM, 0, &[&(name.len() as u16).to_le_bytes(), &[0u8, 0], name, &vec![0u8; pad(name.len())]]));
    }
    x.write_all(&asks).map_err(lost)?;
    let got = answers(&mut x, FILL_NAMES.len()).map_err(lost)?;
    let mut names = [0u32; FILL_NAMES.len()];
    for (name, reply) in names.iter_mut().zip(&got) {
        let bytes = reply.as_ref().and_then(|reply| reply.get(8..12)).ok_or_else(short)?;
        *name = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    x.set_read_timeout(None).map_err(lost)?; // the next window may be hours away
    let (width, height) = (width as u32, height as u32);
    let sent = 1 + FILL_NAMES.len() as u16; // the requests so far: X numbers them, and its answers say the number
    std::thread::Builder::new()
        .name("agent-screen-fill".to_string())
        .spawn(move || fill_windows(x, root, width, height, names, sent))
        .map(|_| ())
        .map_err(|why| format!("the Agent screen's windows could not be made to fill it: {why}"))
}

/// The next thing X sends on the fill's connection: an event, an answer or an
/// error, 32 bytes, and the rest of it when it is longer.
fn heard(x: &mut UnixStream) -> io::Result<Vec<u8>> {
    let mut packet = vec![0u8; 32];
    x.read_exact(&mut packet)?;
    if matches!(packet[0] & 0x7F, 1 | GENERIC_EVENT) {
        let more = u32::from_le_bytes(packet[4..8].try_into().unwrap()) as usize * 4;
        packet.resize(32 + more, 0);
        x.read_exact(&mut packet[32..])?;
    }
    Ok(packet)
}

/// Sends `asks`, `count` requests that each have an answer, on the fill's
/// connection, and gives their answers in their order: each is the one to the
/// request of its number (`sent` counts the requests so far), or nothing where
/// X answered with an error (the window closed in between). An error with
/// another number is of a window that closed before it was resized: passed
/// over. A window that comes on show meanwhile is kept in `later`.
fn asked(x: &mut UnixStream, sent: &mut u16, later: &mut VecDeque<Vec<u8>>, asks: &[u8], count: u16) -> io::Result<Vec<Option<Vec<u8>>>> {
    x.write_all(asks)?;
    let mut got = Vec::with_capacity(count as usize);
    while got.len() < count as usize {
        let packet = heard(x)?;
        let wanted = sent.wrapping_add(1 + got.len() as u16);
        let about = u16::from_le_bytes([packet[2], packet[3]]);
        match packet[0] & 0x7F {
            0 if about == wanted => got.push(None),
            1 if about == wanted => got.push(Some(packet)),
            MAP_NOTIFY => later.push_back(packet),
            _ => {}
        }
    }
    *sent = sent.wrapping_add(count);
    Ok(got)
}

/// Makes each app's window fill the Agent screen: this thread's whole job.
///
/// The Agent screen has no window manager, the program that on a desktop
/// places the windows, draws their title bars and makes one as big as the
/// screen when asked. So a window opened where its app put it and as big as
/// the app made it, with no title bar, and nothing could change that: an
/// app's own button for it asks a window manager. Seen: Chrome at 1459 x 942
/// in the top left corner of the 1920 x 1080 screen, the size it had on the
/// user's own screen, and it stayed so.
///
/// So each window is made as big as the screen when it comes on show, the way
/// a window manager maximizes one: moved to the top left corner, sized to the
/// screen, and marked as maximized (_NET_WM_STATE), which the app reads: it
/// draws itself as it does maximized. Seen with GTK 3, GTK 4 and Chrome: each
/// had the full size within a fifth of a second of opening, and held itself
/// to be maximized. An app keeps that for its next start as it keeps any
/// window size: Chrome then opens maximized on the user's own screen too.
///
/// Only an app's main windows. Left as they are: a menu or a tip
/// (override-redirect), a dialog (it says the window it belongs to), a window
/// that says it is no normal one (a splash picture, a tool box), one that
/// says it cannot be that size (a window of one fixed size), and one that is
/// not drawn (it only takes the mouse and keys).
///
/// X tells of a window that came on show because `watch_windows` asked it to.
/// While none opens or closes and none moves, this thread sleeps in its
/// read (seen: not woken once in 20 seconds with three apps open). A window
/// that opens and closes costs it 0.3 ms of processor. It ends with Xvfb: the
/// connection closes.
fn fill_windows(mut x: UnixStream, root: u32, width: u32, height: u32, names: [u32; FILL_NAMES.len()], mut sent: u16) {
    let [state, tall, wide, kind, normal] = names;
    let number = |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    // A property's numbers, 32 bits each: none when it is not set, and
    // nothing when the window has closed.
    let numbers = |reply: &Option<Vec<u8>>| -> Option<Vec<u32>> {
        let reply = reply.as_ref()?;
        let count = if reply[1] == 32 { number(reply, 16) as usize } else { 0 };
        Some(reply.get(32..32 + count * 4)?.chunks_exact(4).map(|bytes| number(bytes, 0)).collect())
    };
    // Windows that came on show while another one's answers were waited for.
    let mut later: VecDeque<Vec<u8>> = VecDeque::new();
    loop {
        let event = match later.pop_front() {
            Some(event) => event,
            None => match heard(&mut x) {
                Ok(event) => event,
                Err(_) => return, // Xvfb has ended
            },
        };
        // A window of the root's came on show, and it is no menu or tip.
        if event[0] & 0x7F != MAP_NOTIFY || number(&event, 4) != root || event[12] != 0 {
            continue;
        }
        let window = number(&event, 8).to_le_bytes();

        // What it says of itself: the window it belongs to, what kind it is,
        // the sizes it can have, and its state so far. And what X says of it:
        // whether it is one that is drawn.
        let property = |name: u32, words: u32| request(GET_PROPERTY, 0, &[&window, &name.to_le_bytes(), &0u32.to_le_bytes(), &0u32.to_le_bytes(), &words.to_le_bytes()]);
        let asks = [property(WM_TRANSIENT_FOR, 1), property(kind, 1), property(WM_NORMAL_HINTS, 18), property(state, 64), request(GET_WINDOW_ATTRIBUTES, 0, &[&window])].concat();
        let Ok(got) = asked(&mut x, &mut sent, &mut later, &asks, 5) else { return };
        let (Some(owner), Some(kinds), Some(mut sizes), Some(mut states), Some(drawn)) = (numbers(&got[0]), numbers(&got[1]), numbers(&got[2]), numbers(&got[3]), &got[4]) else {
            continue; // it closed in between
        };
        // Drawn is class 1. A window that only takes the mouse and keys (2)
        // shows nothing: as big as the screen it would take every click.
        if drawn.get(12) != Some(&1) {
            continue;
        }
        if owner.first().is_some_and(|owner| *owner != 0) || kinds.first().is_some_and(|kind| *kind != normal) {
            continue; // a dialog, or no normal window
        }
        // Its sizes: what it says of them first (16: a smallest one, 32: a
        // largest one), its smallest at 5 and 6, its largest at 7 and 8.
        // GTK 4 says them only when it lays the window out, a moment after it
        // is on show (seen: 2.6 ms after, and neither before). So a window
        // that names neither yet gets up to 50 ms to say them.
        let mut waits = 0;
        while sizes.first().is_none_or(|said| said & 48 == 0) && waits < 10 {
            std::thread::sleep(Duration::from_millis(5));
            let Ok(got) = asked(&mut x, &mut sent, &mut later, &property(WM_NORMAL_HINTS, 18), 1) else { return };
            let Some(now) = numbers(&got[0]) else { break };
            sizes = now;
            waits += 1;
        }
        if sizes.len() >= 9 {
            let (smallest, largest) = (sizes[0] & 16 != 0, sizes[0] & 32 != 0);
            let (wide_enough, high_enough) = (width as i64, height as i64);
            let size = |at: usize| sizes[at] as i32 as i64;
            if largest && (size(7) < wide_enough || size(8) < high_enough) || smallest && (size(5) > wide_enough || size(6) > high_enough) {
                continue; // it cannot be as big as the screen
            }
        }

        // Its place and size (0x1F: x, y, width, height and its border, which
        // goes), then its state: what it had, and maximized both ways. A
        // window that closed meanwhile is answered with an error, passed over.
        for name in [tall, wide] {
            if !states.contains(&name) {
                states.push(name);
            }
        }
        let states: Vec<u8> = states.iter().flat_map(|name| name.to_le_bytes()).collect();
        let mut asks = request(CONFIGURE_WINDOW, 0, &[&window, &0x1Fu16.to_le_bytes(), &[0u8, 0], &[0u8; 8], &width.to_le_bytes(), &height.to_le_bytes(), &[0u8; 4]]);
        asks.extend(request(CHANGE_PROPERTY, 0, &[&window, &state.to_le_bytes(), &ATOM.to_le_bytes(), &[32u8, 0, 0, 0], &(states.len() as u32 / 4).to_le_bytes(), &states]));
        if x.write_all(&asks).is_err() {
            return;
        }
        sent = sent.wrapping_add(2);
    }
}

// ---------------------------------------------------------------- what Python calls

fn failed(why: String) -> PyErr {
    PyRuntimeError::new_err(why)
}

#[pyfunction]
#[doc = "Make the Agent screen, once: a later call finds it up, and one that has ended is\n\
made again. `xvfb` is the Xvfb program's file. Gives back {\"display\" (its name as an X\n\
display), \"key\" (the file a program finds its key in, by XAUTHORITY), \"width\", \"height\"}."]
fn start(py: Python<'_>, xvfb: PathBuf, width: u32, height: u32) -> PyResult<Bound<'_, PyDict>> {
    let (display, key, wide, high) = py.detach(move || start_screen(&xvfb, width, height)).map_err(failed)?;
    let screen = PyDict::new(py);
    screen.set_item("display", display)?;
    screen.set_item("key", key)?;
    screen.set_item("width", wide)?;
    screen.set_item("height", high)?;
    Ok(screen)
}

#[pyfunction]
#[doc = "Show a picture (a JPEG file) as the Agent screen's wallpaper: the background of\n\
its root window, under every window, made to cover the screen. Xvfb keeps it."]
fn wallpaper(py: Python<'_>, file: PathBuf) -> PyResult<()> {
    py.detach(move || show_wallpaper(&file)).map_err(failed)
}

#[pyfunction]
#[doc = "One picture of the Agent screen: (width, height, pixels), top row first, three\n\
bytes a pixel: red, green, blue."]
fn shot(py: Python<'_>) -> PyResult<(usize, usize, Bound<'_, PyBytes>)> {
    let (pixels, layout) = py.detach(view).map_err(failed)?;
    // Written straight into the bytes Python gets, with Python free meanwhile:
    // nobody else sees them before they are given back.
    let picture = PyBytes::new_with(py, layout.width * layout.height * 3, |picture| {
        py.detach(|| fill(&pixels, layout, picture)).map_err(failed)
    })?;
    Ok((layout.width, layout.height, picture))
}

#[pyfunction]
#[doc = "A number that changes whenever the Agent screen's pixels change (a hash of\n\
them): far cheaper than a picture, to see whether a new one is worth taking."]
fn mark(py: Python<'_>) -> PyResult<u64> {
    let (pixels, layout) = py.detach(view).map_err(failed)?;
    py.detach(|| mark_of(&pixels, layout)).map_err(failed)
}

#[pyfunction]
#[doc = "The windows on the Agent screen that are on show, bottom one first: each (id, x,\n\
y, width, height, pid, title, popup, owner). x, y, width and height are its inside, in\n\
the screen's pixels. pid is the process it is of: the one X knows it by, else the one\n\
it says (None when neither is known). popup is True for a menu or tip, which no\n\
window manager would place. owner is the window it says it belongs to, as a dialog\n\
does (0: none)."]
fn windows(py: Python<'_>) -> PyResult<Vec<Window>> {
    py.detach(list_windows).map_err(failed)
}

#[pyfunction]
#[doc = "The key file of the Agent screen that is up (see start), or None when none is."]
fn running(py: Python<'_>) -> Option<OsString> {
    py.detach(|| {
        hold(&SCREEN).as_ref().filter(|up| !up.program.has_ended()).map(|up| up.key.clone().into_os_string())
    })
}

#[pyfunction]
#[doc = "End the Agent screen: Xvfb, and its folder. Nothing to do when it is not up."]
fn stop(py: Python<'_>) {
    py.detach(|| {
        let gone = hold(&SCREEN).take();
        if let Some(gone) = gone {
            if gone.program.end() {
                let _ = fs::remove_dir_all(&gone.folder);
            }
        }
    });
}

/// Fills the agent_screen part of the module with the functions above.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(start, m)?)?;
    m.add_function(wrap_pyfunction!(wallpaper, m)?)?;
    m.add_function(wrap_pyfunction!(shot, m)?)?;
    m.add_function(wrap_pyfunction!(mark, m)?)?;
    m.add_function(wrap_pyfunction!(windows, m)?)?;
    m.add_function(wrap_pyfunction!(running, m)?)?;
    m.add_function(wrap_pyfunction!(stop, m)?)?;
    Ok(())
}
