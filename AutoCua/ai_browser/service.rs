//! The AI Browser app: what the left bar's AI Browser button (ui/ai_browser)
//! makes, an app of the system's own that runs AutoCua with no window
//! (ui/service.py --ai-browser) behind the person's own Chrome with the
//! AutoCua extension, whose side panel is then the whole app. macOS:
//! ~/Applications/AI Browser.app, kept in the Dock (mac.rs). Windows: a Start
//! menu and a desktop shortcut (windows.rs). Linux: an app menu entry, kept in
//! GNOME's dock (linux.rs). Each starts launch.py (~/.AutoCua/ai_browser) with
//! the app's own Python: it pins the app's data folder, its .env and its
//! working folder, as the app had them when the button was pressed, and runs
//! the hidden mode. Made again on each press, so a moved checkout or a new
//! Python is picked up. AutoCua.agent_native.ai_browser for Python
//! (ai_browser/__init__.py).

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pyo3::prelude::*;
use pyo3::types::PyDict;

/// The app's name, as the system shows it.
pub const NAME: &str = "AI Browser";

/// What the button made: where the app is (the .app on macOS, the Start menu
/// shortcut on Windows, the menu entry on Linux), and whether it is kept in the
/// dock (the taskbar on Windows, where no program may pin one).
pub struct Made {
    pub path: PathBuf,
    pub pinned: bool,
}

/// The person's home folder.
pub fn home_dir() -> PathBuf {
    match std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        Some(h) => PathBuf::from(h),
        None => PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()),
    }
}

/// The app's own folder, beside the staged extension (~/.AutoCua/ai_browser):
/// launch.py, the icon Windows and Linux point at, the log and the lock. Moved
/// with the staged copy (a test's AutoCua_BRIDGE_DEST, stage_bridge::default_dest).
fn state_dir() -> PathBuf {
    let dest = crate::browser::stage_bridge::default_dest();
    dest.parent().map(Path::to_path_buf).unwrap_or(dest).join("ai_browser")
}

/// A Python string literal of `s`: a JSON string is one (its escapes are Python's).
fn py_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

/// launch.py: the app's folders pinned as the app had them (AutoCua/__init__.py
/// data_root and env_file read the two variables), the package found where the
/// app found it (a checkout is not installed in its Python), then
/// ui/service.py's hidden mode, run the way `python -m` runs it.
fn launch_py(data_dir: &str, env_file: &str, package_parent: &str, cwd: &str) -> String {
    format!(
        "# AI Browser: made by the AutoCua app's AI Browser button (AutoCua/ai_browser),\n\
         # and made again on each press. AutoCua with no window\n\
         # (AutoCua/ui/service.py --ai-browser), behind Chrome with the AutoCua\n\
         # extension, whose side panel is the app.\n\
         import os\n\
         import runpy\n\
         import sys\n\
         \n\
         os.environ[\"AutoCua_DATA_DIR\"] = {data}\n\
         os.environ[\"AutoCua_ENV_FILE\"] = {env}\n\
         sys.path.insert(0, {package})\n\
         os.chdir({cwd})\n\
         sys.argv = [sys.argv[0], \"--ai-browser\"] + sys.argv[1:]\n\
         runpy.run_module(\"AutoCua.ui.service\", run_name=\"__main__\", alter_sys=True)\n",
        data = py_str(data_dir),
        env = py_str(env_file),
        package = py_str(package_parent),
        cwd = py_str(cwd),
    )
}

/// Make the app (see the top of this file) for the Python `python` (the app's own,
/// sys.executable), the data folder, .env and working folder the app has, and the
/// folder holding the AutoCua package. `home`: make it there in place of the
/// person's home (tests): then it is not registered with the person's
/// LaunchServices on macOS, and not pinned unless `pin` says so. `pin`: keep it in
/// the dock too (by default, when no `home` is given). Answers {"path", "pinned",
/// "launch"}.
#[pyfunction]
#[pyo3(signature = (python, cwd, data_dir, env_file, package_parent, home=None, pin=None))]
#[allow(clippy::too_many_arguments)]
pub fn create_app(
    py: Python<'_>,
    python: String,
    cwd: String,
    data_dir: String,
    env_file: String,
    package_parent: String,
    home: Option<String>,
    pin: Option<bool>,
) -> PyResult<Py<PyAny>> {
    let icons = crate::native_dir(py)?.join("ai_browser");
    let (made, launch) = py.detach(move || -> io::Result<(Made, PathBuf)> {
        let given = home.map(PathBuf::from);
        let pin = pin.unwrap_or(given.is_none());
        let home = given.clone().unwrap_or_else(home_dir);
        let state = match &given {
            Some(h) => h.join(".AutoCua").join("ai_browser"),
            None => state_dir(),
        };
        fs::create_dir_all(&state)?;
        let launch = state.join("launch.py");
        fs::write(&launch, launch_py(&data_dir, &env_file, &package_parent, &cwd))?;
        let icon = |name: &str| {
            fs::read(icons.join(name)).map_err(|e| io::Error::other(format!("{name}: {e}")))
        };
        let made = if cfg!(target_os = "macos") {
            super::mac::create(&home, given.is_some(), &python, &launch, &icon("icon_mac.png")?, pin)?
        } else if cfg!(windows) {
            super::windows::create(given.as_deref(), &state, &python, &launch, &cwd, &icon("icon.png")?)?
        } else {
            super::linux::create(&home, given.is_some(), &state, &python, &launch, &icon("icon.png")?, pin)?
        };
        Ok((made, launch))
    })?;
    let out = PyDict::new(py);
    out.set_item("path", made.path.display().to_string())?;
    out.set_item("pinned", made.pinned)?;
    out.set_item("launch", launch.display().to_string())?;
    Ok(out.into_any().unbind())
}

