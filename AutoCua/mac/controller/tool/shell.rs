//! shell: the Mac's own side of two tools of computer use, `shell` and
//! `applescript` (mac/controller/view.py uses both from here).
//!
//! The shell tool itself is the one every system shares
//! (universal_tool/shell/service.rs): it runs a command in zsh and shapes the
//! reply the model reads. The Mac has no open_app tool: the model opens an
//! app with the shell (`open -a "<App>"`; the rules are in the shell tool's
//! text, mac/tool_registry/service.rs). Two things are the Mac's own:
//!
//!   AgentScreenShell     what the shell tool runs its commands through in an
//!                        Agent screen run, in place of its own sandbox
//!                        (view.py's `control` puts it there, as Windows puts
//!                        its _SecondDesktopShell). On a Mac a command has no
//!                        screen of its own, so the one command that opens an
//!                        app, `open -a "<App>"`, is not run: the Agent screen
//!                        starts the app (AgentScreen.launch,
//!                        agent_screen/mac/service.py) and it opens there. Any
//!                        other use of `open`, and osascript, would act on the
//!                        person's own screen: it is not run, and the reply
//!                        says what to do. Every other command runs as it does
//!                        on the person's screen.
//!   AppleScriptService   the `applescript` tool: the app is brought in front
//!                        (or started), then the model's whole script runs
//!                        with osascript, while a watcher accepts the
//!                        permission question macOS may ask.
//!
//! The AppleScript tool starts an app that does not run yet, by its name
//! ("chrome" is Google Chrome), and the Agent screen is given the path of the
//! .app a name stands for: what open_app.py did, kept here for the two.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use pyo3::prelude::*;
use pyo3::types::PyDict;

/// The name the log lines of this file go under.
const LOGGER: &str = "AutoCua.mac.controller.tool.shell";

/// How long osascript may take: one of this file's own questions, one look
/// for a permission question, and the model's script.
const ASK_LIMIT: Duration = Duration::from_secs(5);
const WATCH_LIMIT: Duration = Duration::from_secs(3);
const SCRIPT_LIMIT: Duration = Duration::from_secs(30);

// ------------------------------------------------------------ a program run

/// What a program printed and how it ended. `code` is None when it was
/// stopped at its time limit or by a signal.
struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
    timed_out: bool,
}

