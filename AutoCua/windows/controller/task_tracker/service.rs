//! The todo list, the Windows agent's tasks: numbered #1., #2., ... in
//! windows/scratchpad/todo/todo.md. The controller's todo actions
//! (windows/controller/view.py) write it, mark a task done and replace a
//! line, and the agent shows it back to itself every step.
//!
//! The Rust copy of task_tracker/service.py. Python imports it under its old
//! dotted name, AutoCua.windows.controller.task_tracker.service
//! (task_tracker/__init__.py points that name here), and gets the same
//! class, methods, attributes, return values and log records. Python's own
//! rules decide every result, so they are called, not imitated: os.path,
//! open in text mode, int(), the str methods (split, strip, startswith,
//! replace, join, `in`) and the f-strings.
//!
//! It is the iPhone's todo list (ios/controller/task_tracker/service.rs)
//! with Windows' own differences kept (the Mac's too): no session folder for parallel tasks
//! (os.environ is not read), save_todo first asks os.path.exists whether the
//! file is new (the answer is not used, but the call is made), and the
//! module also holds json and datetime, which service.py imported.
//!
//! The instance keeps its two attributes (todo_dir, todo_file) where a
//! Python instance keeps them, in its __dict__, and its methods reach them
//! and each other through the instance, so a caller or a subclass that
//! replaces one is obeyed. A name service.py read as a global (os, logger,
//! open, str, int, enumerate, ValueError, TypeError) is read from this
//! module each time it is used (the helpers in lib.rs's ios::controller).

use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyList, PyString, PyTuple};

use crate::computer::{as_python_class, unpack2, Handling};
use crate::ios::agent::iphone_use::service::with;
use crate::ios::controller::{
    agent_dir, caught, fstring, log, logged, make_dir, name, only_self, open_utf8, os_path, text, unbound_local,
};
use crate::windows::NATIVE;

/// This module, as registered: its globals are read from it at run time.
static MODULE: PyOnceLock<Py<PyModule>> = PyOnceLock::new();

fn module(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    MODULE
        .get_or_try_init(py, || {
            py.import(format!("{NATIVE}.controller.task_tracker.service")).map(Bound::unbind)
        })
        .map(|m| m.bind(py).clone())
}

// ---------------------------------------------------------------------------
// TaskTrackerService
// ---------------------------------------------------------------------------

// The agent's todo list. A plain comment: the Python class had no docstring,
// and a doc comment here would give it one.
#[pyclass(frozen, dict, weakref, subclass)]
pub struct TaskTrackerService;

