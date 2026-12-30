//! shell: Linux's own side of the `shell` tool of computer use
//! (linux/controller/view.py uses it from here).
//!
//! The shell tool itself is the one every system shares
//! (universal_tool/shell/service.rs): it runs a command in bash and shapes the
//! reply the model reads. Linux has no open_app tool and no app_script tool:
//! the model opens an app with the shell (`gtk-launch <id>`) and drives it
//! with the shell (its command line, D-Bus), as the shell tool's text says
//! (linux/tool_registry/service.rs). On the person's own screen that is all.
//!
//! In an Agent screen run (agent_screen/linux/service.py) the shell tool runs
//! its commands through AgentScreenShell, in place of its own sandbox
//! (view.py's `control` puts it there, as the Mac and Windows put theirs). A
//! command gets the Agent screen's environment (AgentScreen.environment), so
//! a program it starts opens there. Two ways of starting an app would still
//! open it on the person's screen:
//!
//!   - an app started through D-Bus (DBusActivatable in its desktop entry) is
//!     started by the person's session, with that session's environment:
//!     gtk-launch, gtk4-launch, gio launch, xdg-open and gio open start such
//!     an app that way;
//!   - an app that keeps one copy, and is open on the person's screen, takes
//!     a new start itself and opens its window there.
//!
//! So the commands get a gtk-launch, gtk4-launch, gio and xdg-open of their
//! own, first in their PATH, in the Agent screen's folder (they go with it).
//! Each is two lines of sh that run `launch` below in a Python of its own.
//! `launch` starts the app by its own command (the Exec line of its desktop
//! entry), on the Agent screen. An app that is open on the person's screen is
//! not started: the reply says so (`open_there`), and nothing opens there.
//! What else the real programs do (gio's other commands, --help) they still
//! do. A command that names a program by its whole path (/usr/bin/gtk-launch)
//! gets the real one.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use pyo3::prelude::*;
use pyo3::types::PyDict;

/// The programs the Agent screen's commands get of their own (they run `launch`).
const LAUNCHERS: [&str; 4] = ["gtk-launch", "gtk4-launch", "gio", "xdg-open"];
/// A line each of them holds, by which the real program on PATH is told from it.
const MARK: &str = "AutoCua: the Agent screen's own";
/// What each of them runs in its Python: the folder that holds the AutoCua
/// package comes first, then the name it was called by and its words.
const PROGRAM: &str = "import sys; sys.path.insert(0, sys.argv.pop(1)); \
                       from AutoCua.agent_native.linux.controller.tool import shell; sys.exit(shell.launch(sys.argv[1:]))";
/// How long a started app is watched: one that ends at once with an error did not start.
const SETTLE: Duration = Duration::from_secs(1);
/// Programs that run the program named after them: their own name says nothing of the app.
const RUNNERS: &[&str] = &[
    "env", "sh", "bash", "dash", "zsh", "exec", "nice", "ionice", "setsid", "taskset", "python", "python3", "perl",
    "ruby", "node", "gjs", "java", "mono", "wine", "flatpak", "snap",
];
/// Folders that hold the programs of many apps: a program's folder there says nothing of the app.
const SHARED: &[&str] = &["/bin", "/sbin", "/usr/bin", "/usr/sbin", "/usr/local/bin", "/usr/games", "/usr/libexec", "/snap/bin"];

/// `text` in single quotes, for sh.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The last part of a path.
fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

// ------------------------------------------------------------ desktop entries

/// The folders that hold the desktop entries (in their `applications`), the
/// person's own first, as XDG orders them.
fn data_folders() -> Vec<PathBuf> {
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let home = set("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(set("HOME").unwrap_or_else(|| "/".to_string())).join(".local").join("share")
    });
    let shared = set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    std::iter::once(home).chain(shared.split(':').filter(|folder| !folder.is_empty()).map(PathBuf::from)).collect()
}

/// The desktop entry of an app id (org.gnome.TextEditor, with or without
/// .desktop), or of a path to one.
fn entry_file(app: &str) -> Option<PathBuf> {
    if app.contains('/') {
        let path = PathBuf::from(app);
        return path.is_file().then_some(path);
    }
    let name = if app.ends_with(".desktop") { app.to_string() } else { format!("{app}.desktop") };
    data_folders().into_iter().map(|folder| folder.join("applications").join(&name)).find(|path| path.is_file())
}

