//! Linux's AI Browser (service.rs): an app menu entry
//! (~/.local/share/applications/autocua-ai-browser.desktop) that starts the app's
//! Python with launch.py, its icon beside launch.py (ai-browser.png), and on GNOME
//! a place in the dock (org.gnome.shell favorite-apps). Other desktops list it in
//! their app menu, where the person can pin it. Compiled on every system, so any
//! build checks it; used on Linux only.
#![cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::service::{Made, NAME};

/// The entry's file name: its id for the desktop and the dock.
const DESKTOP_ID: &str = "autocua-ai-browser.desktop";

/// Make (or make again) the entry in `home`'s applications folder for `python`
/// with `launch`, the icon written beside launch.py from `icon` (a 256 PNG), and
/// keep it in GNOME's dock when `pin`. `given`: `home` is a test's, so the
/// person's XDG_DATA_HOME is not used.
pub fn create(home: &Path, given: bool, state: &Path, python: &str, launch: &Path, icon: &[u8], pin: bool) -> io::Result<Made> {
    let png = state.join("ai-browser.png");
    fs::write(&png, icon)?;
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| !given && d.is_absolute())
        .unwrap_or_else(|| home.join(".local").join("share"));
    let apps = data_home.join("applications");
    fs::create_dir_all(&apps)?;
    let entry = apps.join(DESKTOP_ID);
    fs::write(&entry, desktop_entry(python, launch, &png))?;
    make_executable(&entry)?;
    // The menus read the folder again (best effort: not every system has the tool).
    let _ = Command::new("update-desktop-database")
        .arg(&apps)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let pinned = pin && keep_in_dock();
    Ok(Made { path: entry, pinned })
}

/// The .desktop entry: no terminal, and no busy cursor waiting for a window of its
/// own (the window is Chrome's).
fn desktop_entry(python: &str, launch: &Path, icon: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name={NAME}\n\
         Comment=Chrome with the AutoCua extension\n\
         Exec={} {}\n\
         Icon={}\n\
         Terminal=false\n\
         StartupNotify=false\n\
         Categories=Network;Utility;\n",
        exec_arg(python),
        exec_arg(&launch.to_string_lossy()),
        icon.to_string_lossy().replace('\\', "\\\\"),
    )
}

/// `arg` as one argument of an Exec line (the Desktop Entry spec): quoted, with
/// `"`, `` ` ``, `$` and `\` escaped inside the quotes; then every backslash
/// doubled, the value being a string first; and `%` doubled, `%x` being a field code.
fn exec_arg(arg: &str) -> String {
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\").replace('%', "%%")
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Keep the entry in GNOME's dock (its favorite apps), after the apps there. Says
/// whether it is there; false where there is no GNOME (no gsettings, or no such key).
fn keep_in_dock() -> bool {
    let Ok(out) = Command::new("gsettings")
        .args(["get", "org.gnome.shell", "favorite-apps"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let Some(ids) = favorites(&String::from_utf8_lossy(&out.stdout)) else { return false };
    if ids.iter().any(|id| id == DESKTOP_ID) {
        return true;
    }
    let list: Vec<String> = ids.iter().chain([&DESKTOP_ID.to_string()]).map(|id| format!("'{id}'")).collect();
    Command::new("gsettings")
        .args(["set", "org.gnome.shell", "favorite-apps", &format!("[{}]", list.join(", "))])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The ids in gsettings' list, `['a.desktop', 'b.desktop']` (`@as []` when empty);
/// None for anything else.
fn favorites(listed: &str) -> Option<Vec<String>> {
    let inner = listed.trim().trim_start_matches("@as").trim();
    let inner = inner.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split(',')
            .map(|id| id.trim().trim_matches('\'').trim_matches('"').to_string())
            .filter(|id| !id.is_empty())
            .collect(),
    )
}

/// Bring the open browser `chrome` forward (on the user data folder `profile`, else
/// the person's own): started again, it hands over to the one open, which opens a
/// window, and ends. Waited for on a thread of its own, so it leaves no zombie.
pub fn bring_forward(chrome: &Path, profile: Option<&Path>) {
    let mut cmd = Command::new(chrome);
    if let Some(dir) = profile {
        cmd.arg(format!("--user-data-dir={}", dir.display()));
    }
    if let Ok(mut child) = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// A dialog with `title` and `text`: zenity (GNOME), else kdialog (KDE), else a
/// notification.
pub fn show_error(title: &str, text: &str) {
    let tries: [(&str, Vec<String>); 3] = [
        ("zenity", vec!["--error".into(), format!("--title={title}"), format!("--text={text}"), "--no-markup".into()]),
        ("kdialog", vec!["--title".into(), title.into(), "--error".into(), text.into()]),
        ("notify-send", vec![title.into(), text.into()]),
    ];
    for (tool, args) in tries {
        let shown = Command::new(tool)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if shown.is_ok() {
            return;
        }
    }
}
