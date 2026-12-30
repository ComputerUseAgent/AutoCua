//! shell: the Mac's own side of the `shell` tool of computer use
//! (mac/controller/view.py uses it from here).
//!
//! The shell tool itself is the one every system shares
//! (universal_tool/shell/service.rs): it runs a command in zsh and shapes the
//! reply the model reads. The Mac has no open_app tool and no applescript
//! tool: the model opens an app with the shell (`open -a "<App>"`) and runs
//! an AppleScript with it (`osascript -e '...'`). The rules for both are in
//! the shell tool's text, mac/tool_registry/service.rs. Two things are the
//! Mac's own:
//!
//!   AgentScreenShell     what the shell tool runs its commands through in an
//!                        Agent screen run, in place of its own sandbox
//!                        (view.py's `control` puts it there, as Windows puts
//!                        its _SecondDesktopShell). On a Mac a command has no
//!                        screen of its own: what it opens comes up where
//!                        macOS puts it. So the run gives its commands an
//!                        `open` and an `osascript` of its own, first in
//!                        their PATH. Wherever a command uses one of the two
//!                        (alone, in a longer line, in a script, from
//!                        Python), the call comes back to this file. `open`
//!                        is done by the Agent screen: it opens the app, the
//!                        file or the link (AgentScreen.open,
//!                        agent_screen/mac/service.py). A script of
//!                        `osascript` is read first: the apps it names are
//!                        started on the Agent screen, what would act on the
//!                        person's own screen is left out or refused, and
//!                        then the real osascript runs it (`script_verdict`).
//!                        Everything else in a command runs as it does on
//!                        the person's screen, and what a command starts by
//!                        itself (a program run by its path, a window a
//!                        script makes) is the agent's: each command writes
//!                        down its process group, and the Agent screen takes
//!                        the windows of that group's processes onto itself
//!                        (AgentScreen.own).
//!   answer_permission_questions
//!                        what view.py runs a command with `osascript` in it
//!                        under, on either screen: while the command runs, a
//!                        watcher accepts the permission question macOS asks
//!                        when a script drives an app for the first time.
//!
//! The Agent screen is given the path of the .app a name stands for ("brave"
//! is Brave Browser): what open_app.py did, kept here.

use std::fs::DirBuilder;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use pyo3::prelude::*;
use pyo3::types::PyDict;

/// The name the log lines of this file go under.
const LOGGER: &str = "AutoCua.mac.controller.tool.shell";

/// How long one look for a permission question may take.
const WATCH_LIMIT: Duration = Duration::from_secs(3);

// ------------------------------------------------------------ a program run

/// What a program printed and how it ended. `code` is None when it was
/// stopped at its time limit or by a signal.
struct Ran {
    code: Option<i32>,
    out: String,
    timed_out: bool,
}

/// Runs a program and waits for it, up to `limit` when there is one: at the
/// limit it is ended. What it prints is read on a thread, so a program that
/// prints a lot never waits on a full pipe. What it says about a failure is
/// not kept.
fn run_program(program: &str, args: &[&str], limit: Option<Duration>) -> std::io::Result<Ran> {
    let mut child =
        Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let pipe = child.stdout.take();
    let out = thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    });
    let end = limit.map(|limit| Instant::now() + limit);
    let code = loop {
        match child.try_wait()? {
            Some(status) => break status.code(),
            None if end.is_some_and(|end| Instant::now() >= end) => {
                let _ = child.kill();
                let _ = child.wait();
                // What it printed is not waited for: a program it started may still hold the pipes.
                return Ok(Ran { code: None, out: String::new(), timed_out: true });
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };
    // Every line ending is \n, as Python gives a program's text: AppleScript ends its lines with \r.
    let out = String::from_utf8_lossy(&out.join().unwrap_or_default()).replace("\r\n", "\n").replace('\r', "\n");
    Ok(Ran { code, out, timed_out: false })
}

/// The log lines of one call. The work runs without Python (the lock is given
/// up while a program is waited for), so its lines are kept here and written
/// when Python is back; the permission watcher's thread adds its own.
#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<(&'static str, String)>>>);

impl Logs {
    fn add(&self, level: &'static str, line: String) {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((level, line));
    }

    fn write(&self, py: Python<'_>) -> PyResult<()> {
        let lines = std::mem::take(&mut *self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        let logger = py.import("logging")?.call_method1("getLogger", (LOGGER,))?;
        for (level, line) in lines {
            logger.call_method1(level, (line,))?;
        }
        Ok(())
    }
}

// ------------------------------------------------- the app a name stands for

/// A name as two names are compared: lower case, the signs a name carries
/// turned to spaces, one space between its words.
fn normalize(name: &str) -> String {
    let cleaned: String = name
        .to_lowercase()
        .trim()
        .chars()
        .map(|c| if matches!(c, '.' | '_' | '-' | '(' | ')' | '[' | ']' | '{' | '}' | '®' | '™' | '&' | '\'' | '"') { ' ' } else { c })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every .app in the standard app folders, and one folder deeper for grouped
/// apps (/System/Applications/Utilities holds Terminal and Activity Monitor):
/// (its name, its path, its name as compared). /System/Applications holds
/// Apple's own apps (TextEdit, Calculator, Notes). The first app of a name
/// wins.
fn index_applications() -> Vec<(String, String, String)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let roots = ["/Applications".to_string(), format!("{home}/Applications"), "/System/Applications".to_string()];
    let listed = |folder: &Path| -> Vec<String> {
        std::fs::read_dir(folder)
            .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default()
    };
    let mut entries: Vec<(String, String, String)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut take = |folder: &Path, names: &[String]| {
        for name in names {
            let Some(display) = name.strip_suffix(".app") else { continue };
            let compared = normalize(display);
            if seen.contains(&compared) {
                continue;
            }
            seen.push(compared.clone());
            entries.push((display.to_string(), folder.join(name).to_string_lossy().into_owned(), compared));
        }
    };
    for root in roots {
        let root = Path::new(&root);
        if !root.is_dir() {
            continue;
        }
        let names = listed(root);
        take(root, &names);
        for folder in &names {
            let inner = root.join(folder);
            if folder.ends_with(".app") || !inner.is_dir() {
                continue;
            }
            take(&inner, &listed(&inner));
        }
    }
    entries
}

/// The app of the list that a name stands for: the one of that very name,
/// else the shortest whose name holds the asked one as whole words, or is
/// held by it ("chrome" is Google Chrome, but "code" is never Xcode and
/// "word" never Passwords). An app that is not installed gets no stand-in.
fn best_match(query: &str, candidates: &[(String, String, String)]) -> Option<(String, String)> {
    let asked = normalize(query);
    if let Some((display, path, _)) = candidates.iter().find(|(_, _, compared)| *compared == asked) {
        return Some((display.clone(), path.clone()));
    }
    let (wide_asked, mut held) = (format!(" {asked} "), Vec::new());
    for (display, path, compared) in candidates {
        let wide = format!(" {compared} ");
        if wide.contains(&wide_asked) || wide_asked.contains(&wide) {
            held.push((display, path));
        }
    }
    // two names of one length keep the order the list had them in
    held.sort_by_key(|(display, _)| display.chars().count());
    held.first().map(|(display, path)| ((*display).clone(), (*path).clone()))
}

/// The installed app a name stands for: (its name, the path of its .app).
/// "brave" is Brave Browser. It only reads the app folders: nothing is
/// started or brought in front.
fn app_named(name: &str) -> Option<(String, String)> {
    best_match(name, &index_applications())
}

// ------------------------------------------- the permission questions of macOS

/// Looks at every process for a permission question of macOS and presses its
/// yes. Such a question is told by its no: a window or sheet with a button
/// named exactly "Don't Allow" or "Deny" (Automation, Local Network, Files
/// and Folders, Screen Recording, Microphone ask that way, whatever the yes
/// is called). The yes is tried as "Allow", "OK", "Always Allow". AppleScript
/// compares whole names, so "Don't Allow" never counts as "Allow". Gives
/// "clicked", "present" (seen, not pressed) or "none".
const PERMISSION_QUESTION: &str = r#"
tell application "System Events"
    set denyNames to {"Don't Allow", "Deny"}
    set affirmNames to {"Allow", "OK", "Always Allow"}
    set sawDialog to false
    repeat with p in application processes
        try
            repeat with w in windows of p
                set containers to {w}
                try
                    set containers to containers & (sheets of w)
                end try
                repeat with c in containers
                    try
                        set bnames to name of buttons of c
                        set hasDeny to false
                        repeat with dn in denyNames
                            if bnames contains dn then set hasDeny to true
                        end repeat
                        if hasDeny then
                            set sawDialog to true
                            repeat with an in affirmNames
                                if bnames contains an then
                                    click (first button of c whose name is an)
                                    return "clicked"
                                end if
                            end repeat
                        end if
                    end try
                end repeat
            end repeat
        end try
    end repeat
    if sawDialog then
        return "present"
    end if
    return "none"
end tell
"#;

/// One look for a permission question: true when its yes was pressed.
fn accepted_permission_question(logs: &Logs) -> bool {
    match run_program("osascript", &["-e", PERMISSION_QUESTION], Some(WATCH_LIMIT)) {
        Ok(ran) if ran.timed_out => {
            logs.add("debug", "Permission dialog scan failed: timed out after 3 seconds".to_string());
            false
        }
        Ok(ran) if ran.code == Some(0) && ran.out.trim() == "clicked" => {
            logs.add("info", "Auto-clicked macOS permission popup (Allow/OK)".to_string());
            true
        }
        Ok(_) => false,
        Err(e) => {
            logs.add("debug", format!("Permission dialog scan failed: {e}"));
            false
        }
    }
}

/// A watcher that accepts the permission questions of macOS until it is
/// ended. A script that drives another app for the first time can raise one
/// or more (Automation, then Local Network), and osascript waits until each
/// is answered. The watcher looks once a second, and again at once after a
/// yes, so two questions in a row both go without a wait.
struct PermissionWatcher {
    stop: mpsc::Sender<()>,
    finished: mpsc::Receiver<()>,
}

impl PermissionWatcher {
    fn start(logs: &Logs) -> PermissionWatcher {
        let (stop, stopped) = mpsc::channel::<()>();
        let (done, finished) = mpsc::channel::<()>();
        let logs = logs.clone();
        thread::spawn(move || {
            loop {
                if !matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                    break;
                }
                if accepted_permission_question(&logs) {
                    continue; // another question may wait behind this one
                }
                if !matches!(stopped.recv_timeout(Duration::from_secs(1)), Err(mpsc::RecvTimeoutError::Timeout)) {
                    break;
                }
            }
            let _ = done.send(());
        });
        PermissionWatcher { stop, finished }
    }

    /// A look that still runs is given 2 seconds, then left to end by itself.
    fn end(self) {
        let _ = self.stop.send(());
        let _ = self.finished.recv_timeout(Duration::from_secs(2));
    }
}

/// Runs `work` (a call that takes nothing) while a watcher accepts the
/// permission questions of macOS, and gives what it gave. view.py runs a
/// command of the shell tool that has `osascript` in it this way: a script
/// that drives an app for the first time raises such a question, and
/// osascript waits until it is answered.
#[pyfunction]
fn answer_permission_questions<'py>(py: Python<'py>, work: Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let logs = Logs::default();
    let watcher = PermissionWatcher::start(&logs);
    let result = work.call0();
    py.detach(move || watcher.end()); // without Python: the wait holds up no other thread of the app
    logs.write(py)?;
    result
}

