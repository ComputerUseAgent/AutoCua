//! The ToDo task list: the copy of ios/controller/task_tracker/service.rs.
//! Lives at android/scratchpad/todo/todo.md (scratchpad/<session>/todo/
//! for a parallel task, AutoCua_ANDROID_SESSION), so each task's list stays
//! its own.

use std::path::{Path, PathBuf};

use crate::android::agent::android_use::service::read_text;

pub struct TaskTrackerService {
    pub todo_dir: PathBuf,
    pub todo_file: PathBuf,
}

impl TaskTrackerService {
    /// `android_dir` is AutoCua/android. The folder is made here; failing
    /// that is an error, as on iOS.
    pub fn new(android_dir: &Path) -> std::io::Result<Self> {
        let session = std::env::var("AutoCua_ANDROID_SESSION").unwrap_or_default();
        let todo_dir = if session.is_empty() {
            android_dir.join("scratchpad").join("todo")
        } else {
            android_dir.join("scratchpad").join(session).join("todo")
        };
        std::fs::create_dir_all(&todo_dir).map_err(|e| {
            eprintln!("Error creating todo directory: {e}");
            e
        })?;
        let todo_file = todo_dir.join("todo.md");
        Ok(TaskTrackerService { todo_dir, todo_file })
    }

    /// Save todo list content to the markdown file with auto-numbering.
    pub fn save_todo(&self, todo_content: &str) -> bool {
        let numbered = Self::add_task_numbers(todo_content);
        match std::fs::write(&self.todo_file, numbered) {
            Ok(()) => true, // Silent save - no terminal output
            Err(e) => {
                eprintln!("Error saving todo list: {e}");
                false
            }
        }
    }

    /// Add #1., #2., etc. numbering to each task line.
    fn add_task_numbers(todo_content: &str) -> String {
        let mut numbered: Vec<String> = Vec::new();
        let mut task_number = 1;
        for line in todo_content.split('\n') {
            // A task line starts with - [ ] or - [x] (see task_body)
            if let Some(task) = task_body(line) {
                numbered.push(format!("#{task_number}. {task}"));
                task_number += 1;
            } else {
                // Keep non-task lines as they are (like Objective:)
                numbered.push(line.to_string());
            }
        }
        numbered.join("\n")
    }

    /// Mark task #number complete.
    pub fn update_task(&self, task_number: i64) -> bool {
        if !self.todo_file.exists() {
            eprintln!("Todo file doesn't exist");
            return false;
        }
        let content = match read_text(&self.todo_file) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("Error updating task: {e}");
                return false;
            }
        };
        let mut lines: Vec<String> = content.split('\n').map(str::to_string).collect();
        let prefix = format!("#{task_number}.");
        for line in lines.iter_mut() {
            // The line starts with the task number (e.g. "#1. - [ ]"), and it
            // is a task line: a note written as "#1. ..." is not task #1, so
            // it is passed over instead of ticked (or stopping the search).
            if line.trim().starts_with(&prefix) && task_body(line).is_some() {
                // Its own box, not a "- [x]" somewhere in its text
                if task_body(line).is_some_and(|task| task.starts_with("- [x]")) {
                    return true; // already complete
                }
                // Mark as complete: replace [ ] with [x], once
                *line = line.replacen("- [ ]", "- [x]", 1);
                return match std::fs::write(&self.todo_file, lines.join("\n")) {
                    Ok(()) => true,
                    Err(e) => {
                        eprintln!("Error updating task: {e}");
                        false
                    }
                };
            }
        }
        eprintln!("Task #{task_number} not found in todo list");
        false
    }

    /// Replace the line of task #`line` with `value`, or remove it when
    /// `value` is empty (`rewrite_todo`, see rewritten below). Ok and Err both
    /// hold the words that tell the model.
    pub fn rewrite_task(&self, line: &str, value: &str, reason: &str) -> Result<String, String> {
        if !self.todo_file.exists() {
            return Err("no todo list exists yet - call `todo_list` first".to_string());
        }
        let failed = |e: std::io::Error| {
            eprintln!("Error rewriting task: {e}");
            "could not write the todo list".to_string()
        };
        let content = read_text(&self.todo_file).map_err(failed)?;
        let (content, done) = rewritten(&content, line, value, reason)?;
        std::fs::write(&self.todo_file, content).map_err(failed)?;
        Ok(done)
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