/// A desktop entry: where it is, and the keys of its [Desktop Entry] group
/// (a translation, Name[de], is a key of its own).
struct Entry {
    path: PathBuf,
    keys: BTreeMap<String, String>,
}

impl Entry {
    fn read(path: &Path) -> Entry {
        let text = fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        let (mut keys, mut group) = (BTreeMap::new(), "");
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                group = line;
            } else if group == "[Desktop Entry]" {
                if let Some((key, value)) = line.split_once('=') {
                    keys.entry(key.trim().to_string()).or_insert_with(|| value.trim().to_string());
                }
            }
        }
        Entry { path: path.to_path_buf(), keys }
    }

    fn get(&self, key: &str) -> &str {
        self.keys.get(key).map(String::as_str).unwrap_or("")
    }

    fn yes(&self, key: &str) -> bool {
        self.get(key).eq_ignore_ascii_case("true")
    }

    /// Its id: the name of its file without .desktop.
    fn id(&self) -> String {
        let file = self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        file.strip_suffix(".desktop").map(str::to_string).unwrap_or(file)
    }

    /// The name people know it by.
    fn name(&self) -> String {
        Some(self.get("Name")).filter(|name| !name.is_empty()).map(str::to_string).unwrap_or_else(|| self.id())
    }

    /// The words of its Exec line, before its field codes are filled in: its
    /// escapes read first (\s \n \t \r \\), then split as sh splits words.
    fn exec_words(&self) -> Vec<String> {
        words_of(&unescaped(self.get("Exec"))).unwrap_or_default()
    }
}