/// Runs a program and waits for it, up to `limit` when there is one: at the
/// limit it is ended. What it prints is read on two threads, so a program
/// that prints a lot never waits on a full pipe.
fn run_program(program: &str, args: &[&str], limit: Option<Duration>) -> std::io::Result<Ran> {
    fn reader(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        })
    }
    let mut child =
        Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let end = limit.map(|limit| Instant::now() + limit);
    let code = loop {
        match child.try_wait()? {
            Some(status) => break status.code(),
            None if end.is_some_and(|end| Instant::now() >= end) => {
                let _ = child.kill();
                let _ = child.wait();
                // What it printed is not waited for: a program it started may still hold the pipes.
                return Ok(Ran { code: None, out: String::new(), err: String::new(), timed_out: true });
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };
    // Every line ending is \n, as Python gives a program's text: AppleScript ends its lines with \r.
    let words = |reader: thread::JoinHandle<Vec<u8>>| {
        String::from_utf8_lossy(&reader.join().unwrap_or_default()).replace("\r\n", "\n").replace('\r', "\n")
    };
    Ok(Ran { code, out: words(out), err: words(err), timed_out: false })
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

/// A text as AppleScript reads it between double quotes.
fn applescript_text(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The app Launch Services knows by a name: (its name, the path of its
/// .app). It finds a registered app wherever it lives, also outside the
/// folders index_applications reads. It can be slow, so it is only asked
/// when the folders gave nothing.
fn launch_services_app(name: &str) -> Option<(String, String)> {
    let question = format!("POSIX path of (path to application \"{}\")", applescript_text(name));
    let ran = run_program("osascript", &["-e", &question], Some(ASK_LIMIT)).ok()?;
    if ran.code != Some(0) {
        return None;
    }
    let path = ran.out.trim().trim_end_matches('/').to_string();
    let found = Path::new(&path).file_name()?.to_string_lossy().strip_suffix(".app")?.to_string();
    Path::new(&path).is_dir().then_some((found, path))
}

// ------------------------------------------------- the AppleScript tool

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

/// Does `work` while a watcher accepts the permission questions of macOS. A
/// script that drives another app for the first time can raise one or more
/// (Automation, then Local Network), and osascript waits until each is
/// answered. The watcher looks once a second, and again at once after a yes,
/// so two questions in a row both go without a wait.
fn with_permission_watcher<T>(logs: &Logs, work: impl FnOnce() -> T) -> T {
    let (stop, stopped) = mpsc::channel::<()>();
    let (done, finished) = mpsc::channel::<()>();
    let watcher_logs = logs.clone();
    thread::spawn(move || {
        loop {
            if !matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                break;
            }
            if accepted_permission_question(&watcher_logs) {
                continue; // another question may wait behind this one
            }
            if !matches!(stopped.recv_timeout(Duration::from_secs(1)), Err(mpsc::RecvTimeoutError::Timeout)) {
                break;
            }
        }
        let _ = done.send(());
    });
    let result = work();
    let _ = stop.send(());
    // A look that still runs is given 2 seconds, then left to end by itself.
    let _ = finished.recv_timeout(Duration::from_secs(2));
    result
}

/// Whether an app of that name runs, asked of System Events.
fn is_app_running(app_name: &str) -> bool {
    let script = format!(
        "\n        tell application \"System Events\"\n            return (name of processes) contains \"{}\"\n        end tell\n    ",
        applescript_text(app_name)
    );
    matches!(run_program("osascript", &["-e", &script], Some(ASK_LIMIT)), Ok(ran) if ran.code == Some(0) && ran.out.trim() == "true")
}

/// Brings an app that runs in front, through System Events: no new window.
fn bring_to_front(app_name: &str, logs: &Logs) {
    let script = format!(
        "\n        tell application \"System Events\"\n            set frontmost of process \"{}\" to true\n        end tell\n    ",
        applescript_text(app_name)
    );
    match run_program("osascript", &["-e", &script], Some(ASK_LIMIT)) {
        Ok(ran) if ran.timed_out => logs.add("warning", format!("Could not bring {app_name} to front: timed out after 5 seconds")),
        Ok(_) => logs.add("info", format!("Brought {app_name} to front via System Events")),
        Err(e) => logs.add("warning", format!("Could not bring {app_name} to front: {e}")),
    }
}

/// Starts an app on the person's own screen, or brings it in front when it
/// runs, for the AppleScript tool. The window is left as the app shows it.
/// False when no such app is installed or it did not start.
fn open_app(app_name: &str, logs: &Logs) -> bool {
    // Finder always runs and is in no app folder.
    if normalize(app_name) == "finder" {
        let script = "\n                tell application \"Finder\"\n                    activate\n                    if (count of Finder windows) = 0 then\n                        make new Finder window\n                    end if\n                end tell\n            ";
        return match run_program("osascript", &["-e", script], Some(ASK_LIMIT)) {
            Ok(ran) if ran.timed_out => {
                logs.add("error", "Failed to open Finder: timed out after 5 seconds".to_string());
                false
            }
            Ok(_) => {
                logs.add("info", "Opened Finder via AppleScript".to_string());
                thread::sleep(Duration::from_secs(1));
                true
            }
            Err(e) => {
                logs.add("error", format!("Failed to open Finder: {e}"));
                false
            }
        };
    }
    // The app folders first: read here, at once. Launch Services only for an
    // app they do not hold (Safari, under /System/Volumes).
    let Some((display, path)) = app_named(app_name).or_else(|| launch_services_app(app_name)) else {
        logs.add("error", format!("App not installed: {app_name}"));
        return false;
    };
    match run_program("open", &["-a", &path], None) {
        Ok(ran) if ran.code == Some(0) => logs.add("info", format!("Opened app: {display} ({path})")),
        Ok(ran) => {
            let status = ran.code.map_or("a signal".to_string(), |code| format!("status {code}"));
            logs.add("error", format!("Failed to open {display}: open ended with {status}: {}", ran.err.trim()));
            return false;
        }
        Err(e) => {
            logs.add("error", format!("Failed to open {display}: {e}"));
            return false;
        }
    }
    thread::sleep(Duration::from_secs(1)); // it starts and comes in front
    true
}

/// The script without its own `activate` and `launch` lines: the app runs
/// and is in front already, and such a line would make a new window.
fn without_activate(script: &str) -> String {
    script.split('\n').filter(|line| !matches!(line.trim().to_lowercase().as_str(), "activate" | "launch")).collect::<Vec<_>>().join("\n")
}

/// The model's script through osascript: Ok(what it printed) or Err(why not).
fn run_script(script: &str, logs: &Logs) -> Result<String, String> {
    match run_program("osascript", &["-e", script], Some(SCRIPT_LIMIT)) {
        Ok(ran) if ran.timed_out => {
            logs.add("error", "AppleScript timed out (30s)".to_string());
            Err("Script timed out (30s)".to_string())
        }
        Ok(ran) if ran.code != Some(0) => {
            let said = ran.err.trim();
            let first_line: String = script.trim_start().split('\n').next().unwrap_or("").chars().take(120).collect();
            logs.add("error", format!("AppleScript error: {said} | script[1]: {first_line}"));
            Err(format!("{said} (script started with: {first_line})"))
        }
        Ok(ran) => {
            let output = ran.out.trim().to_string();
            logs.add("info", format!("AppleScript success: {}", output.chars().take(200).collect::<String>()));
            Ok(output)
        }
        Err(e) => {
            logs.add("error", format!("AppleScript execution failed: {e}"));
            Err(e.to_string())
        }
    }
}

/// The `applescript` tool, for any app of macOS.
///
/// The model gives a whole AppleScript (as a rule inside `tell application
/// "X" ... end tell`). Starting the app and bringing it in front is done
/// here, so the script should hold no `activate` or `launch` line; one that
/// does loses it when the app runs already.
#[pyclass(frozen, module = "AutoCua.agent_native.mac.controller.tool.shell")]
pub struct AppleScriptService;

#[pymethods]
impl AppleScriptService {
    #[new]
    fn new() -> Self {
        AppleScriptService
    }

    /// Run a whole AppleScript for the agent.
    ///
    /// app_name: the app, for starting it and bringing it in front only: it
    ///     is never put into the script.
    /// action: the whole AppleScript, run as it is.
    ///
    /// Gives {status, action, app, command} and `output` (what the script
    /// returned) or `message` (why it did not run).
    fn execute<'py>(slf: &Bound<'py, Self>, app_name: &str, action: &str) -> PyResult<Bound<'py, PyDict>> {
        let py = slf.py();
        let result = PyDict::new(py);
        let (app, script) = (app_name.trim().to_string(), action.trim().to_string());
        if app.is_empty() || script.is_empty() {
            result.set_item("status", "error")?;
            result.set_item("action", "applescript")?;
            result.set_item("message", "Both app name and script are required")?;
            return Ok(result);
        }
        let logs = Logs::default();
        let ran = {
            let (app, logs) = (app.clone(), logs.clone());
            py.detach(move || {
                let script = if is_app_running(&app) {
                    // It runs: the copy that runs comes in front.
                    bring_to_front(&app, &logs);
                    thread::sleep(Duration::from_millis(300));
                    without_activate(&script)
                } else {
                    // It does not run: started here (about a second for it to come up).
                    open_app(&app, &logs);
                    script
                };
                with_permission_watcher(&logs, || run_script(&script, &logs))
            })
        };
        logs.write(py)?;
        match ran {
            Ok(output) => {
                result.set_item("status", "success")?;
                result.set_item("action", "applescript")?;
                result.set_item("output", output)?;
            }
            Err(message) => {
                result.set_item("status", "error")?;
                result.set_item("action", "applescript")?;
                result.set_item("message", message)?;
            }
        }
        result.set_item("app", app)?;
        result.set_item("command", action)?;
        Ok(result)
    }
}

// ------------------------------------------- the shell on the Agent screen

/// Why a command was not run on the Agent screen, as the model reads it.
const OPEN_ALONE: &str = "Not run: on the Agent screen `open` has to be the whole command, so that the app opens there and not on the person's own screen. Run it alone: open -a \"<App>\"";
const OPEN_APP_ONLY: &str = "Not run: on the Agent screen `open` starts an app and nothing else: open -a \"<App>\". A file, a folder or a link would open on the person's own screen: open it from inside the app.";
const OPEN_AS_WRITTEN: &str = "Not run: on the Agent screen `open` takes the app's name as it is written, with no variable or pattern in it: open -a \"<App>\"";
const NO_OSASCRIPT: &str = "Not run: osascript does not work on the Agent screen yet. It would act on the person's own screen and apps.";

/// The shell's own words that stand before a command (if open ...; then).
const KEYWORDS: [&str; 8] = ["if", "then", "else", "elif", "do", "while", "until", "!"];
/// Commands that run the command given to them: `open` after one of them is
/// still `open`. (find runs the one after its -exec.)
const RUNNERS: [&str; 13] = [
    "sudo", "env", "command", "exec", "nohup", "time", "nice", "xargs", "noglob", "nocorrect", "caffeinate", "arch", "timeout",
];
/// Commands that take a whole command line as one word (sh -c "open -a X").
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "ksh", "eval"];