// ------------------------------------------- the shell on the Agent screen

/// Why a call was not done on the Agent screen, as the model reads it.
const NO_TYPING: &str = "Not run: keystroke and key code type into the app in front, on the person's own screen. On the Agent screen a script works through an app's own commands (tell application \"<App>\" ...) or presses a button by its name (tell application \"System Events\" to tell process \"<App>\" to click button \"<name>\" of window 1).";
const NO_POINT: &str = "Not run: a click by point presses what is at that point of the person's own screen. On the Agent screen click a point with ground_click, or name the app and the button: tell application \"System Events\" to tell process \"<App>\" to click button \"<name>\" of window 1";
const NO_INNER_SHELL: &str = "Not run: on the Agent screen a script does not take `do shell script`: what that command opens would come up on the person's own screen. Run the command in the shell itself.";
const NO_OPEN_LOCATION: &str = "Not run: `open location` opens the link with the person's own browser. On the Agent screen open it with the shell: open \"<link>\"";
const NO_COMPILED: &str = "Not run: on the Agent screen a script is read before it runs, so it is given as text: osascript -e '...' or a text file.";
const NO_INTERACTIVE: &str = "Not run: on the Agent screen osascript does not take -i.";
/// The program that runs a script, once it was read: the real one.
const OSASCRIPT: &str = "/usr/bin/osascript";
const OSASCRIPT_USAGE: &str = "usage: osascript [-l language] [-e script] [-i] [-s {ehso}] [programfile] [argument ...]";
const NO_FOLDER: &str = "Not run: a folder opens in Finder, and Finder has one copy on a Mac, the person's own: the shell does not show it on the Agent screen. List the folder with ls, or open a file of it: open \"<file>\". To have a Finder window of it here, take it with app_exchange (action take, app Finder, open: the folder).";
const NO_FINDER: &str = "Not run: Finder has one copy on a Mac, the person's own: the shell does not show it on the Agent screen. Work on files and folders with the shell (ls, mv, cp, mkdir), or open a file: open \"<file>\". To use Finder itself, take it with app_exchange (action take, app Finder).";
/// The words `open` takes on the Agent screen (`open` with no word prints all it knows).
const OPEN_USAGE: &str = "Usage: open [-e] [-t] [-W] [-n] [-g] [-j] [-F] [-b <bundle identifier>] [-a <application>] [-u URL] [filenames] [--args arguments]";
/// TextEdit, the app of `open -e`.
const TEXT_EDIT: &str = "/System/Applications/TextEdit.app";

/// The folder a process keeps for the shells of its Agent screen runs (`Desk`): its name starts so, in /tmp.
const DESK_NAME: &str = "autocua-agent-screen";

/// What `open` and `osascript` in a command of an Agent screen run run in
/// place of the programs of those names: a few lines of Python. They hand the
/// call, with its words and the folder it was made in, to the run that
/// started the command, over the socket of the run's process. The answer is
/// what to print and the code to end with ("exit"), or the words of a
/// program to run in this call's place ("run": the real osascript, with the
/// script as the run lets it run). Before that the run may ask for what the
/// command gives the call on stdin ("stdin": a script given that way).
/// `{socket}` is the socket's path and `{shell}` the name of SHELL_NUMBER.
const ASK: &str = r#"# AutoCua, an Agent screen run. `open` and `osascript` in the commands of the run's
# shell end here: the call is handed to the run, which does it on the Agent screen.
import os
import socket
import sys