/// A desktop entry's text with its escapes read: \s \n \t \r \\.
fn unescaped(value: &str) -> String {
    let (mut out, mut chars) = (String::new(), value.chars());
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The words of a line, split as sh splits them (quotes and backslashes, no
/// expansions); None when a quote is not closed.
fn words_of(line: &str) -> Option<Vec<String>> {
    let (mut words, mut word, mut in_word) = (Vec::new(), String::new(), false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' | '\r' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            c @ ('"' | '\\' | '$' | '`') => word.push(c),
                            '\n' => {}
                            c => {
                                word.push('\\');
                                word.push(c);
                            }
                        },
                        c => word.push(c),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some('\n') | None => {}
                    Some(c) => word.push(c),
                }
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Some(words)
}

/// The commands that start the app with `files` (files, folders or links), as
/// gio makes them: one, or one for each file when the Exec line takes a
/// single one (%f, %u).
fn commands(entry: &Entry, files: &[String]) -> Vec<Vec<String>> {
    let words = entry.exec_words();
    let single = words.iter().any(|word| word.contains("%f") || word.contains("%u"));
    let runs: Vec<Vec<String>> =
        if single && files.len() > 1 { files.iter().map(|file| vec![file.clone()]).collect() } else { vec![files.to_vec()] };
    let mut commands = Vec::new();
    for given in runs {
        let mut argv = Vec::new();
        for word in &words {
            match word.as_str() {
                "%F" | "%U" => {
                    argv.extend(given.iter().cloned());
                    continue;
                }
                "%i" => {
                    if !entry.get("Icon").is_empty() {
                        argv.extend(["--icon".to_string(), entry.get("Icon").to_string()]);
                    }
                    continue;
                }
                _ => {}
            }
            let (mut out, mut coded, mut chars) = (String::new(), false, word.chars());
            while let Some(c) = chars.next() {
                if c != '%' {
                    out.push(c);
                    continue;
                }
                let Some(code) = chars.next() else {
                    out.push('%');
                    break;
                };
                coded = true;
                match code {
                    '%' => out.push('%'),
                    'f' | 'u' => out.push_str(given.first().map(String::as_str).unwrap_or("")),
                    'c' => out.push_str(entry.get("Name")),
                    'k' => out.push_str(&entry.path.to_string_lossy()),
                    _ => {} // %d %D %n %N %v %m are no longer in use: left out
                }
            }
            if !out.is_empty() || !coded {
                argv.push(out);
            }
        }
        commands.push(argv);
    }
    commands
}

// -------------------------------------------- an app open on the person's screen

/// The process a process was started from.
fn parent_of(pid: u32) -> Option<u32> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// Whether a process is of the Agent screen: it, or a process it was started
/// from, has the Agent screen's display. A Flatpak app has a display name of
/// its own inside its sandbox; the program that started it has the real one.
fn on_agent_screen(mut pid: u32, display: &str) -> bool {
    let wanted = format!("DISPLAY={display}");
    for _ in 0..6 {
        if let Ok(environment) = fs::read(format!("/proc/{pid}/environ")) {
            if environment.split(|&byte| byte == 0).any(|pair| pair == wanted.as_bytes()) {
                return true;
            }
        }
        match parent_of(pid) {
            Some(parent) if parent > 1 => pid = parent,
            _ => return false,
        }
    }
    false
}

/// What a program prints, when it ends well within `limit`.
fn output_of(command: &mut Command, limit: Duration) -> Option<String> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return reader.join().ok(),
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// The process that has a name on the session bus (an app that keeps one
/// copy is there by its id: org.gnome.TextEditor).
fn bus_owner(name: &str) -> Option<u32> {
    let mut gdbus = Command::new("gdbus");
    gdbus.args(["call", "--session", "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus"]);
    gdbus.args(["--method", "org.freedesktop.DBus.GetConnectionUnixProcessID", name]);
    let answer = output_of(&mut gdbus, Duration::from_secs(5))?; // (uint32 4321,)
    answer.split(|c: char| c == '(' || c == ')' || c == ',' || c.is_whitespace()).filter(|word| !word.is_empty()).last()?.parse().ok()
}

/// What tells a running copy of an app by its process.
#[derive(Default)]
struct Signs {
    /// The names of its program: as the Exec line has it, and of the file it is.
    names: Vec<String>,
    /// The whole path of its program.
    paths: Vec<String>,
    /// The folder of the program a script of its own starts (Chrome's).
    folder: Option<String>,
    /// Its snap (/snap/bin/<snap>).
    snap: Option<String>,
    /// Its Flatpak id (flatpak run ... <id>).
    flatpak: Option<String>,
    /// Its script, for an app that an interpreter runs.
    script: Option<String>,
    /// Its id as systemd writes it in the name of the unit an app runs in.
    unit: String,
}

fn signs_of(entry: &Entry) -> Signs {
    let mut signs = Signs { unit: entry.id().replace('-', "\\x2d"), ..Signs::default() };
    let mut words = entry.exec_words();
    while words.first().is_some_and(|word| base(word) == "env" || (word.contains('=') && !word.starts_with('/'))) {
        words.remove(0);
    }
    let Some(program) = words.first().cloned() else { return signs };
    let name = base(&program).to_string();
    if program.starts_with("/snap/bin/") {
        signs.snap = name.split('.').next().map(str::to_string);
        return signs;
    }
    if name == "flatpak" && words.iter().any(|word| word == "run") {
        let after = words.iter().skip_while(|word| *word != "run").skip(1);
        signs.flatpak = after.filter(|word| !word.starts_with('-')).next().cloned();
        return signs;
    }
    if RUNNERS.contains(&name.as_str()) || name.starts_with("python") {
        signs.script = words[1..].iter().find(|word| word.starts_with('/') && Path::new(word).is_file()).cloned();
        return signs;
    }
    let found = program_in(&program, &std::env::var("PATH").unwrap_or_default());
    let real = found.and_then(|path| fs::canonicalize(path).ok()).unwrap_or_else(|| PathBuf::from(&program));
    let real_text = real.to_string_lossy().into_owned();
    signs.names = vec![name, base(&real_text).to_string()];
    let mut head = [0u8; 2];
    let script = fs::File::open(&real).and_then(|mut file| file.read_exact(&mut head)).is_ok() && head == *b"#!";
    let folder = real.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
    if script && !SHARED.contains(&folder.as_str()) {
        signs.folder = Some(folder);
    }
    signs.paths = vec![real_text];
    signs
}

/// Whether a process is a copy of the app the signs are of.
fn is_copy(pid: u32, signs: &Signs) -> bool {
    let read = |name: &str| fs::read(format!("/proc/{pid}/{name}")).unwrap_or_default();
    let program = fs::read_link(format!("/proc/{pid}/exe")).map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let program = program.strip_suffix(" (deleted)").unwrap_or(&program).to_string();
    let group = String::from_utf8_lossy(&read("cgroup")).into_owned();
    if let Some(snap) = &signs.snap {
        // a snap's processes run in units of its own: snap.<snap>.<app>-<n>.scope
        return program.starts_with(&format!("/snap/{snap}/")) || group.contains(&format!("/snap.{snap}."));
    }
    if group.contains(&format!("-{}-", signs.unit)) || group.contains(&format!("-{}@", signs.unit)) {
        return true;
    }
    let arguments = read("cmdline");
    let mut words = arguments.split(|&byte| byte == 0);
    if let Some(flatpak) = &signs.flatpak {
        return words.any(|word| word == flatpak.as_bytes());
    }
    if let Some(script) = &signs.script {
        return words.skip(1).take(2).any(|word| word == script.as_bytes());
    }
    if !program.is_empty() && (signs.paths.contains(&program) || signs.names.iter().any(|name| name == base(&program))) {
        return true;
    }
    if signs.folder.as_deref().is_some_and(|folder| !program.is_empty() && Path::new(&program).parent() == Some(Path::new(folder))) {
        return true;
    }
    let comm = String::from_utf8_lossy(&read("comm")).trim().to_string();
    !comm.is_empty() && signs.names.iter().any(|name| name.chars().take(15).collect::<String>() == comm)
}

/// A copy of the app that runs on the person's screen (not on the Agent
/// screen), or None. An app that keeps one copy has its id on the session
/// bus, and the bus says it of every app started through D-Bus; the others
/// are found by their processes too.
fn open_there(entry: &Entry) -> Option<u32> {
    let display = std::env::var("DISPLAY").unwrap_or_default();
    let id = entry.id();
    if id.contains('.') {
        if let Some(owner) = bus_owner(&id) {
            if !on_agent_screen(owner, &display) {
                return Some(owner);
            }
        }
    }
    if entry.yes("DBusActivatable") {
        return None;
    }
    let signs = signs_of(entry);
    let (user, me) = (fs::metadata("/proc/self").ok()?.uid(), std::process::id());
    for item in fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = item.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        if pid == me || !item.metadata().is_ok_and(|about| about.uid() == user) {
            continue;
        }
        if is_copy(pid, &signs) && !on_agent_screen(pid, &display) {
            return Some(pid);
        }
    }
    None
}