#[pymethods]
impl TaskTrackerService {
    /// A bare instance, as object.__new__ gave: __init__ fills it in.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs), text_signature = "()")]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        TaskTrackerService
    }

    /// Initialize the Task Tracker Service
    #[pyo3(signature = (*args, **kwargs))]
    fn __init__(slf: &Bound<'_, Self>, args: &Bound<'_, PyTuple>, kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<()> {
        only_self("TaskTrackerService.__init__()", args, kwargs)?;
        let module = module(slf.py())?;
        // Walk up two levels (controller/task_tracker -> windows) to locate the package root
        // (agent_dir finds windows_dir from service.py's __file__, as before).
        slf.setattr("todo_dir", agent_dir(&module, "windows", "task_tracker", "todo", None)?)?;

        let join = os_path(&module, "join")?;
        slf.setattr("todo_file", join.call1((slf.getattr("todo_dir")?, "todo.md"))?)?;

        // Create todo directory if it doesn't exist
        slf.call_method0("_ensure_todo_directory")?;
        Ok(())
    }

    /// Create todo directory if it doesn't exist
    fn _ensure_todo_directory(slf: &Bound<'_, Self>) -> PyResult<()> {
        // Logged, then raised again.
        make_dir(&module(slf.py())?, slf.as_any(), "todo_dir", "Error creating todo directory: ")
    }

    /// Save todo list content to markdown file with auto-numbering
    fn save_todo(slf: &Bound<'_, Self>, todo_content: &Bound<'_, PyAny>) -> PyResult<bool> {
        let module = module(slf.py())?;
        let saved = (|| -> PyResult<()> {
            // Check if file is new
            let exists = os_path(&module, "exists")?;
            // `not` asks the answer's truth, as Python does; the answer is
            // not used after that.
            let _is_new_file = !exists.call1((slf.getattr("todo_file")?,))?.is_truthy()?;

            // Auto-number the tasks
            let numbered_content = slf.call_method1("_add_task_numbers", (todo_content,))?;

            // Write to file (overwrite mode)
            let f = open_utf8(&module, slf.as_any(), "todo_file", "w")?;
            with(&f, |f| {
                f.getattr("write")?.call1((&numbered_content,))?;
                Ok(())
            })?;

            // Silent save - no terminal output
            Ok(())
        })();
        Ok(logged(&module, "Error saving todo list: ", saved)?.is_ok())
    }

    /// Add #1., #2., etc. numbering to each task line
    fn _add_task_numbers<'py>(slf: &Bound<'py, Self>, todo_content: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let py = slf.py();
        let lines = todo_content.call_method1("split", ("\n",))?;
        let numbered_lines = PyList::empty(py);
        let mut task_number: u64 = 1;

        for line in lines.try_iter()? {
            let line = line?;
            // Check if line is a task (starts with - [ ] or - [x], see task_body)
            if let Some(task) = task_body(&line.extract::<String>()?) {
                // Add number prefix
                numbered_lines.append(format!("#{task_number}. {task}"))?;
                task_number += 1;
            } else {
                // Keep non-task lines as-is (like Objective:)
                numbered_lines.append(&line)?;
            }
        }

        PyString::new(py, "\n").call_method1("join", (numbered_lines,))
    }

    /// Update a task in the todo list by marking task #number as complete
    fn update_task(slf: &Bound<'_, Self>, task_number: &Bound<'_, PyAny>) -> PyResult<bool> {
        let py = slf.py();
        let module = module(py)?;
        let updated = (|| -> PyResult<bool> {
            // Read current todo content
            let exists = os_path(&module, "exists")?;
            if !exists.call1((slf.getattr("todo_file")?,))?.is_truthy()? {
                log(&module, "warning", || Ok(text(py, "Todo file doesn't exist")))?;
                return Ok(false);
            }

            let f = open_utf8(&module, slf.as_any(), "todo_file", "r")?;
            // None when __exit__ swallowed an error: Python goes on after the
            // block with `content` never set, runs int() and its except first,
            // and fails only where it reads content, at content.split below.
            let content = with(&f, |f| f.call_method0("read"))?;

            // Convert task_number to int if it's a string
            let task_num = match name(&module, "int").and_then(|int| int.call1((task_number,))) {
                Ok(task_num) => task_num,
                Err(e) => {
                    // except (ValueError, TypeError): the two names are read
                    // and checked while the error is being handled.
                    let _handling = Handling::new(py, &e);
                    let kinds = PyTuple::new(py, [name(&module, "ValueError")?, name(&module, "TypeError")?])?;
                    if !caught(py, &e, kinds.as_any())? {
                        return Err(e);
                    }
                    log(&module, "warning", || fstring(py, &[&text(py, "Invalid task number: "), task_number]))?;
                    return Ok(false);
                }
            };

            // Find and update the line with matching #number
            let Some(content) = content else {
                return Err(unbound_local(py, "content"));
            };
            let lines = content.call_method1("split", ("\n",))?;
            let mut updated = false;

            for item in name(&module, "enumerate")?.call1((&lines,))?.try_iter()? {
                let (i, line) = unpack2(&item?)?;
                // Check if line starts with the task number (e.g., "#1. - [ ]")
                // and is a task line: a note written as "#1. ..." is not task
                // #1, so it is passed over instead of ticked (or stopping the
                // search before the real task below it).
                let startswith = line.call_method0("strip")?.getattr("startswith")?;
                if startswith.call1((fstring(py, &[&text(py, "#"), &task_num, &text(py, ".")])?,))?.is_truthy()?
                    && task_body(&line.extract::<String>()?).is_some()
                {
                    // Check if already marked complete: its own box, not a
                    // "- [x]" somewhere in its text
                    if task_body(&line.extract::<String>()?).is_some_and(|task| task.starts_with("- [x]")) {
                        log(&module, "info", || {
                            fstring(py, &[&text(py, "Task #"), &task_num, &text(py, " already completed")])
                        })?;
                        return Ok(true);
                    }

                    // Mark as complete: replace [ ] with [x]
                    let replaced = line.call_method1("replace", ("- [ ]", "- [x]", 1))?;
                    lines.set_item(i, replaced)?;
                    updated = true;
                    log(&module, "info", || {
                        fstring(py, &[&text(py, "Marked task #"), &task_num, &text(py, " as complete")])
                    })?;
                    break;
                }
            }

            if updated {
                // Write back to file
                let f = open_utf8(&module, slf.as_any(), "todo_file", "w")?;
                with(&f, |f| {
                    let write = f.getattr("write")?;
                    write.call1((PyString::new(py, "\n").call_method1("join", (&lines,))?,))?;
                    Ok(())
                })?;
                Ok(true)
            } else {
                log(&module, "warning", || {
                    fstring(py, &[&text(py, "Task #"), &task_num, &text(py, " not found in todo list")])
                })?;
                Ok(false)
            }
        })();
        Ok(logged(&module, "Error updating task: ", updated)?.unwrap_or(false))
    }

    /// Replace the line of task #`line` with `value`, or remove it when
    /// `value` is empty (`rewrite_todo`, see rewritten below). Returns
    /// whether it was done, and the words that tell the model.
    fn rewrite_task(
        slf: &Bound<'_, Self>,
        line: &Bound<'_, PyAny>,
        value: &Bound<'_, PyAny>,
        reason: &Bound<'_, PyAny>,
    ) -> PyResult<(bool, String)> {
        let py = slf.py();
        let module = module(py)?;
        let told = (|| -> PyResult<(bool, String)> {
            let exists = os_path(&module, "exists")?;
            if !exists.call1((slf.getattr("todo_file")?,))?.is_truthy()? {
                return Ok((false, "no todo list exists yet - call `todo_list` first".to_string()));
            }
            let f = open_utf8(&module, slf.as_any(), "todo_file", "r")?;
            let Some(content) = with(&f, |f| f.call_method0("read")?.extract::<String>())? else {
                return Err(unbound_local(py, "content"));
            };

            // A field the model left out (None) is ""
            let sent = |field: &Bound<'_, PyAny>| -> PyResult<String> {
                if field.is_none() { Ok(String::new()) } else { field.str()?.extract() }
            };
            let (content, done) = match rewritten(&content, &sent(line)?, &sent(value)?, &sent(reason)?) {
                Ok(changed) => changed,
                Err(message) => return Ok((false, message)),
            };

            // Write back to file
            let f = open_utf8(&module, slf.as_any(), "todo_file", "w")?;
            with(&f, |f| {
                f.getattr("write")?.call1((content,))?;
                Ok(())
            })?;
            Ok((true, done))
        })();
        Ok(logged(&module, "Error rewriting task: ", told)?
            .unwrap_or_else(|_| (false, "could not write the todo list".to_string())))
    }
}