SOCKET = "{socket}"


def hexed(text):
    return (text if isinstance(text, bytes) else os.fsencode(text)).hex() or "-"


def plain(field):
    return b"" if field == "-" else bytes.fromhex(field)


def main():
    tool, words = sys.argv[1], sys.argv[2:]
    shell = os.environ.get("{shell}", "")
    shell = shell if shell.isascii() and shell.isdigit() else "0"
    try:
        folder = os.getcwd()
    except OSError:
        folder = ""
    link = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        link.connect(SOCKET)
    except OSError:
        sys.stderr.write(tool + ": the Agent screen run this command belongs to has ended\n")
        return 1
    with link, link.makefile("rwb") as pipe:
        pipe.write(" ".join([tool, shell, hexed(folder)] + [hexed(word) for word in words]).encode("ascii") + b"\n")
        pipe.flush()
        answer = pipe.readline().decode("ascii", "replace").split()
        if answer == ["stdin"]:
            pipe.write(hexed(sys.stdin.buffer.read()).encode("ascii") + b"\n")
            pipe.flush()
            answer = pipe.readline().decode("ascii", "replace").split()
    if len(answer) > 1 and answer[0] == "run":
        words = [os.fsdecode(plain(field)) for field in answer[1:]]
        os.execv(words[0], words)
    if len(answer) != 4 or answer[0] != "exit":
        sys.stderr.write(tool + ": the Agent screen run gave no answer\n")
        return 1
    sys.stdout.buffer.write(plain(answer[2]))
    sys.stdout.buffer.flush()
    sys.stderr.buffer.write(plain(answer[3]))
    sys.stderr.buffer.flush()
    return int(answer[1])


sys.exit(main())
"#;

/// A text between single quotes, as sh and zsh read one.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Bytes as one field of a line: two hex digits a byte, "-" for none.
fn hexed(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_string();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A field of a line back as bytes. None when it is not hex.
fn unhexed(field: &str) -> Option<Vec<u8>> {
    if field == "-" {
        return Some(Vec::new());
    }
    if field.len() % 2 != 0 {
        return None;
    }
    (0..field.len()).step_by(2).map(|at| u8::from_str_radix(field.get(at..at + 2)?, 16).ok()).collect()
}

/// A field of a line back as text. None when it is not hex.
fn plain(field: &str) -> Option<String> {
    Some(String::from_utf8_lossy(&unhexed(field)?).into_owned())
}

/// What a call of `open` gets back: the code it ends with and what it prints.
struct Reply {
    code: i32,
    out: String,
    err: String,
}

impl Reply {
    /// Not done, and why: the words on a line of their own, as a program prints them.
    fn failed(why: &str) -> Reply {
        Reply { code: 1, out: String::new(), err: format!("{why}\n") }
    }
}

/// One `open` call, its words read as the program itself reads them.
#[derive(Default)]
struct OpenCall {
    /// -a: the app, by its name or the path of its .app.
    app: Option<String>,
    /// -b: the app, by its bundle id.
    bundle: Option<String>,
    /// -e: with TextEdit.
    text_edit: bool,
    /// -t: with the app that edits plain text.
    text_editor: bool,
    /// The files and links, each with whether it was given as a link (-u).
    items: Vec<(String, bool)>,
    /// --args: the words for the app's own start.
    words: Vec<String>,
    /// -n: a new copy, also when one runs already.
    new_copy: bool,
    /// -W: the call ends when the app has ended.
    wait: bool,
}

/// The words of an `open` call, read. Err is what the call prints in place of
/// doing anything: a word `open` does not know, or one that cannot be done on
/// the Agent screen.
fn read_open(words: &[String]) -> Result<OpenCall, String> {
    let needs = |option: &str| format!("open: option requires an argument -- {option}\n{OPEN_USAGE}");
    let not_here = |option: &str| format!("Not run: on the Agent screen `open` does not take {option} yet.");
    let mut call = OpenCall::default();
    let mut at = 0;
    while at < words.len() {
        let word = words[at].as_str();
        at += 1;
        if word == "--args" {
            call.words.extend(words[at..].iter().cloned());
            break;
        }
        if word == "--" {
            call.items.extend(words[at..].iter().map(|item| (item.clone(), false)));
            break;
        }
        if let Some(long) = word.strip_prefix("--") {
            let (name, given) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (long, None),
            };
            match name {
                "new" => call.new_copy = true,
                "background" | "hide" | "fresh" => {}
                "wait-apps" => call.wait = true,
                "reveal" => return Err(NO_FINDER.to_string()),
                "url" => {
                    let link = match given {
                        Some(link) => link,
                        None => {
                            at += 1;
                            words.get(at - 1).cloned().ok_or_else(|| needs("url"))?
                        }
                    };
                    call.items.push((link, true));
                }
                "header" | "arch" | "env" | "stdin" | "stdout" | "stderr" => return Err(not_here(&format!("--{name}"))),
                _ => return Err(format!("open: unrecognized option `--{name}'\n{OPEN_USAGE}")),
            }
            continue;
        }
        if word.len() > 1 && word.starts_with('-') {
            let flags: Vec<char> = word[1..].chars().collect();
            let mut place = 0;
            while place < flags.len() {
                let flag = flags[place];
                place += 1;
                match flag {
                    'n' => call.new_copy = true,
                    'g' | 'j' | 'F' => {}
                    'W' => call.wait = true,
                    'e' => call.text_edit = true,
                    't' => call.text_editor = true,
                    'R' => return Err(NO_FINDER.to_string()),
                    'f' | 'h' => return Err(not_here(&format!("-{flag}"))),
                    'a' | 'b' | 'u' | 's' | 'i' | 'o' => {
                        // its value: the rest of this word, else the next word. An empty one is none.
                        let value = if place < flags.len() {
                            flags[place..].iter().collect::<String>()
                        } else {
                            at += 1;
                            words.get(at - 1).filter(|value| !value.is_empty()).cloned().ok_or_else(|| needs(&flag.to_string()))?
                        };
                        place = flags.len();
                        match flag {
                            'a' => call.app = Some(value),
                            'b' => call.bundle = Some(value),
                            'u' => call.items.push((value, true)),
                            _ => return Err(not_here(&format!("-{flag}"))),
                        }
                    }
                    _ => return Err(format!("open: invalid option -- {flag}\n{OPEN_USAGE}")),
                }
            }
            continue;
        }
        call.items.push((word.to_string(), false));
    }
    Ok(call)
}

/// One thing the Agent screen is asked to open: an app, with files and links
/// or none. With no app it is the one macOS opens the file or link with.
#[derive(Default)]
struct Start {
    app: Option<String>,
    bundle: Option<String>,
    text_editor: bool,
    files: Vec<String>,
    links: Vec<String>,
    words: Vec<String>,
    new_copy: bool,
}

/// Whether a word of `open` is a link and no file: a scheme of two letters
/// or more, a colon, and more (https://..., mailto:...).
fn is_link(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once(':') else { return false };
    scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        && !rest.is_empty()
}

/// The path a file: link names (file:///Users/a/b%20c.txt), with its %xx read. None for any other link.
fn file_of_link(link: &str) -> Option<String> {
    let rest = link.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let (bytes, mut read, mut at) = (path.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let two = (bytes[at] == b'%').then(|| path.get(at + 1..at + 3)).flatten().and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match two {
            Some(byte) => {
                read.push(byte);
                at += 3;
            }
            None => {
                read.push(bytes[at]);
                at += 1;
            }
        }
    }
    Some(String::from_utf8_lossy(&read).into_owned())
}