// ------------------------------------------------------------ starting an app

/// Starts the app of a desktop entry on the Agent screen, with `files`: by
/// its own command, in a process group of its own. Gives the code to end
/// with; what went wrong is printed, as the real programs print it.
fn start(entry: &Entry, files: &[String], how: &str) -> i32 {
    let name = entry.name();
    if entry.yes("Terminal") {
        eprintln!("{how}: {name} runs in a terminal: on the Agent screen run its program in the shell itself.");
        return 1;
    }
    if open_there(entry).is_some() {
        eprintln!(
            "{how}: {name} is open on the person's own screen, so a start from here would open its window there: \
             it was not started, and nothing changed on their screen. Go on without {name} if you can (the shell, \
             or another app). If you need it, ask the user with ask_user: either they close {name} on their \
             screen, so that you can start it here, or they do this step in it themselves, on their own screen."
        );
        return 1;
    }
    let files: Vec<String> = files
        .iter()
        .map(|file| match Path::new(file).exists().then(|| std::path::absolute(file)) {
            Some(Ok(path)) => path.to_string_lossy().into_owned(),
            _ => file.clone(),
        })
        .collect();
    let folder = Some(entry.get("Path")).filter(|folder| !folder.is_empty() && Path::new(folder).is_dir());
    let mut started = Vec::new();
    for argv in commands(entry, &files) {
        let Some((program, words)) = argv.split_first() else { continue };
        let mut command = Command::new(program);
        // Nothing of what the app prints reaches the shell tool's reply: on the Agent screen
        // apps warn of what it lacks (GTK 4: "libEGL warning: DRI3 error"), and the reply
        // is empty when the app starts, as with the real programs.
        command.args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
        if let Some(folder) = folder {
            command.current_dir(folder);
        }
        match command.spawn() {
            Ok(child) => started.push((child, None::<ExitStatus>, argv.clone())),
            Err(error) => {
                eprintln!("{how}: {name} did not start: {error}");
                return 1;
            }
        }
    }
    if started.is_empty() {
        eprintln!("{how}: {name} has no command to start it with");
        return 1;
    }
    let end = Instant::now() + SETTLE;
    loop {
        for (child, ended, _) in started.iter_mut().filter(|(_, ended, _)| ended.is_none()) {
            *ended = child.try_wait().ok().flatten();
        }
        if started.iter().all(|(_, ended, _)| ended.is_some()) || Instant::now() >= end {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    for (_, ended, argv) in &started {
        let Some(status) = ended.filter(|status| !status.success()) else { continue };
        let how_it_ended = match status.code() {
            Some(code) => format!("it ended at once, with code {code}"),
            None => "it was stopped at once".to_string(),
        };
        let command: Vec<String> = argv.iter().map(|word| shown(word)).collect();
        eprintln!("{how}: {name} did not start: {how_it_ended}. Run its command in the shell to see why: {}", command.join(" "));
        return 1;
    }
    0
}

/// A word as sh reads it back: as it is when it needs no quotes.
fn shown(word: &str) -> String {
    let plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "_./:=@%+,-".contains(c));
    if plain { word.to_string() } else { quoted(word) }
}

/// Whether a file is a program one may run.
fn is_program(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}

/// The program of a name, found in the folders of `path` as sh finds it.
fn program_in(name: &str, path: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let path = PathBuf::from(name);
        return is_program(&path).then_some(path);
    }
    path.split(':').map(|folder| Path::new(if folder.is_empty() { "." } else { folder }).join(name)).find(|path| is_program(path))
}