// ---------------------------------------------------------------------------
// The lines of the list
// ---------------------------------------------------------------------------

/// A task line as "- [ ] ..." / "- [x] ...", or None for a line that is no
/// task ("Objective:", a blank one). A "#<n>. " in front, as <todo_list> shows
/// it and the model may copy it back, is taken off, and "- [X]" counts as
/// "- [x]".
fn task_body(line: &str) -> Option<String> {
    let text = without_number(line.trim());
    if text.starts_with("- [ ]") || text.starts_with("- [x]") {
        Some(text.to_string())
    } else {
        text.strip_prefix("- [X]").map(|rest| format!("- [x]{rest}"))
    }
}

/// `text` without the "#<n>. " that <todo_list> shows in front of a task.
fn without_number(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix('#') {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 {
            if let Some(after) = rest[digits..].strip_prefix('.') {
                return after.trim_start();
            }
        }
    }
    text
}

/// `text` without a "(why: ...)" that closes at its very end; one inside the
/// text, with words after it, stays.
fn without_why(text: &str) -> String {
    if let Some(open) = text.rfind(" (why: ") {
        let mut depth = 0;
        for (i, c) in text[open + 1..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                if open + 1 + i + 1 == text.len() {
                    return text[..open].trim_end().to_string();
                }
                break;
            }
        }
    }
    text.to_string()
}