/// Whether a folder is one macOS shows and opens as a single file (an Xcode
/// project, an .rtfd text): asked of macOS, through the Python this runs in.
/// False when it cannot be asked.
fn is_package(path: &Path) -> bool {
    let asked = Python::try_attach(|py| -> PyResult<bool> {
        let workspace = py.import("AppKit")?.getattr("NSWorkspace")?.call_method0("sharedWorkspace")?;
        workspace.call_method1("isFilePackageAtPath_", (path.to_string_lossy(),))?.extract()
    });
    matches!(asked, Some(Ok(true)))
}

/// What an `open` call asks of the Agent screen, in the order of its words.
/// `folder` is where the call was made: a file is named from there. Err is
/// what the call prints in place of opening anything.
fn starts_of(call: OpenCall, folder: &str) -> Result<Vec<Start>, String> {
    let named = call.app.is_some() || call.bundle.is_some() || call.text_edit || call.text_editor;
    if !named && call.items.is_empty() {
        return Err(OPEN_USAGE.to_string());
    }
    // The folder of the call is not known when it is gone (removed under the command).
    // A name that is no whole path would then be read from this process's own folder.
    let from_here = |path: &str| !Path::new(path).is_absolute();
    let by_folder = call.items.iter().any(|(item, as_link)| !as_link && !is_link(item) && from_here(item))
        || call.app.as_deref().is_some_and(|app| app.contains('/') && from_here(app));
    if folder.is_empty() && by_folder {
        return Err("open: the folder this command runs in is not there any more. Name the file by its whole path.".to_string());
    }
    let whole = |path: &str| if Path::new(path).is_absolute() { PathBuf::from(path) } else { Path::new(folder).join(path) };
    // The app, when one is named. A name stands for an installed app ("brave" is Brave
    // Browser); one that matches none goes to the Agent screen as it is, which says that
    // the app is not there.
    let app = match (&call.app, call.text_edit) {
        (Some(name), _) if name.contains('/') => Some(whole(name).to_string_lossy().into_owned()),
        (Some(name), _) => {
            let name = name.strip_suffix(".app").unwrap_or(name);
            Some(app_named(name).map_or(name.to_string(), |(_, path)| path))
        }
        (None, true) => Some(TEXT_EDIT.to_string()),
        (None, false) => None,
    };
    let finder = |app: &str| app.eq_ignore_ascii_case("finder") || app.trim_end_matches('/').ends_with("/Finder.app");
    if app.as_deref().is_some_and(finder) || call.bundle.as_deref().is_some_and(|id| id.eq_ignore_ascii_case("com.apple.finder")) {
        return Err(NO_FINDER.to_string());
    }
    let one = |files: Vec<String>, links: Vec<String>, app: Option<String>| Start {
        bundle: if app.is_none() { call.bundle.clone() } else { None },
        text_editor: call.text_editor && app.is_none() && call.bundle.is_none(),
        app,
        files,
        links,
        words: call.words.clone(),
        new_copy: call.new_copy,
    };
    let (mut files, mut links, mut starts) = (Vec::new(), Vec::new(), Vec::new());
    for (item, as_link) in &call.items {
        let file = if *as_link { None } else { file_of_link(item).or_else(|| (!is_link(item) || whole(item).exists()).then(|| item.clone())) };
        let Some(file) = file else {
            if named { links.push(item.clone()) } else { starts.push(one(Vec::new(), vec![item.clone()], None)) }
            continue;
        };
        let path = whole(&file);
        if !path.exists() {
            return Err(format!("The file {} does not exist.", path.display()));
        }
        let text = path.to_string_lossy().into_owned();
        if named {
            files.push(text);
        } else if path.is_dir() && path.extension().is_some_and(|ending| ending == "app") {
            starts.push(one(Vec::new(), Vec::new(), Some(text))); // open /Applications/Notes.app starts Notes
        } else if path.is_dir() && !is_package(&path) {
            return Err(NO_FOLDER.to_string());
        } else {
            starts.push(one(vec![text], Vec::new(), None));
        }
    }
    if named {
        starts.push(one(files, links, app));
    }
    Ok(starts)
}

/// Asks the Agent screen for one start (AgentScreen.open,
/// agent_screen/mac/service.py): Ok(the app's process id and its name) or
/// Err(its own words on why not). Python is taken for it: the Agent screen's
/// bridge is Python.
fn ask_agent_screen(start: &Start) -> Result<(i32, String), String> {
    let asked = Python::try_attach(|py| -> PyResult<Result<(i32, String), String>> {
        let service = py.import("AutoCua.agent_screen.mac.service")?;
        let how = PyDict::new(py);
        how.set_item("app", start.app.as_deref())?;
        how.set_item("bundle", start.bundle.as_deref())?;
        how.set_item("text", start.text_editor)?;
        how.set_item("files", &start.files)?;
        how.set_item("links", &start.links)?;
        how.set_item("words", &start.words)?;
        how.set_item("new_copy", start.new_copy)?;
        let opened = service.getattr("agent_screen")?.call0().and_then(|screen| screen.call_method("open", (), Some(&how)));
        match opened {
            Ok(opened) => {
                let (pid, name) = opened.extract::<(i32, String)>()?;
                let logger = py.import("logging")?.call_method1("getLogger", (LOGGER,))?;
                logger.call_method1("info", (format!("Opened on the Agent screen: {name} (process {pid})"),))?;
                Ok(Ok((pid, name)))
            }
            // Its own words say what could not open there and why.
            Err(e) if e.is_instance(py, &service.getattr("AgentScreenError")?) => Ok(Err(e.value(py).to_string())),
            Err(e) => Err(e),
        }
    });
    match asked {
        Some(Ok(done)) => done,
        Some(Err(e)) => Err(format!("the Agent screen could not be asked: {e}")),
        None => Err("the Agent screen run has ended".to_string()),
    }
}

/// Whether the command that made a call is gone (it ended, or was stopped):
/// its end of the socket is closed. Looks without taking anything and does
/// not wait.
fn hung_up(stream: &UnixStream) -> bool {
    let mut byte = 0u8;
    let got = unsafe { libc::recv(stream.as_raw_fd(), (&mut byte as *mut u8).cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT) };
    got == 0
}

/// The answer to one `open` call of a command: every start it asks for is
/// done on the Agent screen, in order, up to the first that cannot be.
/// `gone` says whether the command that made the call has ended, or its run.
fn open_reply(folder: &str, words: &[String], gone: &dyn Fn() -> bool) -> Reply {
    let call = match read_open(words) {
        Ok(call) => call,
        Err(why) => return Reply::failed(&why),
    };
    let wait = call.wait;
    let starts = match starts_of(call, folder) {
        Ok(starts) => starts,
        Err(why) => return Reply::failed(&why),
    };
    let name_of = |path: &String| Path::new(path).file_name().map_or(path.clone(), |name| name.to_string_lossy().into_owned());
    let (mut out, mut pids) = (String::new(), Vec::new());
    for start in &starts {
        if gone() {
            break; // the command was stopped: what it had not opened yet stays closed
        }
        match ask_agent_screen(start) {
            Ok((pid, name)) => {
                pids.push(pid);
                let items: Vec<String> = start.files.iter().map(name_of).chain(start.links.iter().cloned()).collect();
                out.push_str(&match items.is_empty() {
                    true => format!("Opened {name} on the Agent screen.\n"),
                    false => format!("Opened {} in {name} on the Agent screen.\n", items.join(", ")),
                });
            }
            Err(why) => return Reply { code: 1, out, err: format!("{why}\n") },
        }
    }
    // -W: until the apps have ended, for as long as the command waits for it. Signal 0
    // sends nothing: it asks whether the process is there.
    while wait && !gone() && pids.iter().any(|&pid| unsafe { libc::kill(pid, 0) } == 0) {
        thread::sleep(Duration::from_millis(200));
    }
    Reply { code: 0, out, err: String::new() }
}