/// Whether a program file is one of the Agent screen's launchers.
fn ours(path: &Path) -> bool {
    let mut head = [0u8; 512];
    let Ok(mut file) = fs::File::open(path) else { return false };
    let read = file.read(&mut head).unwrap_or(0);
    String::from_utf8_lossy(&head[..read]).contains(MARK)
}

/// PATH without the folder of the launchers.
fn plain_path() -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    let kept = path.split(':').filter(|folder| !ours(&Path::new(if folder.is_empty() { "." } else { folder }).join(LAUNCHERS[0])));
    kept.collect::<Vec<_>>().join(":")
}

/// Runs the real program of a name in this process's place.
fn real(name: &str, words: &[String]) -> i32 {
    let Some(found) = program_in(name, &plain_path()) else {
        eprintln!("{name}: command not found");
        return 127;
    };
    let error = Command::new(&found).arg0(name).args(words).exec();
    eprintln!("{name}: {error}");
    126
}

/// What `xdg-mime <words>` prints (its first line), or "".
fn xdg_mime(words: &[&str]) -> String {
    let mut command = Command::new("xdg-mime");
    command.args(words).env("PATH", plain_path());
    let answer = output_of(&mut command, Duration::from_secs(10)).unwrap_or_default();
    answer.lines().next().unwrap_or("").trim().to_string()
}

