//! switch_app: Linux's `switch_app` tool (linux/controller/view.py calls it).
//! The app window with that id in the last <switch_app> sent to the model
//! comes on top of the Agent screen, with its dialogs, and gets the keyboard.
//! Nothing is opened or closed.
//!
//! The Agent screen (agent_screen/linux) is an X server with no window
//! manager. Nobody there brings a window forward: Alt + Tab does nothing,
//! there is no dock, and a click does not lift the window it lands in. A
//! window that lies under another could not be reached at all, so this tool
//! does what a window manager would.
//!
//! The ids are the scanner's (switch_app_text of AgentScreenScanner,
//! agent_screen/linux/scan.py): the app windows on the Agent screen, front
//! to back, each id with its X window and its name in the list, in
//! AgentScreenScanner._switch_ids, read from there at each call.
//!
//! What comes on top is the window's whole family (`family`): the window it
//! belongs to, every dialog of that one (a dialog says whose it is: X's
//! WM_TRANSIENT_FOR) and their open menus and tips. Each keeps its place
//! among them, so a dialog stays over its window. The app window in front of
//! them gets the keyboard, as a click gives it to the window clicked
//! (give_keyboard in linux/controller/service.py): the keys of a hotkey or a
//! typewrite after it go there.
//!
//! X's requests are written by hand, as the Agent screen's own are
//! (agent_screen/linux/Linux_CUA.rs, which gives this file its connection
//! and the list of the windows): the four used here need no X library.
//!
//! On the person's own screen the tool is not offered (AGENT_SCREEN_TOOLS in
//! linux/tool_registry/service.rs): the desktop there (Wayland) lets no
//! program bring another app's window forward. Called there all the same,
//! the tool says it is for the Agent screen only and does nothing.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::agent_screen::{connect, list_windows, request};

/// The name the tool's log lines go under.
const LOGGER: &str = "AutoCua.linux.controller.tool.switch_app";
/// The Agent screen's scanner: its <switch_app> ids.
const SCANNER: &str = "AutoCua.agent_screen.linux.scan";

// X's requests used here, by their numbers in its protocol.
const CONFIGURE_WINDOW: u8 = 12;
const QUERY_TREE: u8 = 15;
const SET_INPUT_FOCUS: u8 = 42;
const GET_INPUT_FOCUS: u8 = 43;
/// ConfigureWindow is given one thing of the window, its place among the
/// others (its stack mode), and that place is over them all.
const STACK_MODE: u16 = 0x40;
const ABOVE: u32 = 0;
/// SetInputFocus: when the window closes, the keyboard goes to the window
/// under the pointer, as at the start (give_keyboard asks the same).
const BACK_TO_POINTER: u8 = 1;
/// How long the app gets to draw its window before the next look. X keeps
/// no picture of what lay under another window: the app draws it again when
/// it comes on top.
const DRAWN: Duration = Duration::from_millis(300);

// ---------------------------------------------------------------- the tool

/// switch_app {"id": 2}: the app window with that id in <switch_app> on top
/// of the Agent screen. `agent_screen` says the run is on the Agent screen
/// (the view's `control`). Gives the tool's reply: status, action, id, app
/// (the window's name in the list, once it is found) and message.
#[pyfunction]
fn switch_app<'py>(py: Python<'py>, app_id: &Bound<'py, PyAny>, agent_screen: bool) -> PyResult<Bound<'py, PyDict>> {
    if !agent_screen {
        return reply(py, "error", app_id, None, "switch_app is for the Agent screen only.".to_string());
    }
    let listed = py.import(SCANNER)?.getattr("AgentScreenScanner")?.getattr("_switch_ids")?;
    // The id as Python's int() reads it: 2, "2" and 2.0 are the same id, "x" is none.
    let found = match py.import("builtins")?.getattr("int")?.call1((app_id,)) {
        Ok(number) => listed.call_method1("get", (number,))?,
        Err(e) if e.is_instance_of::<PyTypeError>(py) || e.is_instance_of::<PyValueError>(py) => py.None().into_bound(py),
        Err(e) => return Err(e),
    };
    if found.is_none() {
        let have = listed
            .try_iter()?
            .map(|number| Ok(format!("[{}]", number?)))
            .collect::<PyResult<Vec<String>>>()?;
        let have = if have.is_empty() { "none".to_string() } else { have.join(", ") };
        return reply(py, "error", app_id, None, format!(
            "No app has id {app_id} in <switch_app> (its ids now: {have}). The selected one is on top already."));
    }
    let (window, name) = found.extract::<(u32, String)>()?;
    let switched = py.detach(move || {
        let switched = agent_screen_switch(window);
        if matches!(switched, Ok(Switched::OnTop)) {
            thread::sleep(DRAWN);
        }
        switched
    });
    match switched {
        Err(why) => reply(py, "error", app_id, Some(&name), format!("switch_app failed: {why}")),
        Ok(Switched::Closed) => reply(py, "error", app_id, None, format!("App [{app_id}] of <switch_app> has been closed.")),
        Ok(Switched::Under) => reply(py, "error", app_id, Some(&name), format!("'{name}' did not come on top.")),
        Ok(Switched::OnTop) => {
            py.import("logging")?
                .call_method1("getLogger", (LOGGER,))?
                .call_method1("info", (format!("switch_app: [{app_id}] '{name}' is on top of the Agent screen"),))?;
            reply(py, "success", app_id, Some(&name), format!("'{name}' is on top now."))
        }
    }
}