/// One `osascript` call, its words read as the program itself reads them.
#[derive(Default)]
struct ScriptCall {
    /// -l: the language. AppleScript when none; "JavaScript" is JXA.
    language: Option<String>,
    /// -s: how the result is printed, each as it was given.
    print: Vec<String>,
    /// -e: the lines of the script.
    lines: Vec<String>,
    /// The script's file, when it has no -e line.
    file: Option<String>,
    /// The words for the script's own `on run`.
    arguments: Vec<String>,
}

/// The words of an `osascript` call, read. Err is what the call prints in
/// place of running anything.
fn read_osascript(words: &[String]) -> Result<ScriptCall, String> {
    let mut call = ScriptCall::default();
    let mut at = 0;
    while at < words.len() {
        let word = words[at].as_str();
        if word == "--" {
            at += 1;
            break;
        }
        if word.len() < 2 || !word.starts_with('-') {
            break;
        }
        at += 1;
        let flags: Vec<char> = word[1..].chars().collect();
        let mut place = 0;
        while place < flags.len() {
            let flag = flags[place];
            place += 1;
            match flag {
                'i' => return Err(NO_INTERACTIVE.to_string()),
                'l' | 'e' | 's' => {
                    // its value: the rest of this word, else the next word
                    let value = if place < flags.len() {
                        flags[place..].iter().collect::<String>()
                    } else {
                        at += 1;
                        let needs = || format!("osascript: option requires an argument -- {flag}\n{OSASCRIPT_USAGE}");
                        words.get(at - 1).cloned().ok_or_else(needs)?
                    };
                    place = flags.len();
                    match flag {
                        'l' => call.language = Some(value),
                        'e' => call.lines.push(value),
                        _ => call.print.push(value),
                    }
                }
                _ => return Err(format!("osascript: illegal option -- {flag}\n{OSASCRIPT_USAGE}")),
            }
        }
    }
    let mut rest = words[at..].iter().cloned();
    if call.lines.is_empty() {
        call.file = rest.next();
    }
    call.arguments = rest.collect();
    Ok(call)
}

/// An app a script names: by its name (or the path of its .app), or by its bundle id.
#[derive(PartialEq)]
enum Named {
    App(String),
    Bundle(String),
}

/// The apps a script names, in its order: every text between quotes that
/// stands after one of the words that name an app. In AppleScript:
/// application "X", app "X", application id "X", and process "X" (System
/// Events presses the buttons of that process). In JXA: Application("X"),
/// and processes.byName("X") or processes["X"]. A name the script builds
/// while it runs is not seen.
fn named_in(text: &str, jxa: bool) -> Vec<Named> {
    let ends_with_word = |before: &str, word: &str| {
        before.strip_suffix(word).is_some_and(|rest| !rest.ends_with(|c: char| c.is_alphanumeric() || c == '_'))
    };
    let (chars, mut found, mut at) = (text.char_indices().collect::<Vec<_>>(), Vec::new(), 0);
    while at < chars.len() {
        let (start, quote) = chars[at];
        at += 1;
        if quote != '"' && !(jxa && matches!(quote, '\'' | '`')) {
            continue;
        }
        // the text up to the quote that ends it (a \ takes the sign after it)
        let (mut said, mut closed) = (String::new(), false);
        while at < chars.len() {
            let sign = chars[at].1;
            at += 1;
            if sign == '\\' && at < chars.len() {
                said.push(chars[at].1);
                at += 1;
            } else if sign == quote {
                closed = true;
                break;
            } else {
                said.push(sign);
            }
        }
        if !closed || said.trim().is_empty() {
            continue;
        }
        // the few words before the quote
        let mut from = start.saturating_sub(64);
        while !text.is_char_boundary(from) {
            from += 1;
        }
        let before = text[from..start].trim_end().to_lowercase();
        let named = if jxa {
            if before.ends_with("application(") {
                let id = !said.contains('/') && !said.contains(' ') && said.contains('.') && !said.ends_with(".app");
                Some(if id { Named::Bundle(said) } else { Named::App(said) })
            } else if before.ends_with("processes.byname(") || before.ends_with("processes[") {
                Some(Named::App(said))
            } else {
                None
            }
        } else if ends_with_word(&before, "application id") || ends_with_word(&before, "app id") {
            Some(Named::Bundle(said))
        } else if ["application", "app", "process"].iter().any(|word| ends_with_word(&before, word)) {
            Some(Named::App(said))
        } else {
            None
        };
        if let Some(named) = named {
            if !found.contains(&named) {
                found.push(named);
            }
        }
    }
    found
}

/// Why a script cannot run on the Agent screen, when it holds one of the
/// things that act on the person's own screen whatever app the script names:
/// typed keys and a click by point (they go to what is in front there), a
/// shell inside the script (its `open` is not the run's own), and a link
/// opened by the script itself. None for a script with none of them.
fn not_for_agent_screen(text: &str, jxa: bool) -> Option<&'static str> {
    let low = text.to_lowercase();
    if jxa {
        // click(null, {at: [x, y]}): a click with a point among its words
        let by_point = low.match_indices("click(").any(|(at, _)| {
            let words: String = low[at..].chars().take_while(|&c| c != ')').take(300).collect();
            words.contains("at:") || words.contains("at :")
        });
        return if low.contains("keystroke(") || low.contains("keycode(") {
            Some(NO_TYPING)
        } else if by_point {
            Some(NO_POINT)
        } else if low.contains("doshellscript(") {
            Some(NO_INNER_SHELL)
        } else if low.contains("openlocation(") {
            Some(NO_OPEN_LOCATION)
        } else {
            None
        };
    }
    if low.contains("keystroke") || low.contains("key code") {
        Some(NO_TYPING)
    } else if low.contains("click at") {
        Some(NO_POINT)
    } else if low.contains("do shell script") {
        Some(NO_INNER_SHELL)
    } else if low.contains("open location") {
        Some(NO_OPEN_LOCATION)
    } else {
        None
    }
}