/// `list` with one task line replaced (`rewrite_todo`), and what was done, in
/// words for the model; or the words for why it was not. The line is found by
/// its number and keeps it, is open again, and the reason stays beside it as
/// "(why: ...)". An empty `value` removes the line. The other lines keep their
/// numbers until `todo_list` writes the whole list again: the model may tick
/// or replace more of them in the same turn by the numbers it saw.
fn rewritten(list: &str, line: &str, value: &str, reason: &str) -> Result<(String, String), String> {
    // The first number in it: "#2. - [ ] 128GB: ..." is line 2, not 2128.
    let line = line.trim();
    let digits: String =
        line.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return Err(format!("'{line}' has no task number in it"));
    }
    let number: u64 = digits.parse().unwrap_or(u64::MAX);
    // A few words: the reason sits on the line, shown every step. Its round
    // brackets become square ones, so the "(why: ...)" around it always closes.
    let mut reason = reason.split_whitespace().collect::<Vec<_>>().join(" ").replace('(', "[").replace(')', "]");
    if reason.chars().count() > 160 {
        reason = reason.chars().take(157).collect::<String>() + "...";
    }
    if reason.is_empty() {
        return Err("no reason given - say in `reason` what the screen or the result showed that the line does not say".to_string());
    }
    if value.trim().contains('\n') {
        return Err("`value` is one line - to add or split lines, write the list again with `todo_list`".to_string());
    }
    let prefix = format!("#{number}.");
    let mut lines: Vec<String> = list.split('\n').map(str::to_string).collect();
    // A task line only: a note the model wrote as "#1. ..." is not task #1.
    let Some(at) = lines.iter().position(|l| l.trim().starts_with(&prefix) && task_body(l).is_some()) else {
        return Err(format!("there is no task #{number} in the todo list"));
    };
    // A "#n. ", a "- [ ]" and an old "(why: ...)" the model put in the new line
    // are taken off, so the number, the box and the reason are never doubled.
    let flat = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat = without_number(&flat).to_string();
    let text = match task_body(&flat) {
        Some(body) => body[5..].trim().to_string(),
        None => flat,
    };
    let text = without_why(&text);
    let done = if text.is_empty() {
        lines.remove(at);
        format!("task #{number} removed; the other lines keep their numbers until the list is written again")
    } else {
        lines[at] = format!("#{number}. - [ ] {text} (why: {reason})");
        format!("task #{number} replaced and open again")
    };
    Ok((lines.join("\n"), done))
}

// ---------------------------------------------------------------------------
// Its part of the module
// ---------------------------------------------------------------------------

/// Fills the module that takes service.py's place: the names service.py
/// had, its imports (os, json, logging, and datetime from datetime, which
/// it imported and never used) and its logger included, in its order.
///
/// `m` carries Python's name for the module (lib.rs makes it so): the
/// logger is named after it, logging.getLogger(__name__) as before, and the
/// class reports it as its __module__.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    let python_name = m.name()?;
    m.add("os", py.import("os")?)?;
    m.add("json", py.import("json")?)?;
    let logging = py.import("logging")?;
    m.add("logging", &logging)?;
    // from datetime import datetime: the class, not the module.
    m.add("datetime", py.import("datetime")?.getattr("datetime")?)?;
    m.add("logger", logging.call_method1("getLogger", (&python_name,))?)?;
    m.add_class::<TaskTrackerService>()?;
    let class = py.get_type::<TaskTrackerService>();
    as_python_class(&class, &python_name)?;
    // The Python class had no docstring: None, where the extension gives "".
    class.setattr("__doc__", py.None())?;
    // What Python 3.13 gave the class statement: its line in service.py and
    // the attributes its methods set through self, sorted.
    if py.version_info() >= (3, 13) {
        class.setattr("__firstlineno__", 9)?;
        class.setattr("__static_attributes__", ("todo_dir", "todo_file"))?;
    }
    let _ = MODULE.set(py, m.clone().unbind());
    Ok(())
}
