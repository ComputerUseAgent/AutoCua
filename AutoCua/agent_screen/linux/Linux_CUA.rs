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
//! program needs to open on it, Xvfb itself and its picture. Not here yet: the
//! apps on it, its film, and what the controller's tools do on it (the clicks,
//! typed text, keys, the scan). Where Xvfb comes from, and the yes it is
//! fetched after, is Python's part (agent_screen/linux/service.py).
//!
//! This file is a part of the app's one Rust module (AutoCua.agent_native, as
//! AutoCua.agent_native.agent_screen; lib.rs names the file, Linux only), as
//! the Windows one is (agent_screen/windows/Win_CUA.rs). So nothing is built
//! at run time, and the one program started is Xvfb.
//!
//! No crates of its own: the Rust standard library, libc for Linux's own
//! calls, and pyo3 for the functions Python calls
//! (agent_screen/linux/service.py):
//!     start(xvfb, width, height)
//!                 make the Agent screen (once), give its display, its key
//!                 file and its size
//!     shot()      one picture of it
//!     running()   the key file of the one that is up, or nothing
//!     stop()      end it and take its folder away
//! One thread of the app starts Xvfb and stays for as long as it runs (`keep`).
//! When the app ends, however it ends, Linux ends Xvfb.
//!
//! Light. Seen on Ubuntu 26.04 (2026-12-20), at 1920x1080, on mains power (the
//! times are longer on battery):
//!   - Up in about 0.1 seconds, and ended in about 0.01.
//!   - Xvfb holds 67 MB. Of that, 19 MB are its own alone, 8 of them the
//!     picture file; the rest is libraries it shares with other programs
//!     (see `make` for the largest).
//!   - While nothing changes on it, nothing runs: in 30 seconds neither Xvfb
//!     nor this app's thread for it was woken once (0 ms of processor), with
//!     nothing on it and with a window open on it.
//!   - A picture costs this app 6 ms (4 here, 2 in Python) and Xvfb nothing.
//!     None is taken but when one is asked for. After its first pictures the
//!     app keeps about 14 MB: the room they were made in, which the C library
//!     holds for the next one. It does not grow.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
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
/// key needs no display number in it.
fn write_key(file: &Path) -> Result<(), String> {
    let written = || -> io::Result<()> {
        let mut key = [0u8; 16];
        File::open("/dev/urandom")?.read_exact(&mut key)?;
        let mut entry = 0xFFFFu16.to_be_bytes().to_vec();
        for part in [&b""[..], &b""[..], KEY_KIND, &key[..]] {
            entry.extend_from_slice(&(part.len() as u16).to_be_bytes());
            entry.extend_from_slice(part);
        }
        OpenOptions::new().write(true).create_new(true).mode(0o600).open(file)?.write_all(&entry)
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
    write_key(&key)?;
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
            Ok(Screen { folder: folder.to_path_buf(), display: format!(":{number}"), key, pixels, layout, program: program.clone() })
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

/// Its picture as it is now: its width, its height and its pixels, top row
/// first, three bytes each: red, green, blue. They are the pixels Xvfb keeps in
/// its picture file, so taking one asks Xvfb nothing and is safe from any
/// thread. The Agent screen's own pointer is not in it (-nocursor; seen
/// without: the pointer's arrow was in the file at its point).
fn picture() -> Result<(usize, usize, Vec<u8>), String> {
    let (pixels, layout, program) = match hold(&SCREEN).as_ref() {
        Some(up) => (up.pixels.clone(), up.layout, up.program.clone()),
        None => return Err(NOT_STARTED.to_string()),
    };
    if program.has_ended() {
        return Err(ENDED.to_string());
    }
    let mut rows = vec![0u8; layout.row * layout.height];
    File::open(&pixels)
        .and_then(|file| file.read_exact_at(&mut rows, layout.start))
        .map_err(|_| ENDED.to_string())?;
    // Where red, green and blue are among a pixel's four bytes.
    let (red, green, blue) = if layout.blue_first { (2, 1, 0) } else { (1, 2, 3) };
    let mut picture = vec![0u8; layout.width * layout.height * 3];
    for (row, line) in rows.chunks_exact(layout.row).zip(picture.chunks_exact_mut(layout.width * 3)) {
        for (pixel, colour) in row.chunks_exact(4).zip(line.chunks_exact_mut(3)) {
            colour[0] = pixel[red];
            colour[1] = pixel[green];
            colour[2] = pixel[blue];
        }
    }
    Ok((layout.width, layout.height, picture))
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
#[doc = "One picture of the Agent screen: (width, height, pixels), top row first, three\n\
bytes a pixel: red, green, blue."]
fn shot(py: Python<'_>) -> PyResult<(usize, usize, Bound<'_, PyBytes>)> {
    let (width, height, pixels) = py.detach(picture).map_err(failed)?;
    Ok((width, height, PyBytes::new(py, &pixels)))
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
    m.add_function(wrap_pyfunction!(shot, m)?)?;
    m.add_function(wrap_pyfunction!(running, m)?)?;
    m.add_function(wrap_pyfunction!(stop, m)?)?;
    Ok(())
}