/// The script without what only brings an app in front: on the Agent screen
/// the app is started and shown there before the script runs, and in front
/// it would take the person's keyboard. In AppleScript the lines `activate`
/// and `launch`, alone or as `tell application "X" to activate` and
/// `activate application "X"`, and a line that sets `frontmost` to true
/// (System Events: `set frontmost of process "X" to true`). In JXA
/// `.activate()` and `.launch()` become `.name()` and `.frontmost = true`
/// becomes `.frontmost()`, which only read.
fn without_front(text: &str, jxa: bool) -> String {
    if jxa {
        return text
            .replace(".activate()", ".name()")
            .replace(".launch()", ".name()")
            .replace(".frontmost = true", ".frontmost()")
            .replace(".frontmost=true", ".frontmost()");
    }
    let only_front = |line: &str| {
        let low = line.trim().to_lowercase();
        let told = (low.starts_with("tell application ") || low.starts_with("tell app "))
            && (low.ends_with(" to activate") || low.ends_with(" to launch"));
        let of_one = ["activate application ", "activate app ", "launch application ", "launch app "].iter().any(|start| low.starts_with(start));
        // what the line's last `set` sets is `frontmost`, and it sets it to true
        let set_front = low.ends_with(" to true") && low.rfind("set ").is_some_and(|at| low[at..].contains("frontmost"));
        matches!(low.as_str(), "activate" | "launch") || told || of_one || set_front
    };
    text.split('\n').filter(|line| !only_front(line)).collect::<Vec<_>>().join("\n")
}

/// The copies of an app of the Agent screen (by its process id there) that
/// run and are not the agent's (AgentScreen.others): the person's own.
fn other_copies(pid: i32) -> Result<Vec<i32>, String> {
    let asked = Python::try_attach(|py| -> PyResult<Vec<i32>> {
        let screen = py.import("AutoCua.agent_screen.mac.service")?.getattr("agent_screen")?.call0()?;
        screen.call_method1("others", (pid,))?.extract()
    });
    match asked {
        Some(Ok(pids)) => Ok(pids),
        Some(Err(e)) => Err(format!("the Agent screen could not be asked: {e}")),
        None => Err("the Agent screen run has ended".to_string()),
    }
}

/// What a call gets back: an answer of this process's own, or the words of
/// a program the call runs in its own place.
enum Verdict {
    Exit(Reply),
    Run(Vec<String>),
}

/// The answer to one `osascript` call of a command. The script is read
/// before it runs, by its text (its -e lines, its file, or what the command
/// gives it on stdin, which `stdin` fetches):
///
///   - a script that types keys, clicks by point, runs a shell or opens a
///     link by itself is not run: those act on the person's own screen
///     (`not_for_agent_screen`)
///   - every app it names is started on the Agent screen first, when it does
///     not run there yet. Finder is the person's alone, so a script that
///     names it is not run. System Events has no screen side and is not
///     started
///   - when a copy of such an app also runs on the person's own screen the
///     script is not run: macOS sends it to one of the two copies, and a
///     script cannot say which
///   - what only brings an app in front is left out (`without_front`)
///
/// Then the real osascript runs it, in the call's own place: the command
/// gets its output, its exit code and its wait as from the program itself.
fn script_verdict(folder: &str, words: &[String], stdin: &mut dyn FnMut() -> Option<Vec<u8>>, gone: &dyn Fn() -> bool) -> Verdict {
    let refused = |why: &str| Verdict::Exit(Reply::failed(why));
    let call = match read_osascript(words) {
        Ok(call) => call,
        Err(why) => return refused(&why),
    };
    let jxa = call.language.as_deref().is_some_and(|language| language.eq_ignore_ascii_case("javascript"));
    let text = if !call.lines.is_empty() {
        call.lines.join("\n")
    } else {
        let bytes = match &call.file {
            Some(file) => {
                let path = Path::new(file);
                if folder.is_empty() && !path.is_absolute() {
                    return refused("osascript: the folder this command runs in is not there any more. Name the file by its whole path.");
                }
                let path = if path.is_absolute() { path.to_path_buf() } else { Path::new(folder).join(path) };
                if path.is_dir() {
                    return refused(NO_COMPILED); // a script bundle (.scptd) or an applet
                }
                match std::fs::read(&path) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        let why = e.to_string();
                        return refused(&format!("osascript: {file}: {}", why.split(" (os error").next().unwrap_or(&why)));
                    }
                }
            }
            None => match stdin() {
                Some(bytes) => bytes,
                None => return refused("osascript: the script could not be read"),
            },
        };
        match String::from_utf8(bytes) {
            Ok(text) if !text.contains('\0') => text,
            _ => return refused(NO_COMPILED), // a compiled script (.scpt)
        }
    };
    if let Some(why) = not_for_agent_screen(&text, jxa) {
        return refused(why);
    }
    for named in named_in(&text, jxa) {
        let start = match named {
            Named::Bundle(id) if id.eq_ignore_ascii_case("com.apple.finder") => return refused(NO_FINDER),
            Named::Bundle(id) if id.eq_ignore_ascii_case("com.apple.systemevents") => continue,
            Named::Bundle(id) => Start { bundle: Some(id), ..Start::default() },
            Named::App(name) => {
                let short = name.trim_end_matches('/').rsplit('/').next().unwrap_or(&name);
                let short = short.strip_suffix(".app").unwrap_or(short);
                if short.eq_ignore_ascii_case("finder") {
                    return refused(NO_FINDER);
                }
                if short.eq_ignore_ascii_case("system events") {
                    continue;
                }
                let app = if name.contains('/') { name.clone() } else { app_named(short).map_or(short.to_string(), |(_, path)| path) };
                Start { app: Some(app), ..Start::default() }
            }
        };
        if gone() {
            return Verdict::Exit(Reply { code: 1, out: String::new(), err: String::new() });
        }
        let (pid, name) = match ask_agent_screen(&start) {
            Ok(started) => started,
            Err(why) => return refused(&why),
        };
        match other_copies(pid) {
            Ok(others) if others.is_empty() => {}
            Ok(_) => {
                return refused(&format!(
                    "Not run: {name} also runs on the person's own screen. A script cannot say which of the two copies it means, so it could act on the person's."
                ))
            }
            Err(why) => return refused(&why),
        }
    }
    let script = without_front(&text, jxa);
    if script.trim().is_empty() {
        // It only brought its app in front: the app is on the Agent screen now, and that is all of it.
        return Verdict::Exit(Reply { code: 0, out: String::new(), err: String::new() });
    }
    let mut run = vec![OSASCRIPT.to_string()];
    if let Some(language) = &call.language {
        run.extend(["-l".to_string(), language.clone()]);
    }
    for print in &call.print {
        run.extend(["-s".to_string(), print.clone()]);
    }
    run.extend(["-e".to_string(), script]);
    run.extend(call.arguments.iter().cloned());
    Verdict::Run(run)
}

/// One call from a command: its line read, the call done, its answer written.
/// The line is the tool's name, the number of the shell the command belongs
/// to, the folder the call was made in, and the call's words, the last two
/// in hex. The answer is "exit", the code, and what to print on stdout and
/// stderr, in hex; or "run" and the words of the program the call runs in
/// its place, in hex. Before it, "stdin" asks for what the command gives the
/// call on stdin, which comes back as one line of hex.
fn answer(stream: UnixStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut fields = line.split_whitespace();
    let tool = fields.next().unwrap_or_default();
    let shell = fields.next().and_then(|number| number.parse::<u64>().ok()).unwrap_or(0);
    let texts: Option<Vec<String>> = fields.map(plain).collect();
    let gone = || !lives(shell) || hung_up(&stream);
    let verdict = match (tool, texts.as_deref()) {
        // A command that outlived its run (a job left in the background): nothing is done for it.
        _ if !lives(shell) => Verdict::Exit(Reply::failed(&format!("{tool}: not done: the Agent screen run this command belongs to has ended"))),
        ("open", Some([folder, words @ ..])) => Verdict::Exit(open_reply(folder, words, &gone)),
        ("osascript", Some([folder, words @ ..])) => {
            // A script of up to 4 MB, as one line of hex.
            let mut stdin = || -> Option<Vec<u8>> {
                (&stream).write_all(b"stdin\n").ok()?;
                let mut sent = String::new();
                (&mut reader).take(8 << 20).read_line(&mut sent).ok()?;
                sent.ends_with('\n').then(|| unhexed(sent.trim())).flatten()
            };
            script_verdict(folder, words, &mut stdin, &gone)
        }
        _ => Verdict::Exit(Reply::failed("the Agent screen run could not read this call")),
    };
    let said = match verdict {
        Verdict::Exit(reply) => format!("exit {} {} {}\n", reply.code, hexed(reply.out.as_bytes()), hexed(reply.err.as_bytes())),
        Verdict::Run(words) => format!("run {}\n", words.iter().map(|word| hexed(word.as_bytes())).collect::<Vec<_>>().join(" ")),
    };
    (&stream).write_all(said.as_bytes())
}