/// One word of a command line, its quotes taken off.
struct Word {
    text: String,
    /// False when the shell would still change it: a variable, a command or
    /// a pattern in it.
    fixed: bool,
    /// True when no part of it was quoted: only then can it be one of the
    /// shell's own words (if, then, {).
    bare: bool,
}

/// What the reading of a command line is inside of.
#[derive(PartialEq)]
enum Inside {
    /// "..."
    Quotes,
    /// ( ... ) and $( ... )
    Brackets,
    /// ` ... `
    Backquotes,
}

/// A command line as far as it is read: the commands whose end was reached,
/// and the command and the word the reading is in.
#[derive(Default)]
struct Reading {
    commands: Vec<Vec<Word>>,
    words: Vec<Word>,
    word: Option<Word>,
}

impl Reading {
    fn grow(&mut self) -> &mut Word {
        self.word.get_or_insert_with(|| Word { text: String::new(), fixed: true, bare: true })
    }

    fn end_word(&mut self) {
        match self.word.take() {
            // { and } by themselves are the shell's own: a command can begin after one
            Some(word) if word.bare && matches!(word.text.as_str(), "{" | "}") => self.end_command(),
            Some(word) => self.words.push(word),
            None => {}
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        if !self.words.is_empty() {
            self.commands.push(std::mem::take(&mut self.words));
        }
    }
}

/// The commands of a command line, each as its words, read the way zsh reads
/// one, far enough to tell them and their words apart. A command ends at
/// ; & | { } and a new line. A command inside ( ), $( ) or backquotes is one
/// of its own, and the command around it goes on after it. Left out: where
/// a command's output or input goes (> file, 2>&1), which changes nothing
/// about what the command is; a text handed to a command (<<END and the
/// lines up to END); a comment.
fn commands(line: &str) -> Vec<Vec<Word>> {
    let chars: Vec<char> = line.chars().collect();
    let mut reading = Reading::default();
    let mut inside: Vec<Inside> = Vec::new();
    // The command and the word around each ( ), $( ) and ` ` the reading is inside of.
    let mut around: Vec<(Vec<Word>, Option<Word>)> = Vec::new();
    // The texts that begin on the next line (<<END): the line each ends at,
    // and whether tabs before that line are let through (<<-END).
    let mut texts: Vec<(String, bool)> = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let (c, next) = (chars[at], chars.get(at + 1).copied());
        // The end of a command inside: the one around it, and its word, go on.
        if c == ')' && inside.last() == Some(&Inside::Brackets) || c == '`' && inside.last() == Some(&Inside::Backquotes) {
            reading.end_command();
            inside.pop();
            if let Some((words, word)) = around.pop() {
                (reading.words, reading.word) = (words, word);
            }
            at += 1;
            continue;
        }
        // A command inside a word, in quotes or not: the word is no longer as it is written.
        if c == '$' && next == Some('(') || c == '`' {
            reading.grow().fixed = false;
            around.push((std::mem::take(&mut reading.words), reading.word.take()));
            inside.push(if c == '$' { Inside::Brackets } else { Inside::Backquotes });
            at += if c == '$' { 2 } else { 1 };
            continue;
        }
        if inside.last() == Some(&Inside::Quotes) {
            let quoted = reading.grow();
            quoted.bare = false;
            match c {
                '"' => {
                    inside.pop();
                }
                '\\' if matches!(next, Some('"' | '\\' | '$' | '`')) => {
                    at += 1;
                    quoted.text.push(chars[at]);
                }
                '\\' if next == Some('\n') => at += 1, // the line goes on
                '$' => {
                    quoted.fixed = false;
                    quoted.text.push(c);
                }
                _ => quoted.text.push(c),
            }
            at += 1;
            continue;
        }
        match c {
            ' ' | '\t' => reading.end_word(),
            '\n' => {
                reading.end_command();
                // The texts this line announced begin here: text, no commands.
                for (last, tabs) in texts.drain(..) {
                    while at < chars.len() {
                        let from = (at + 1).min(chars.len());
                        at = chars[from..].iter().position(|&c| c == '\n').map_or(chars.len(), |length| from + length);
                        let text_line: String = chars[from..at].iter().collect();
                        if (if tabs { text_line.trim_start_matches('\t') } else { text_line.as_str() }) == last {
                            break;
                        }
                    }
                }
            }
            '&' if next == Some('>') => {} // &> : the redirection after it takes it
            ';' | '&' | '|' => reading.end_command(),
            '(' => {
                reading.end_word();
                around.push((std::mem::take(&mut reading.words), None));
                inside.push(Inside::Brackets);
            }
            ')' => reading.end_command(), // one with no ( before it, as in a case
            '<' | '>' => {
                // 2> : the number before it is the redirection's
                if reading.word.as_ref().is_some_and(|word| {
                    word.bare && !word.text.is_empty() && word.text.chars().all(|c| c.is_ascii_digit())
                }) {
                    reading.word = None;
                }
                reading.end_word();
                let from = at;
                while at < chars.len() && matches!(chars[at], '<' | '>') {
                    at += 1;
                }
                let announces_text = chars[from..at] == ['<', '<'];
                while at < chars.len() && matches!(chars[at], '&' | '|' | '!') {
                    at += 1;
                }
                let tabs = announces_text && chars.get(at) == Some(&'-');
                if tabs {
                    at += 1;
                }
                while at < chars.len() && matches!(chars[at], ' ' | '\t') {
                    at += 1;
                }
                // Where it goes, or the line a text ends at: one word, left out.
                let (mut target, mut quote) = (String::new(), None::<char>);
                while at < chars.len() {
                    let c = chars[at];
                    match quote {
                        Some(closing) if c == closing => quote = None,
                        Some(_) => target.push(c),
                        None if matches!(c, '\'' | '"') => quote = Some(c),
                        None if c == '\\' && at + 1 < chars.len() => {
                            at += 1;
                            target.push(chars[at]);
                        }
                        None if matches!(c, ' ' | '\t' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>' | '`') => break,
                        None => target.push(c),
                    }
                    at += 1;
                }
                if announces_text && !target.is_empty() {
                    texts.push((target, tabs));
                }
                continue;
            }
            '\\' => {
                at += 1;
                match chars.get(at) {
                    Some('\n') | None => {} // the line goes on
                    Some(&escaped) => {
                        let grown = reading.grow();
                        grown.bare = false;
                        grown.text.push(escaped);
                    }
                }
            }
            '\'' => {
                let grown = reading.grow();
                grown.bare = false;
                at += 1;
                while at < chars.len() && chars[at] != '\'' {
                    grown.text.push(chars[at]);
                    at += 1;
                }
            }
            '"' => {
                reading.grow().bare = false;
                inside.push(Inside::Quotes);
            }
            '#' if reading.word.is_none() => {
                // a comment, to the end of its line
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
                continue;
            }
            '$' | '*' | '?' | '[' => {
                let grown = reading.grow();
                grown.fixed = false;
                grown.text.push(c);
            }
            _ => reading.grow().text.push(c),
        }
        at += 1;
    }
    reading.end_command();
    // One that was never closed: what was around it is still a command.
    while let Some((words, word)) = around.pop() {
        (reading.words, reading.word) = (words, word);
        reading.end_command();
    }
    reading.commands
}

/// A command's name without its folder: /usr/bin/open is open.
fn program(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// NAME=value in front of a command.
fn is_setting(word: &str) -> bool {
    match word.split_once('=') {
        Some((name, _)) => {
            !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !name.starts_with(|c: char| c.is_ascii_digit())
        }
        None => false,
    }
}

/// Whether one command, given as its words, is `open` or runs it, and the
/// same for osascript.
fn runs(words: &[Word], depth: usize) -> (bool, bool) {
    fn note(found: &mut (bool, bool), word: &Word) {
        found.0 |= program(&word.text) == "open";
        found.1 |= program(&word.text) == "osascript";
    }
    // Its own name comes after the shell's own words and after NAME=value.
    let own = |word: &Word| !(word.bare && KEYWORDS.contains(&word.text.as_str())) && !is_setting(&word.text);
    let Some(first) = words.iter().position(own) else { return (false, false) };
    let (name, rest) = (program(&words[first].text), &words[first + 1..]);
    let mut found = (name == "open", name == "osascript");
    if name == "find" {
        for pair in rest.windows(2) {
            if matches!(pair[0].text.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
                note(&mut found, &pair[1]);
            }
        }
    } else if RUNNERS.contains(&name) {
        // `command -v open` only asks where open is
        let asks = name == "command" && rest.first().is_some_and(|word| matches!(word.text.as_str(), "-v" | "-V"));
        if !asks {
            rest.iter().for_each(|word| note(&mut found, word));
        }
    } else if SHELLS.contains(&name) && depth < 3 {
        for word in rest {
            let inner = uses(&word.text, depth + 1);
            found = (found.0 | inner.0, found.1 | inner.1);
        }
    }
    found
}

/// Whether a command line uses `open`, and whether it uses osascript, as a
/// command: at the start of one of its commands, after a command that runs
/// another, or inside a command line handed to a shell. A word that only
/// reads "open" (grep open, a file's name) is neither.
fn uses(line: &str, depth: usize) -> (bool, bool) {
    commands(line).iter().map(|words| runs(words, depth)).fold((false, false), |all, one| (all.0 | one.0, all.1 | one.1))
}

/// What a shell command is on the Agent screen.
#[derive(Debug, PartialEq)]
enum OnAgentScreen {
    /// It opens nothing on a screen, as far as its words tell: it runs as it is.
    Plain,
    /// `open` of one app and nothing else: the Agent screen starts the app,
    /// named as the model wrote it (a name or the path of a .app).
    App(String),
    /// It would act on the person's own screen: not run, for this reason.
    NotRun(&'static str),
}

fn on_agent_screen(command: &str) -> OnAgentScreen {
    let (open, osascript) = uses(command, 0);
    if osascript {
        return OnAgentScreen::NotRun(NO_OSASCRIPT);
    }
    if !open {
        return OnAgentScreen::Plain;
    }
    // `open` alone: one command, `open` its first word.
    let all = commands(command);
    let [words] = all.as_slice() else { return OnAgentScreen::NotRun(OPEN_ALONE) };
    if words.first().map(|word| program(&word.text)) != Some("open") {
        return OnAgentScreen::NotRun(OPEN_ALONE);
    }
    if words.iter().any(|word| !word.fixed) {
        return OnAgentScreen::NotRun(OPEN_AS_WRITTEN);
    }
    // Its own options (`open` with no words prints them): -a names the app;
    // -n -g -j -F change nothing here, the Agent screen starts a copy of its
    // own behind the person's apps. Anything else is more than an app.
    let mut app: Option<String> = None;
    let mut at = 1;
    while at < words.len() {
        let word = words[at].text.as_str();
        at += 1;
        if let Some(long) = word.strip_prefix("--") {
            if !matches!(long, "new" | "background" | "hide" | "fresh") {
                return OnAgentScreen::NotRun(OPEN_APP_ONLY);
            }
        } else if word.len() > 1 && word.starts_with('-') {
            let flags: Vec<char> = word[1..].chars().collect();
            for (place, flag) in flags.iter().enumerate() {
                match flag {
                    'n' | 'g' | 'j' | 'F' => {}
                    'a' if app.is_none() => {
                        // the app: the rest of this word, else the next word
                        if place + 1 < flags.len() {
                            app = Some(flags[place + 1..].iter().collect());
                        } else if at < words.len() {
                            app = Some(words[at].text.clone());
                            at += 1;
                        } else {
                            return OnAgentScreen::NotRun(OPEN_APP_ONLY);
                        }
                        break;
                    }
                    _ => return OnAgentScreen::NotRun(OPEN_APP_ONLY),
                }
            }
        } else if app.is_none() && word.trim_end_matches('/').ends_with(".app") {
            app = Some(word.to_string()); // open /Applications/Notes.app
        } else {
            return OnAgentScreen::NotRun(OPEN_APP_ONLY);
        }
    }
    match app {
        // The Agent screen is told the app on one line.
        Some(app) if app.chars().any(char::is_control) => OnAgentScreen::NotRun(OPEN_AS_WRITTEN),
        Some(app) if !app.trim().is_empty() => OnAgentScreen::App(app.trim().to_string()),
        _ => OnAgentScreen::NotRun(OPEN_APP_ONLY),
    }
}

/// A command's result as the shell tool reads one from its sandbox.
fn result<'py>(py: Python<'py>, success: bool, stdout: &str, stderr: &str) -> PyResult<Bound<'py, PyAny>> {
    let result = PyDict::new(py);
    result.set_item("success", success)?;
    result.set_item("returncode", if success { 0 } else { 1 })?;
    result.set_item("stdout", stdout)?;
    result.set_item("stderr", stderr)?;
    Ok(result.into_any())
}

/// What the shell tool (ShellService) runs its commands through in an Agent
/// screen run, in place of its own sandbox, which it is made with: `run` and
/// `get_cwd` are all the tool asks of a sandbox. The tool's reply reads as it
/// does on the person's screen.
///
/// `open -a "<App>"` starts a new copy of the app on the Agent screen, by
/// its name or the path of its .app. A name is matched to an installed app
/// (app_named: "brave" is Brave Browser), since the Agent screen itself only
/// knows an app by its exact name; a name that matches none goes to it as it
/// is, and it says the app is not there. A browser built on Chromium (Brave,
/// Chrome, Edge) runs there on a profile folder of its own, and a second
/// `open -a` of it gives the copy that runs there. The Agent screen says in
/// words why an app cannot run there (an Electron app, one that keeps to a
/// single copy and runs already, a name it does not know).
#[pyclass(frozen, module = "AutoCua.agent_native.mac.controller.tool.shell")]
pub struct AgentScreenShell {
    /// The shell tool's own sandbox: every command that opens nothing runs there.
    #[pyo3(get)]
    sandbox: Py<PyAny>,
}

#[pymethods]
impl AgentScreenShell {
    #[new]
    fn new(sandbox: Py<PyAny>) -> Self {
        AgentScreenShell { sandbox }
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
        let asked = command.extract::<String>().map_or(OnAgentScreen::Plain, |text| on_agent_screen(&text));
        let named = match asked {
            OnAgentScreen::Plain => return self.sandbox.bind(py).call_method1("run", (command, input_text)),
            OnAgentScreen::NotRun(why) => {
                let refused = PyDict::new(py);
                refused.set_item("success", false)?;
                refused.set_item("error", why)?;
                return Ok(refused.into_any());
            }
            OnAgentScreen::App(named) => named,
        };
        let target = match named.strip_prefix("~/") {
            Some(below_home) => format!("{}/{below_home}", std::env::var("HOME").unwrap_or_default()),
            // a name: the path of the app it stands for, when there is one
            None if !named.contains('/') => {
                app_named(named.strip_suffix(".app").unwrap_or(&named)).map_or(named.clone(), |(_, path)| path)
            }
            None => named.clone(),
        };
        let service = py.import("AutoCua.agent_screen.mac.service")?;
        let started = service.getattr("agent_screen")?.call0().and_then(|screen| screen.call_method1("launch", (&target,)));
        match started {
            Ok(_) => {
                let logger = py.import("logging")?.call_method1("getLogger", (LOGGER,))?;
                logger.call_method1("info", (format!("Opened on the Agent screen: {target}"),))?;
                result(py, true, &format!("Opened {named} on the Agent screen."), "")
            }
            // Its own words say what could not start there and why.
            Err(e) if e.is_instance(py, &service.getattr("AgentScreenError")?) => result(py, false, "", &e.value(py).to_string()),
            Err(e) => Err(e),
        }
    }

    /// The folder the commands run in: the sandbox's.
    fn get_cwd<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.sandbox.bind(py).call_method0("get_cwd")
    }
}

// ---------------------------------------------------------------- its part

/// Fills AutoCua.agent_native.mac.controller.tool.shell.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<AppleScriptService>()?;
    m.add_class::<AgentScreenShell>()
}