/// A file: link as the path it names (file:///home/me/a%20b.txt is
/// /home/me/a b.txt), as Python's urlparse reads it.
fn path_of_link(link: &str) -> String {
    let rest = link.strip_prefix("file:").unwrap_or(link);
    let rest = match rest.strip_prefix("//") {
        Some(after) => after.find('/').map(|at| &after[at..]).unwrap_or(""),
        None => rest,
    };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (bytes, mut out, mut at) = (rest.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|&byte| (byte as char).to_digit(16));
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// xdg-open and gio open: a file, a folder or a link, in the app that opens
/// it by default.
fn open(location: &str, how: &str) -> i32 {
    let location = if location.starts_with("file:") { path_of_link(location) } else { location.to_string() };
    let there = Path::new(&location).exists();
    let scheme = location.split_once(':').map(|(scheme, _)| scheme).filter(|scheme| {
        !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    let kind = match scheme {
        Some(scheme) if !there => format!("x-scheme-handler/{}", scheme.to_ascii_lowercase()),
        _ if there => xdg_mime(&["query", "filetype", &location]),
        _ => {
            eprintln!("{how}: {location}: no such file or folder");
            return 2;
        }
    };
    let app = if kind.is_empty() { String::new() } else { xdg_mime(&["query", "default", &kind]) };
    let Some(path) = Some(app).filter(|app| !app.is_empty()).and_then(|app| entry_file(&app)) else {
        eprintln!("{how}: no app opens {location} on this computer");
        return 3;
    };
    start(&Entry::read(&path), &[location], how)
}

/// The launchers' program (`PROGRAM` runs it): the first word is the name it
/// was called by, the rest are its words. Gives the code to end with.
#[pyfunction]
fn launch(words: Vec<String>) -> i32 {
    let Some((how, words)) = words.split_first() else {
        eprintln!("usage: launch {{{}}} [ARGUMENT...]", LAUNCHERS.join(","));
        return 2;
    };
    let how = how.as_str();
    match how {
        "xdg-open" => {
            if words.len() != 1 || words[0].starts_with('-') {
                return real(how, words);
            }
            open(&words[0], how)
        }
        "gio" => {
            let command = words.first().map(String::as_str);
            if command == Some("launch") && words.len() > 1 && !words[1].starts_with('-') {
                if !Path::new(&words[1]).is_file() {
                    eprintln!("gio: Unable to load ‘{}’: No such file or directory", words[1]);
                    return 1;
                }
                return start(&Entry::read(Path::new(&words[1])), &words[2..], "gio launch");
            }
            if command == Some("open") && words.len() > 1 && !words[1..].iter().any(|word| word.starts_with('-')) {
                let mut code = 0;
                for location in &words[1..] {
                    match open(location, "gio open") {
                        0 => {}
                        failed => code = failed,
                    }
                }
                return code;
            }
            real(how, words)
        }
        "gtk-launch" | "gtk4-launch" => {
            // gtk-launch [OPTION...] APPLICATION [URI...]
            let asks = ["-h", "-?", "--help", "--help-all", "--help-gtk", "-v", "--version"];
            if words.iter().any(|word| asks.contains(&word.as_str())) {
                return real(how, words);
            }
            let rest: Vec<String> = words.iter().skip_while(|word| word.starts_with('-')).cloned().collect();
            let Some(app) = rest.first() else {
                eprintln!("{how}: missing application name");
                eprintln!("Try \"{how} --help\" for more information.");
                return 1;
            };
            let Some(path) = entry_file(app) else {
                eprintln!("{how}: no such application {app}");
                return 2;
            };
            start(&Entry::read(&path), &rest[1..], how)
        }
        _ => {
            eprintln!("usage: launch {{{}}} [ARGUMENT...]", LAUNCHERS.join(","));
            2
        }
    }
}

// ------------------------------------------------------------ the shell tool

/// The Python the launchers run in, and the folder that holds the AutoCua
/// package: this app's own, or the system's python3 when the app is a
/// program of its own (sys.executable is then the app).
fn launcher_python(py: Python<'_>) -> PyResult<(String, String)> {
    let compiled = py.import("AutoCua")?.getattr("IS_COMPILED")?.is_truthy()?;
    let executable: Option<String> = py.import("sys")?.getattr("executable")?.extract()?;
    let python = match executable.filter(|python| !python.is_empty() && !compiled) {
        Some(python) => python,
        None => program_in("python3", &plain_path()).map(|path| path.to_string_lossy().into_owned()).unwrap_or_else(|| "/usr/bin/python3".to_string()),
    };
    let native: String = py.import("AutoCua.agent_native")?.getattr("__file__")?.extract()?;
    let package = Path::new(&native).parent().and_then(Path::parent).map(|folder| folder.to_string_lossy().into_owned());
    Ok((python, package.unwrap_or_default()))
}

/// Makes the launchers in `folder` when they are not there yet: each two
/// lines of sh that run `launch` in `python`.
fn make_launchers(folder: &Path, python: &str, package: &str) -> std::io::Result<()> {
    DirBuilder::new().mode(0o700).recursive(true).create(folder)?;
    for name in LAUNCHERS {
        let path = folder.join(name);
        if path.is_file() {
            continue;
        }
        let lines = format!(
            "#!/bin/sh\n# {MARK} {name} (AutoCua/linux/controller/tool/shell.rs)\nexec {} -I -c {} {} {name} \"$@\"\n",
            quoted(python),
            quoted(PROGRAM),
            quoted(package)
        );
        let made = folder.join(format!("{name}.new"));
        fs::write(&made, lines)?;
        fs::set_permissions(&made, fs::Permissions::from_mode(0o755))?;
        fs::rename(&made, &path)?;
    }
    Ok(())
}

/// Whether a name can be set in sh (export NAME=...).
fn settable(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The lines that go before a command on the Agent screen: what its
/// environment changes (AgentScreen.environment), and the folder of the
/// launchers first in PATH. The Agent screen is made when there is none.
fn before_command(py: Python<'_>) -> Result<String, String> {
    let said = |error: PyErr| error.value(py).to_string();
    let screen = py.import("AutoCua.agent_screen.linux.service").and_then(|service| service.call_method0("agent_screen")).map_err(said)?;
    let environment: BTreeMap<String, String> = screen.call_method0("environment").and_then(|made| made.extract()).map_err(said)?;
    // The Agent screen's own folder holds its key: the launchers go there, and go with it.
    let key = environment.get("XAUTHORITY").ok_or("it has no key file")?;
    let folder = Path::new(key).parent().ok_or("its key file has no folder")?.join("bin");
    let (python, package) = launcher_python(py).map_err(said)?;
    make_launchers(&folder, &python, &package).map_err(|error| format!("its launchers could not be made: {error}"))?;
    let mut lines = Vec::new();
    for (name, value) in environment.iter().filter(|(name, _)| settable(name)) {
        if std::env::var(name).ok().as_deref() != Some(value.as_str()) {
            lines.push(format!("export {name}={}", quoted(value)));
        }
    }
    let gone: Vec<String> =
        std::env::vars_os().filter_map(|(name, _)| name.into_string().ok()).filter(|name| settable(name) && !environment.contains_key(name)).collect();
    if !gone.is_empty() {
        lines.push(format!("unset {}", gone.join(" ")));
    }
    // ${PATH:+...}: with no PATH at all the folder stands alone, with no empty place after it.
    lines.push(format!("export PATH={}\"${{PATH:+:$PATH}}\"", quoted(&folder.to_string_lossy())));
    Ok(lines.join("\n"))
}

/// What the shell tool (ShellService) runs its commands through in an Agent
/// screen run, in place of its own sandbox, which it is made with: `run` and
/// `get_cwd` are all the tool asks of a sandbox. The sandbox still runs each
/// command, in its folder, with its rules and time limits, and the reply
/// reads as it does on the person's screen. Before the command come a few
/// lines that give it the Agent screen's environment and its launchers, first
/// in PATH (see the top of this file).
#[pyclass(frozen, module = "AutoCua.agent_native.linux.controller.tool.shell")]
pub struct AgentScreenShell {
    /// The shell tool's own sandbox: every command runs there.
    #[pyo3(get)]
    sandbox: Py<PyAny>,
}

#[pymethods]
impl AgentScreenShell {
    #[new]
    fn new(sandbox: Py<PyAny>) -> Self {
        AgentScreenShell { sandbox }
    }

    /// Run one command of the shell tool on the Agent screen.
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
        match before_command(py) {
            Ok(before) => self.sandbox.bind(py).call_method1("run", (format!("{before}\n{text}"), input_text)),
            Err(why) => {
                // Not run at all: without the Agent screen's environment it would run on the person's screen.
                let refused = PyDict::new(py);
                refused.set_item("success", false)?;
                refused.set_item("error", format!("Not run: the Agent screen is not ready ({why})."))?;
                Ok(refused.into_any())
            }
        }
    }

    /// The folder the commands run in: the sandbox's.
    fn get_cwd<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.sandbox.bind(py).call_method0("get_cwd")
    }
}

// ---------------------------------------------------------------- its part

/// Fills AutoCua.agent_native.linux.controller.tool.shell.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(launch, m)?)?;
    m.add_class::<AgentScreenShell>()
}