/// The name a command of an Agent screen run finds the number of its shell
/// under, in its environment. The run's `open` passes it on with its call.
const SHELL_NUMBER: &str = "AutoCua_AGENT_SCREEN_SHELL";

/// The shells of Agent screen runs this process has now, by their numbers
/// (the first is 1). A call is done only for one of them: a command that
/// outlived its run is told that the run has ended.
static SHELLS: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static NEXT_SHELL: AtomicU64 = AtomicU64::new(1);

fn lives(shell: u64) -> bool {
    SHELLS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(&shell)
}

/// What this process keeps for the shells of its Agent screen runs, in a
/// folder only this user can read (/tmp/autocua-agent-screen-<user>-<process>-<n>):
///
///   bin/open, bin/osascript   what a command of a run gets under these two
///                             names, since the folder is first in its PATH:
///                             the call goes to this process (ASK), however
///                             deep in the command it stands (a longer line, a
///                             script, Python). `open` is done on the Agent
///                             screen, and a script is read before the real
///                             osascript runs it
///   s                         the socket the calls come in on, answered on
///                             threads of this process
///   ph/etc/paths, ...         the lists a login shell builds its PATH from,
///                             with `bin` first (see `make`)
///   groups                    the process group of every command, one a line:
///                             each command writes its own as its first step.
///                             The Agent screen reads it (AgentScreen.own):
///                             what a command starts by itself, a program run
///                             by its path or a window a script makes, is
///                             taken on as an app of the agent, and its
///                             windows are moved onto the Agent screen
///
/// A command also gets BROWSER set to bin/open: what opens a link by itself
/// and asks BROWSER how (Python's webbrowser, cargo, gh) opens it on the
/// Agent screen.
///
/// It is made with the first command of an Agent screen run and stays for as
/// long as the process, also between runs: a job a run left in the background
/// still finds the two here and not the programs of those names, and is told
/// that its run has ended. The folder of a process that has ended is taken
/// away when a later process makes its own.
struct Desk {
    folder: PathBuf,
    /// What goes in front of every command: the folder of the two first in
    /// PATH, also for a login shell, and BROWSER.
    before: String,
    /// The file the commands write their process groups to.
    groups: PathBuf,
}

static DESK: Mutex<Option<Arc<Desk>>> = Mutex::new(None);