/// The lock that says an AI Browser runs (instance.lock), held for the rest of the
/// process's life once taken.
static INSTANCE: Mutex<Option<File>> = Mutex::new(None);

/// Take the AI Browser's lock: true when this process now runs the AI Browser,
/// false when another process does (a second start: it brings Chrome forward and
/// ends, ui/service.py). The system drops the lock with its process, a crashed one
/// too.
#[pyfunction]
pub fn hold_instance() -> PyResult<bool> {
    let dir = state_dir();
    fs::create_dir_all(&dir)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("instance.lock"))?;
    match file.try_lock() {
        Ok(()) => {
            if let Ok(mut slot) = INSTANCE.lock() {
                *slot = Some(file);
            }
            Ok(true)
        }
        Err(std::fs::TryLockError::WouldBlock) => Ok(false),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

/// Where the AI Browser writes what it prints (ai_browser.log in its folder), the
/// folder made.
#[pyfunction]
pub fn log_file() -> PyResult<String> {
    let dir = state_dir();
    fs::create_dir_all(&dir)?;
    Ok(dir.join("ai_browser.log").display().to_string())
}

/// Whether a Chrome is open on the person's own profile, or on the user data folder
/// `profile`: the AI Browser lives as long as it does.
#[pyfunction]
#[pyo3(signature = (profile=None))]
pub fn chrome_running(py: Python<'_>, profile: Option<String>) -> bool {
    let dir = profile.map(PathBuf::from).unwrap_or_else(crate::browser::bridge::default_user_data_dir);
    py.detach(|| crate::browser::connector::profile_locked_by_live_chrome(&dir))
}

/// Bring the Chrome that is open (on `profile`, else the person's own) to the
/// front: a second start of the AI Browser, or a click on its Dock icon while it
/// runs (macOS). Only while one is open: started from here it would come up
/// without the extension.
#[pyfunction]
#[pyo3(signature = (profile=None))]
pub fn bring_chrome_forward(py: Python<'_>, profile: Option<String>) -> PyResult<()> {
    let chrome = crate::browser::connector::find_chrome().map_err(PyErr::from)?;
    let profile = profile.map(PathBuf::from);
    py.detach(move || {
        if cfg!(target_os = "macos") {
            super::mac::bring_forward(&chrome);
        } else if cfg!(windows) {
            super::windows::bring_forward(&chrome, profile.as_deref());
        } else {
            super::linux::bring_forward(&chrome, profile.as_deref());
        }
    });
    Ok(())
}

/// Tell the person why the AI Browser could not start, in a window of the
/// system's own: it has no window or terminal of its own to say it in.
#[pyfunction]
pub fn show_error(py: Python<'_>, title: String, text: String) {
    py.detach(move || {
        if cfg!(target_os = "macos") {
            super::mac::show_error(&title, &text);
        } else if cfg!(windows) {
            super::windows::show_error(&title, &text);
        } else {
            super::linux::show_error(&title, &text);
        }
    });
}

/// Fills AutoCua.agent_native.ai_browser.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(create_app, m)?)?;
    m.add_function(wrap_pyfunction!(hold_instance, m)?)?;
    m.add_function(wrap_pyfunction!(log_file, m)?)?;
    m.add_function(wrap_pyfunction!(chrome_running, m)?)?;
    m.add_function(wrap_pyfunction!(bring_chrome_forward, m)?)?;
    m.add_function(wrap_pyfunction!(show_error, m)?)?;
    Ok(())
}