/// The tool's reply.
fn reply<'py>(
    py: Python<'py>,
    status: &str,
    app_id: &Bound<'py, PyAny>,
    app: Option<&str>,
    message: String,
) -> PyResult<Bound<'py, PyDict>> {
    let reply = PyDict::new(py);
    reply.set_item("status", status)?;
    reply.set_item("action", "switch_app")?;
    reply.set_item("id", app_id)?;
    if let Some(app) = app {
        reply.set_item("app", app)?;
    }
    reply.set_item("message", message)?;
    Ok(reply)
}

// ---------------------------------------------------------------- Agent screen

/// A window of the Agent screen's list (`list_windows`), as far as a switch
/// needs it.
struct Seen {
    id: u32,
    /// The process it is of, when X knows it.
    pid: Option<u32>,
    /// A menu or a tip of an app (X's override-redirect), not an app window.
    popup: bool,
    /// The window it says it belongs to, as a dialog does (0: none).
    owner: u32,
}

/// The Agent screen's windows on show now, bottom one first.
fn seen() -> Result<Vec<Seen>, String> {
    Ok(list_windows()?.into_iter().map(|(id, _, _, _, _, pid, _, popup, owner)| Seen { id, pid, popup, owner }).collect())
}

/// How a switch ended.
enum Switched {
    /// The window, or a dialog of it, is the app window in front.
    OnTop,
    /// The window is not on show any more.
    Closed,
    /// Another window is in front all the same.
    Under,
}

/// The app window `window` belongs to: the one it says it is a dialog of,
/// and that one's own, up to a window that belongs to none on show. The
/// scanner lists the windows by the same line (`_main` in
/// agent_screen/linux/scan.py), so an id of <switch_app> names such a one.
fn main_of(listed: &[Seen], window: u32) -> u32 {
    let app_window = |id: u32| listed.iter().find(|each| each.id == id && !each.popup);
    let (mut main, mut passed) = (window, Vec::new());
    loop {
        passed.push(main);
        match app_window(main).and_then(|at| app_window(at.owner)) {
            None => return main,
            Some(owner) if passed.contains(&owner.id) => return window, // its owners go round in a circle: it belongs to itself
            Some(owner) => main = owner.id,
        }
    }
}

/// What comes on top with `window`, bottom one first: the app windows that
/// belong to the same one as it does (`main_of`), and their menus and tips.
/// A menu or tip is theirs when the window it names is one of them (or the
/// menu that one names, and so on), and one that names none when it is of
/// their process.
fn family(listed: &[Seen], window: u32) -> Vec<&Seen> {
    let main = main_of(listed, window);
    let theirs = |each: &Seen| !each.popup && main_of(listed, each.id) == main;
    let processes: Vec<u32> = listed.iter().filter(|each| theirs(each)).filter_map(|each| each.pid).collect();
    let is_in = |each: &&Seen| {
        if !each.popup {
            return theirs(each);
        }
        let mut at = *each;
        for _ in 0..listed.len() {
            match listed.iter().find(|other| other.id == at.owner && other.id != at.id) {
                Some(owner) if !owner.popup => return theirs(owner),
                Some(owner) => at = owner,
                None => break,
            }
        }
        each.pid.is_some_and(|pid| processes.contains(&pid))
    };
    listed.iter().filter(is_in).collect()
}