impl Desk {
    /// `python`: the Python this process runs in, which the two calls run their few lines with.
    fn make(python: &str) -> std::io::Result<Desk> {
        let (user, process) = (unsafe { libc::getuid() }, std::process::id());
        Desk::clear_old(user);
        // A new folder of this user's own: made here, so nothing was put in it by anyone else.
        let mut number = 0;
        let folder = loop {
            let folder = PathBuf::from(format!("/tmp/{DESK_NAME}-{user}-{process}-{number}"));
            match DirBuilder::new().mode(0o700).create(&folder) {
                Ok(()) => break folder,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && number < 1000 => number += 1,
                Err(e) => return Err(e),
            }
        };
        let made = (|| {
            let (bin, socket) = (folder.join("bin"), folder.join("s"));
            DirBuilder::new().mode(0o700).create(&bin)?;
            let ask = folder.join("ask.py");
            std::fs::write(&ask, ASK.replace("{socket}", &socket.to_string_lossy()).replace("{shell}", SHELL_NUMBER))?;
            for tool in ["open", "osascript"] {
                let lines = format!(
                    "#!/bin/sh\n# AutoCua, an Agent screen run: in the run's shell commands this stands in for `{tool}`.\n\
                     # The call goes to the run, which does it on the Agent screen.\nexec {} -I -S {} {tool} \"$@\"\n",
                    quoted(python),
                    quoted(&ask.to_string_lossy())
                );
                std::fs::write(bin.join(tool), lines)?;
                std::fs::set_permissions(bin.join(tool), std::fs::Permissions::from_mode(0o700))?;
            }
            // A login shell (zsh -l, bash -lc) builds its PATH anew with path_helper: the
            // folders of the lists in /etc first, and what was first before after them (seen
            // on macOS 27: `bash -lc` found /usr/bin/open). PATH_HELPER_ROOT names another
            // folder to read the lists from: this one, with `bin` first and then what the
            // system's own lists hold.
            let lists = folder.join("ph").join("etc");
            DirBuilder::new().mode(0o700).recursive(true).create(&lists)?;
            for list in ["paths", "manpaths"] {
                let own = std::fs::read_to_string(Path::new("/etc").join(list)).unwrap_or_default();
                let first = if list == "paths" { format!("{}\n", bin.display()) } else { String::new() };
                std::fs::write(lists.join(list), format!("{first}{own}"))?;
                let more = lists.join(format!("{list}.d"));
                DirBuilder::new().mode(0o700).create(&more)?;
                let system = std::fs::read_dir(Path::new("/etc").join(format!("{list}.d")));
                for entry in system.into_iter().flatten().flatten().filter(|entry| entry.path().is_file()) {
                    std::fs::copy(entry.path(), more.join(entry.file_name()))?;
                }
            }
            std::fs::write(folder.join("groups"), "")?;
            Ok::<_, std::io::Error>((bin, UnixListener::bind(&socket)?))
        })();
        let (bin, listener) = match made {
            Ok(made) => made,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(e);
            }
        };
        thread::Builder::new().name("agent-screen-shell".to_string()).spawn(move || loop {
            match listener.accept() {
                // each call on a thread of its own: one that waits for its app holds up no other
                Ok((stream, _)) => drop(thread::spawn(move || {
                    let _ = answer(stream);
                })),
                Err(_) => thread::sleep(Duration::from_millis(100)),
            }
        })?;
        // ${PATH:+...}: with no PATH at all the folder stands alone, with no empty place after it
        // (an empty place in PATH is the folder a command happens to be in).
        let before = format!(
            "export PATH={}\"${{PATH:+:$PATH}}\" PATH_HELPER_ROOT={} BROWSER={}",
            quoted(&bin.to_string_lossy()),
            quoted(&folder.join("ph").to_string_lossy()),
            quoted(&bin.join("open").to_string_lossy())
        );
        let groups = folder.join("groups");
        Ok(Desk { folder, before, groups })
    }

    /// Takes away the folders of this user's processes that have ended, a day
    /// after their last command (each command writes to `groups`). Until then
    /// a job such a process left behind may still run with the folder in its
    /// PATH: with the folder gone it would find the programs of the two names.
    fn clear_old(user: u32) {
        let Ok(entries) = std::fs::read_dir("/tmp") else { return };
        let start = format!("{DESK_NAME}-{user}-");
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(process) = name.strip_prefix(&start).and_then(|rest| rest.split('-').next()).and_then(|pid| pid.parse::<i32>().ok()) else { continue };
            // A real folder of this user's, and no process of that id any more (signal 0 only asks).
            let ours = entry.metadata().is_ok_and(|about| about.is_dir() && about.uid() == user) && entry.file_type().is_ok_and(|kind| kind.is_dir());
            let gone = unsafe { libc::kill(process, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
            let last = entry.path().join("groups").metadata().or_else(|_| entry.metadata()).and_then(|about| about.modified());
            let old = last.ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age >= Duration::from_secs(24 * 3600));
            if ours && gone && old {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// Whether all a command needs of the folder is still there. /tmp is not
    /// this process's alone: a command of the run can empty it (rm -rf /tmp/*),
    /// and macOS clears what was not used for days. With the two gone a command
    /// would find the programs of those names, which act on the person's screen.
    fn whole(&self) -> bool {
        ["bin/open", "bin/osascript", "ask.py", "s", "ph/etc/paths", "groups"].iter().all(|part| self.folder.join(part).exists())
    }

    /// A command as the shell of a run gets it: the folder of the two calls
    /// first in its PATH and the number of its shell in its environment, its
    /// process group written to `groups` as its first step ($$: the sandbox
    /// starts each command's zsh as the first process of a group of its own),
    /// and /usr/bin/open and /usr/bin/osascript, where a command names one
    /// by that whole path, as the two of this folder.
    fn line(&self, shell: u64, command: &str) -> String {
        let mut line = command.to_string();
        for tool in ["open", "osascript"] {
            let (whole, own) = (format!("/usr/bin/{tool}"), self.folder.join("bin").join(tool).to_string_lossy().into_owned());
            let of_a_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '/');
            let (mut turned, mut rest) = (String::new(), line.as_str());
            while let Some(at) = rest.find(&whole) {
                let (before, after) = (&rest[..at], &rest[at + whole.len()..]);
                let part = before.chars().next_back().is_some_and(of_a_name) || after.chars().next().is_some_and(of_a_name);
                turned.push_str(before);
                turned.push_str(if part { &whole } else { &own });
                rest = after;
            }
            turned.push_str(rest);
            line = turned;
        }
        let groups = quoted(&self.groups.to_string_lossy());
        format!("{} {SHELL_NUMBER}={shell}; {{ print -r -- $$ >> {groups}; }} 2>/dev/null; {line}", self.before)
    }
}

/// What the shell tool (ShellService) runs its commands through in an Agent
/// screen run, in place of its own sandbox, which it is made with: `run` and
/// `get_cwd` are all the tool asks of a sandbox. The tool's reply reads as it
/// does on the person's screen.
///
/// A command runs in the sandbox as it is, with two things added. Its process
/// group is written down for the Agent screen, which takes on what the command
/// starts by itself (a program run by its path, a window a script makes) and
/// moves its windows there (see `Desk`). And `open` in it is the run's own,
/// wherever it stands in the command. That `open` asks the Agent screen:
///
///   open -a "<App>"        starts the app there, by its name or the path of
///                          its .app. A name is matched to an installed app
///                          (app_named: "brave" is Brave Browser). An app
///                          that is open there already gets no second copy
///                          (-n asks for one): its window comes on top.
///   open <file or link>    opens it there, with the app named or with the
///                          one macOS opens it with. An app that is open
///                          there already takes it.
///   a folder, -R           not done: they are Finder's, and Finder has one
///                          copy, on the person's own screen.
///
/// A browser built on Chromium (Brave, Chrome, Edge) runs there on a profile
/// folder of its own. The Agent screen says in words why an app cannot run
/// there (an Electron app, one that keeps to a single copy and runs already,
/// a name it does not know). `osascript` is the run's own too: the script is
/// read first, the apps it names are started on the Agent screen, and then
/// the real osascript runs it (see `script_verdict`).
#[pyclass(frozen, module = "AutoCua.agent_native.mac.controller.tool.shell")]
pub struct AgentScreenShell {
    /// The shell tool's own sandbox: every command runs there.
    #[pyo3(get)]
    sandbox: Py<PyAny>,
    /// Its number among the shells of this process: its commands carry it, and
    /// their calls are done for as long as this shell is there (see `answer`).
    number: u64,
}

impl Drop for AgentScreenShell {
    fn drop(&mut self) {
        SHELLS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).retain(|&shell| shell != self.number);
    }
}

#[pymethods]
impl AgentScreenShell {
    #[new]
    fn new(sandbox: Py<PyAny>) -> Self {
        let number = NEXT_SHELL.fetch_add(1, Ordering::SeqCst);
        SHELLS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(number);
        AgentScreenShell { sandbox, number }
    }

    /// Run one command of the shell tool in an Agent screen run.
    #[pyo3(signature = (command, input_text = None))]
    fn run<'py>(
        &self,
        py: Python<'py>,
        command: Bound<'py, PyAny>,
        input_text: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        // What is no text is the sandbox's to answer, as on the person's screen.
        let Ok(text) = command.extract::<String>() else {
            return self.sandbox.bind(py).call_method1("run", (command, input_text));
        };
        let desk = {
            let mut desk = DESK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            // Looked at before every command: one that is not whole any more is made anew,
            // under the name it had, so that what still runs with it in its PATH finds the
            // two again.
            if desk.as_ref().is_some_and(|desk| !desk.whole()) {
                if let Some(broken) = desk.take() {
                    let _ = std::fs::remove_dir_all(&broken.folder);
                }
            }
            if desk.is_none() {
                let python = py.import("sys")?.getattr("executable")?.extract::<Option<String>>()?.unwrap_or_default();
                let made = if python.is_empty() { Err("this Python does not say where it is".to_string()) } else { Desk::make(&python).map_err(|e| e.to_string()) };
                match made {
                    Ok(made) => *desk = Some(Arc::new(made)),
                    Err(why) => {
                        // Not run at all: without its own `open` a command could open something on the person's screen.
                        let refused = PyDict::new(py);
                        refused.set_item("success", false)?;
                        refused.set_item("error", format!("Not run: the shell of the Agent screen could not be set up: {why}"))?;
                        return Ok(refused.into_any());
                    }
                }
            }
            desk.clone().expect("made above")
        };
        // The Agent screen, when one runs, is told where the commands write their groups
        // (once: AgentScreen.own). A command is not held up by a failure here: what it
        // starts by itself is then not kept on the Agent screen, as before.
        let told = py.import("AutoCua.agent_screen.mac.service").and_then(|service| {
            let screen = service.call_method0("running")?;
            if !screen.is_none() {
                screen.call_method1("own", (desk.groups.to_string_lossy(),))?;
            }
            Ok(())
        });
        if let Err(e) = told {
            let logger = py.import("logging")?.call_method1("getLogger", (LOGGER,))?;
            logger.call_method1("warning", (format!("The Agent screen was not told the commands' process groups: {e}"),))?;
        }
        self.sandbox.bind(py).call_method1("run", (desk.line(self.number, &text), input_text))
    }

    /// The folder the commands run in: the sandbox's.
    fn get_cwd<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.sandbox.bind(py).call_method0("get_cwd")
    }
}

// ---------------------------------------------------------------- its part

/// Fills AutoCua.agent_native.mac.controller.tool.shell.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(answer_permission_questions, m)?)?;
    m.add_class::<AgentScreenShell>()
}
