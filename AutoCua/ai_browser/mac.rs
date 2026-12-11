//! macOS's AI Browser (service.rs): ~/Applications/AI Browser.app, kept in the
//! Dock. Its program is a two-line shell script that hands over to the app's
//! Python with launch.py. LSUIElement: while it runs it has no Dock icon of its
//! own and no menu bar; the Dock's kept icon starts it, and a click on that icon
//! while it runs reaches it as a reopen (ui/service.py), which brings Chrome
//! forward. Compiled on every system, so any build checks it; used on macOS only.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use super::service::{Made, NAME};

/// The app's bundle identifier: how the Dock and LaunchServices know it.
const BUNDLE_ID: &str = "com.ashishyadav.AutoCua.AIBrowser";

/// LaunchServices' own tool: it reads the bundle again, so Finder and the Dock
/// show its new icon.
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/\
                          LaunchServices.framework/Support/lsregister";

/// Make (or make again) the app in `home`/Applications for `python` with `launch`,
/// its icon packed from `icon` (a 1024 PNG), and keep it in the Dock when `pin`.
/// A bundle of that name that is not this app is left alone, and said. `given`:
/// `home` is a test's, so the bundle is not registered with the person's
/// LaunchServices (it has the real app's id, and would answer to it).
pub fn create(home: &Path, given: bool, python: &str, launch: &Path, icon: &[u8], pin: bool) -> io::Result<Made> {
    let app = home.join("Applications").join(format!("{NAME}.app"));
    let contents = app.join("Contents");
    let plist = contents.join("Info.plist");
    if app.exists() && !fs::read_to_string(&plist).is_ok_and(|p| p.contains(BUNDLE_ID)) {
        return Err(io::Error::other(format!(
            "{} is another app: move it away and press AI Browser again",
            app.display()
        )));
    }
    fs::create_dir_all(contents.join("MacOS"))?;
    fs::create_dir_all(contents.join("Resources"))?;
    fs::write(&plist, info_plist())?;
    let program = contents.join("MacOS").join(NAME);
    fs::write(&program, script(python, launch))?;
    make_executable(&program)?;
    fs::write(contents.join("Resources").join("AppIcon.icns"), icns(icon))?;
    // Finder and the Dock keep the old icon until the bundle reads as changed.
    if !given {
        quiet(Command::new("/usr/bin/touch").arg(&app));
        quiet(Command::new(LSREGISTER).arg("-f").arg(&app));
    }
    let pinned = pin && keep_in_dock(&app);
    Ok(Made { path: app, pinned })
}

/// Info.plist: an app with no Dock icon or menu bar of its own (LSUIElement).
fn info_plist() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>CFBundleDevelopmentRegion</key>\n\t<string>en</string>\n\
         \t<key>CFBundleDisplayName</key>\n\t<string>{NAME}</string>\n\
         \t<key>CFBundleExecutable</key>\n\t<string>{NAME}</string>\n\
         \t<key>CFBundleIconFile</key>\n\t<string>AppIcon</string>\n\
         \t<key>CFBundleIdentifier</key>\n\t<string>{BUNDLE_ID}</string>\n\
         \t<key>CFBundleInfoDictionaryVersion</key>\n\t<string>6.0</string>\n\
         \t<key>CFBundleName</key>\n\t<string>{NAME}</string>\n\
         \t<key>CFBundlePackageType</key>\n\t<string>APPL</string>\n\
         \t<key>CFBundleShortVersionString</key>\n\t<string>1.0</string>\n\
         \t<key>CFBundleVersion</key>\n\t<string>1</string>\n\
         \t<key>LSUIElement</key>\n\t<true/>\n\
         \t<key>NSHighResolutionCapable</key>\n\t<true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

/// The bundle's program: the app's Python with launch.py, in its place (exec), so
/// the process LaunchServices started is the one that gets the Dock's reopen.
fn script(python: &str, launch: &Path) -> String {
    format!(
        "#!/bin/sh\n\
         # AI Browser, made by the AutoCua app's AI Browser button (AutoCua/ai_browser).\n\
         exec {} {}\n",
        sh_quote(python),
        sh_quote(&launch.to_string_lossy())
    )
}

/// Run `cmd` to its end with nothing in or out; whether it worked is not asked.
fn quiet(cmd: &mut Command) {
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// `s` as one shell word.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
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

/// An .icns of one 1024 PNG (`ic10`, 512 points at 2x): macOS draws every smaller
/// size from it.
fn icns(png: &[u8]) -> Vec<u8> {
    let entry = 8 + png.len();
    let total = 8 + entry;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&(total as u32).to_be_bytes());
    out.extend_from_slice(b"ic10");
    out.extend_from_slice(&(entry as u32).to_be_bytes());
    out.extend_from_slice(png);
    out
}

/// Keep the app in the Dock, after the apps there (com.apple.dock persistent-apps),
/// and restart the Dock so it shows. One there already (by its address or its
/// bundle id) is left as it is, and the Dock is not restarted. Says whether it is
/// in the Dock.
fn keep_in_dock(app: &Path) -> bool {
    let Ok(url) = url::Url::from_directory_path(app) else { return false };
    let url = url.to_string();
    let listed = Command::new("/usr/bin/defaults")
        .args(["read", "com.apple.dock", "persistent-apps"])
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    if listed.contains(&url) || listed.contains(BUNDLE_ID) {
        return true;
    }
    let tile = format!(
        "<dict><key>tile-data</key><dict><key>file-data</key><dict>\
         <key>_CFURLString</key><string>{}</string>\
         <key>_CFURLStringType</key><integer>15</integer>\
         </dict></dict><key>tile-type</key><string>file-tile</string></dict>",
        url.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    );
    let added = Command::new("/usr/bin/defaults")
        .args(["write", "com.apple.dock", "persistent-apps", "-array-add", &tile])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if added {
        quiet(Command::new("/usr/bin/killall").arg("Dock"));
    }
    added
}

/// Bring the browser `chrome` (find_chrome) to the front: `open -a` on its bundle,
/// which, for an app already open, comes forward and gets a reopen (Chrome opens a
/// window when it has none).
pub fn bring_forward(chrome: &Path) {
    let mut cmd = Command::new("/usr/bin/open");
    match crate::browser::bridge::app_bundle(chrome) {
        Some(bundle) => cmd.arg("-a").arg(bundle),
        None => cmd.args(["-b", "com.google.Chrome"]),
    };
    quiet(&mut cmd);
}

/// An alert with `title` and `text` (osascript, the two as its arguments, so
/// nothing in them is read as script).
pub fn show_error(title: &str, text: &str) {
    quiet(Command::new("/usr/bin/osascript").args([
        "-e",
        "on run argv",
        "-e",
        "display alert (item 1 of argv) message (item 2 of argv) as critical",
        "-e",
        "end run",
        title,
        text,
    ]));
}