/// This tool's connection to the Agent screen's X server. X numbers its
/// answers by the requests sent.
struct X {
    line: UnixStream,
    sent: u16,
}

impl X {
    /// Sends one request. Gives the number X answers it by.
    fn send(&mut self, ask: &[u8]) -> io::Result<u16> {
        self.line.write_all(ask)?;
        self.sent = self.sent.wrapping_add(1);
        Ok(self.sent)
    }

    /// Sends one request and gives its answer, or nothing when X answered it
    /// with an error (a window that closed in between). What comes before it
    /// is passed over: an error of an earlier request, which has no answer
    /// of its own, and events, of which none were asked for.
    fn ask(&mut self, ask: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let asked = self.send(ask)?;
        loop {
            let mut packet = vec![0u8; 32];
            self.line.read_exact(&mut packet)?;
            if packet[0] == 1 {
                let more = number(&packet, 4) as usize * 4;
                packet.resize(32 + more, 0);
                self.line.read_exact(&mut packet[32..])?;
            }
            let its = u16::from_le_bytes([packet[2], packet[3]]);
            match packet[0] {
                0 if its == asked => return Ok(None),
                1 if its == asked => return Ok(Some(packet)),
                _ => {}
            }
        }
    }
}

/// The number at `at` in what X sent: four bytes, low byte first.
fn number(packet: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([packet[at], packet[at + 1], packet[at + 2], packet[at + 3]])
}

/// Whether `window` has the keyboard, itself or by a window inside it.
fn has_keyboard(x: &mut X, window: u32, root: u32) -> io::Result<bool> {
    let Some(focus) = x.ask(&request(GET_INPUT_FOCUS, 0, &[]))? else {
        return Ok(false);
    };
    let mut holder = number(&focus, 8);
    for _ in 0..32 {
        if holder == window {
            return Ok(true);
        }
        // Nobody (0), the window under the pointer (1), or the root: nothing is above.
        if holder <= 1 || holder == root {
            return Ok(false);
        }
        match x.ask(&request(QUERY_TREE, 0, &[&holder.to_le_bytes()]))? {
            Some(tree) => holder = number(&tree, 12), // the window it is in
            None => return Ok(false),
        }
    }
    Ok(false)
}

/// switch_app on the Agent screen: `window` and its family come on top of
/// every other window there, bottom one first, so each keeps its place among
/// them, and the app window in front of them gets the keyboard when it does
/// not have it (itself or by a window inside it). Then a new look at the
/// screen's windows says how it ended.
fn agent_screen_switch(window: u32) -> Result<Switched, String> {
    let lost = |why: io::Error| format!("the Agent screen did not bring the window on top: {why}");
    let refused = |why: &str| format!("the Agent screen did not let switch_app in: {why}");
    let listed = seen()?;
    if !listed.iter().any(|each| each.id == window && !each.popup) {
        return Ok(Switched::Closed);
    }
    let rising = family(&listed, window);
    let (line, root) = connect(&lost, &refused)?;
    let mut x = X { line, sent: 0 };
    for each in &rising {
        let place = request(CONFIGURE_WINDOW, 0, &[&each.id.to_le_bytes(), &STACK_MODE.to_le_bytes(), &[0, 0], &ABOVE.to_le_bytes()]);
        x.send(&place).map_err(lost)?;
    }
    if let Some(front) = rising.iter().rev().find(|each| !each.popup) {
        if !has_keyboard(&mut x, front.id, root).map_err(lost)? {
            // The window, and no time: now.
            x.send(&request(SET_INPUT_FOCUS, BACK_TO_POINTER, &[&front.id.to_le_bytes(), &0u32.to_le_bytes()])).map_err(lost)?;
        }
    }
    // X has done them all once it answers a request sent after them.
    x.ask(&request(GET_INPUT_FOCUS, 0, &[])).map_err(lost)?;
    drop(x);

    let now = seen()?;
    if !now.iter().any(|each| each.id == window && !each.popup) {
        return Ok(Switched::Closed);
    }
    let main = main_of(&now, window);
    match now.iter().rev().find(|each| !each.popup) {
        Some(top) if main_of(&now, top.id) == main => Ok(Switched::OnTop),
        _ => Ok(Switched::Under),
    }
}

/// Fills AutoCua.agent_native.linux.controller.tool.switch_app: switch_app.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(switch_app, m)?)
}
