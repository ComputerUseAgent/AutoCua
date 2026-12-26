//! The image-to-text agent: a small second agent beside an agent that works by
//! screenshots (the browser, computer, iPhone and Android agents), in fast mode
//! and, on a Claude model, in quality mode too. It turns the screenshot of each
//! step into text, and the text takes the screenshot's place in that agent's
//! history: it is cheap, it stays, and a page does not have to be opened again
//! for what it showed.
//!
//! It runs on that agent's own model with the thinking off (or at the lowest
//! level the model has) and no tools, and answers in plain text
//! (system_prompt.md, beside this file, and screen_prompt.md after it where the
//! screenshot is a whole screen). Both get a screenshot at the same time, so its
//! text is there about when the other's answer is. It gets the calls made since
//! its last answer (they led to the screenshot), the user's request, the page's
//! address or the name of the app in front, the element tree and the screenshot:
//! an element's number covers the first digit of a short text there ("4.0"), and
//! the tree has it whole. Its own history holds its answers alone, never an
//! input. When nothing changed since the
//! screenshot before (same address or app, same pixels but for the browser
//! agent's own glow), nothing is sent: the text of that one is used again,
//! and it says first that nothing changed when the agent had acted on the page
//! (ACTS).
//!
//! An agent's loop (browser/agent/main_driver/service.rs, computer/service.rs,
//! ios/agent/iphone_use/service.rs, android/agent/android_use/service.rs) uses
//! it so:
//!
//!   place   before an input is made: every text that is ready is written into
//!           its step's entry of the history, under "image_to_text"; the
//!           screenshots still without one go out themselves, with the input
//!   start   the input goes out: its screenshot goes to a thread of its own
//!           here, and the run never waits for it
//!   added   the model has answered: the step's entry in the history, and its
//!           calls, for the next screenshot
//!   finish  after the run, however it ended: the last texts are waited for
//!
//! And in its request to the model: into_turn, image_line, mark, previous_run.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageFormat, RgbImage};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyString};
use serde_json::{json, Value};

use crate::browser::agent::main_driver::view;
use crate::browser::controller::vault::service::{filled, hide_these};
use crate::browser::tool_registry::service::{LLMManager, SendOutcome};
use crate::llm_provider::llm_manager::{listed_levels, write_level};

/// True keeps this agent's memory on disk, to see each step of it exactly:
/// debug/image_to_text/step_<n>.txt has what was sent (the system prompt, its
/// own history, the input) and what came back, step_<n>.jpg the screenshot.
/// <n> is the agent's step, as the terminal counts them. `debug` is
/// emptied when a run starts. A switch like the scanner's (browser/tree/
/// element.rs): the next start builds the change in.
pub const DEBUG: bool = false;

/// What stands in its history in place of each input: always the same line, so
/// what the provider cached stays the start of the next request.
const NEXT: &str = "Next step.";

/// Its history may get this long, in bytes (some 40 answers): then the older
/// half goes, so it stays fast and cheap on a long run. Not one by one, which
/// would leave the provider nothing cached.
const HISTORY: usize = 24_000;

/// So many answers in a row that failed (each tried three times): the model or
/// its provider does not do this, and the run goes on without.
const GIVE_UP: usize = 3;

/// The longest wait for the last texts once the run is over.
const LAST_WAIT: Duration = Duration::from_secs(30);

/// Two screenshots show the same page when no pixel differs by more than this,
/// by how far it is from the edge, in pixels of the page. The browser agent's
/// own glow (connector/glow) moves all the time: strong at the very edge, faint
/// further in, and it ends at 80. Past it only what a JPEG adds is let through.
const SAME: [(f64, u8); 2] = [(40.0, 96), (80.0, 32)];
const SAME_PAST_IT: u8 = 12;

/// The calls that act on a page or a screen with the pointer, the keys or a
/// script, by their names in the agents' tool lists. When the screenshot after
/// one of them is the one before again, the call changed nothing, and the text
/// says so (unchanged). After any other call (a note, a ToDo tick, a wait) the
/// same screenshot is what to expect, and the text stays as it is.
const ACTS: [&str; 15] = [
    "click", "hold_click", "left_click", "right_click", "ground_click", "ground_drag", "drag_drop", "input",
    "typewrite", "keyboard", "hotkey", "scroll", "ground_scroll", "back", "run_script",
];

/// How such a text says it: also what it is known by in a chat that goes on
/// (resume).
const UNCHANGED: &str = "the screenshot taken next is exactly the same as the one before";

/// What the screenshots of a run show.
#[derive(Clone, Copy, PartialEq)]
pub enum Shows {
    /// A web page: the browser agent's.
    Page,
    /// The screen of a computer.
    Computer,
    /// The screen of an iPhone or an Android phone.
    Phone,
}

impl Shows {
    /// What its vault has typed until now and a screenshot may show: the
    /// browser's vault, or the one the two phone agents share
    /// (vault/service.rs). The computer agent has none.
    fn secrets(self, py: Python<'_>) -> Vec<String> {
        match self {
            Shows::Page => filled(),
            Shows::Computer => Vec::new(),
            Shows::Phone => py
                .import("AutoCua.vault.service")
                .and_then(|vault| vault.getattr("_filled")?.extract())
                .unwrap_or_default(),
        }
    }
}

/// A screenshot: the base64 JPEG as it goes out, and its pixels once it is
/// held against another one.
struct Picture {
    base64: String,
    pixels: OnceLock<Option<RgbImage>>,
}

impl Picture {
    fn pixels(&self) -> Option<&RgbImage> {
        let read = || {
            let jpeg = STANDARD.decode(&self.base64).ok()?;
            Some(image::load_from_memory_with_format(&jpeg, ImageFormat::Jpeg).ok()?.into_rgb8())
        };
        self.pixels.get_or_init(read).as_ref()
    }

    /// The page did not change between the two. `scale`: the screen's pixels to
    /// one of the page's, 0 for a screenshot without the glow.
    fn same_page(&self, other: &Picture, scale: f64) -> bool {
        let (Some(a), Some(b)) = (self.pixels(), other.pixels()) else { return false };
        let (w, h) = a.dimensions();
        // In whole blocks of 16, as the JPEG spreads a difference over its block.
        let bands = SAME.map(|(end, most)| ((end * scale / 16.0).ceil() as u32 * 16, most));
        (w, h) == b.dimensions()
            && a.enumerate_pixels().zip(b.pixels()).all(|((x, y, a), b)| {
                let edge = x.min(y).min(w - 1 - x).min(h - 1 - y);
                let most = bands.iter().find(|(end, _)| edge < *end).map_or(SAME_PAST_IT, |(_, most)| *most);
                a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) <= most)
            })
    }
}

/// One screenshot of the run.
struct Step {
    /// Let go once its text is there and the next screenshot was held against it.
    picture: Option<Arc<Picture>>,
    /// Its step's entry in the history: the list's own object, found again by
    /// being it. None until the model has answered, and once the text is in it.
    entry: Option<Py<PyString>>,
    /// The small agent's answer: None while it writes, empty when it failed.
    text: Option<String>,
    /// The page did not change: the text is the one before, once more.
    again: bool,
}

#[derive(Default)]
struct State {
    steps: Vec<Step>,
    /// The step whose input is out (start), until its entry is there (added).
    current: Option<usize>,
    /// What the agent called since the last answer sent along (start): a step's
    /// calls, by how many screenshots there were then.
    calls: Vec<(usize, String)>,
    /// Where the last screenshot was taken: the page's address, or the app.
    place: String,
    /// The first step whose answer still goes along as history (HISTORY).
    from: usize,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    answered: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answer(&self, step: usize, text: String, again: bool) {
        let mut state = self.lock();
        state.steps[step].text = Some(text);
        state.steps[step].again = again;
        self.answered.notify_all();
    }

    /// A step's text, waited for. It always comes: its own thread gives one, or
    /// an empty one. For a step that used a text again it is that text as it
    /// was first written, without what `unchanged` may have put in front.
    fn text_of(&self, step: usize) -> String {
        let mut state = self.lock();
        loop {
            if state.steps[step].text.is_some() {
                let first = (0..=step).rev().find(|i| !state.steps[*i].again).unwrap_or(step);
                return state.steps[first].text.clone().unwrap_or_default();
            }
            state = self.answered.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[pyclass(frozen)]
pub struct ImageToText {
    shows: Shows,
    pub manager: Py<LLMManager>,
    /// The model's entry at its lowest thinking level (lowest).
    level: Py<PyDict>,
    /// The provider, the model and that level, for DEBUG.
    about: String,
    prompt: String,
    /// How many screenshots without their text go out with an input (place).
    most: usize,
    shared: Arc<Shared>,
}

impl ImageToText {
    /// The small agent for a run: the run's own provider, model and key. None
    /// when it cannot be built: the run then goes on as one without it.
    pub fn beside(py: Python<'_>, shows: Shows, provider: &str, model: &str, key: Option<String>) -> Option<Py<Self>> {
        ImageToText::new(py, shows, provider, model, key)
            .and_then(|images| Py::new(py, images))
            .inspect_err(|e| println!("Image to text is off: {e}"))
            .ok()
    }

    fn new(py: Python<'_>, shows: Shows, provider: &str, model: &str, key: Option<String>) -> PyResult<Self> {
        let manager = LLMManager::build(py, provider, model, key, false, "text", "quality", false, false)?;
        manager.sign("Image to text");
        let folder = crate::native_dir(py)?.join("image_to_text");
        let mut prompt = std::fs::read_to_string(folder.join("system_prompt.md"))?;
        if shows != Shows::Page {
            prompt = prompt + "\n" + &std::fs::read_to_string(folder.join("screen_prompt.md"))?;
        }
        let (thinking, level) = lowest(py, &manager)?;
        Ok(ImageToText {
            shows,
            prompt,
            // A small agent that falls behind must not fill the input with
            // pictures. Groq takes 3 a request and Cerebras 2 on a trial key,
            // the page's own one included; H Company's provider sends the last
            // ones again by itself.
            most: match manager.provider.as_str() {
                "hcompany" => 0,
                "cerebras" => 1,
                "groq" => 2,
                _ => 3,
            },
            level,
            about: format!("Provider: {}\nModel: {}\nThinking: {thinking}", manager.provider, manager.model_short_name),
            manager: Py::new(py, manager)?,
            shared: Arc::default(),
        })
    }

    /// A chat that goes on: the texts in its history are the small agent's own
    /// earlier answers.
    pub fn resume(&self, history: &Bound<'_, PyList>) -> PyResult<()> {
        let mut state = self.shared.lock();
        for entry in history.iter() {
            let text = view::decode_step(&entry.str()?.to_string_lossy()).image_text;
            if !text.is_empty() {
                // The text before once more: as it was, or with "nothing changed" in front.
                let first = state.steps.iter().rev().find(|s| !s.again);
                let again = text.contains(UNCHANGED) || first.is_some_and(|s| s.text.as_ref() == Some(&text));
                state.steps.push(Step { picture: None, entry: None, text: Some(text), again });
            }
        }
        Ok(())
    }

    /// The input of step `number` goes out, and its screenshot to a thread of its
    /// own here (None: a step without one). `place` is the page's address, or the
    /// name of the app in front, `tree` the element tree as the agent gets it, in
    /// its tags. `scale` is the screen's (same_page).
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &self,
        py: Python<'_>,
        number: i64,
        picture: Option<&str>,
        request: &str,
        place: &str,
        tree: &str,
        scale: f64,
    ) {
        // What the vault has typed until now may be on this screenshot, and in the tree.
        let secrets = self.shows.secrets(py);
        let mut state = self.shared.lock();
        state.current = None;
        let Some(picture) = picture else { return };
        let steps = &state.steps;
        let mut texts = steps.iter().rev().filter_map(|s| s.text.as_deref());
        if (0..GIVE_UP).all(|_| texts.next() == Some("")) {
            return;
        }
        // The answers so far, in the order of their steps and up to the first
        // one still being written, so this history only ever grows at its end.
        let mut answers: Vec<(usize, &str)> = (state.from..)
            .zip(&steps[state.from..])
            .map_while(|(i, s)| Some((i, s.text.as_deref()?)))
            .filter(|(i, text)| !text.is_empty() && !steps[*i].again)
            .collect();
        while answers.len() > 1 && answers.iter().map(|(_, text)| text.len()).sum::<usize>() > HISTORY {
            answers.drain(..answers.len() / 2);
        }
        let from = answers.first().map_or(state.from, |(i, _)| *i);
        // More than one step's calls when an answer was not there in time.
        let answered = steps.iter().map_while(|s| s.text.as_deref()).zip(1..).filter(|(text, _)| !text.is_empty());
        let last = answered.last().map_or(0, |(_, count)| count);
        let calls = state.calls.iter().filter(|(count, _)| *count >= last).map(|(_, calls)| calls.as_str());
        let calls = calls.collect::<Vec<_>>().join("\n");
        // What the agent called on the screenshot before this one, of the calls that act on the page.
        let made = state.calls.iter().filter(|(count, _)| *count == steps.len()).flat_map(|(_, calls)| calls.lines());
        let mut acted: Vec<String> =
            made.filter_map(|call| call.split(' ').next()).filter(|name| ACTS.contains(name)).map(String::from).collect();
        acted.dedup();
        let mut messages = vec![json!({"role": "system", "content": self.prompt})];
        for (_, answer) in answers {
            messages.push(json!({"role": "user", "content": NEXT}));
            messages.push(json!({"role": "assistant", "content": answer}));
        }
        messages.push(json!({"role": "user", "content": self.manager.get().cached(NEXT)}));
        let (what, tag) = if self.shows == Shows::Page { ("page", "url") } else { ("screen", "app") };
        let calls = match calls.trim() {
            "" => String::new(),
            calls => format!(
                "<previous_calls>\nMade since your last record: this image shows the {what} after them, with new \
                 [id]s.\n{calls}\n</previous_calls>\n\n"
            ),
        };
        let place: String = hide_these(place, &secrets).chars().take(1000).collect();
        let tree = hide_these(tree, &secrets);
        messages.push(json!({"role": "user", "content": format!(
            "{calls}<user_request>\n{request}\n</user_request>\n\n<{tag}>{place}</{tag}>\n\n{tree}\n\n\
             <image>The {what} now</image>"
        )}));

        let picture = Arc::new(Picture { base64: picture.to_string(), pixels: OnceLock::new() });
        let before = steps.last().filter(|_| state.place == place);
        let before = before.and_then(|s| Some((steps.len() - 1, s.picture.clone()?)));
        state.place = place;
        state.from = from;
        state.calls.retain(|(count, _)| *count >= last);
        for step in state.steps.iter_mut().filter(|s| s.text.is_some()) {
            step.picture = None;
        }
        let step = state.steps.len();
        state.steps.push(Step { picture: Some(picture.clone()), entry: None, text: None, again: false });
        state.current = Some(step);
        drop(state);

        let (manager, level) = (self.manager.clone_ref(py), self.level.clone_ref(py));
        let (shared, about) = (self.shared.clone(), self.about.clone());
        let started = std::thread::Builder::new().name("image-to-text".into()).spawn(move || {
            let same = || before.filter(|(_, old)| old.same_page(&picture, scale)).map(|(old, _)| shared.text_of(old));
            if let Some(text) = catch_unwind(AssertUnwindSafe(same)).ok().flatten().filter(|t| !t.is_empty()) {
                let text = if acted.is_empty() { text } else { unchanged(&text, &acted) };
                if DEBUG {
                    keep(number, &about, None, &picture, &text);
                }
                return shared.answer(step, text, true);
            }
            let send = || {
                Python::attach(|py| {
                    py.import("AutoCua.llm_provider")?.getattr("OWN_LEVEL")?.setattr("entry", level)?;
                    let shots = [picture.base64.clone()];
                    py.detach(|| manager.get().send_rust(&messages, &shots)).map_err(PyErr::from)
                })
            };
            let text = match catch_unwind(AssertUnwindSafe(send)) {
                Ok(Ok(SendOutcome::Text(text))) => hide_these(text.trim(), &secrets),
                _ => String::new(),
            };
            if DEBUG {
                keep(number, &about, Some(&messages), &picture, &text);
            }
            shared.answer(step, text, false);
        });
        if started.is_err() {
            self.shared.answer(step, String::new(), false);
        }
    }

    /// The model has answered, and the step is in the history as `entry`: the
    /// text goes there. `calls` led to the next screenshot.
    pub fn added(&self, entry: Bound<'_, PyString>, calls: &[Value]) {
        let mut state = self.shared.lock();
        if let Some(step) = state.current.take() {
            state.steps[step].entry = Some(entry.unbind());
        }
        let line = |c: &Value| format!("{} {}", c["name"].as_str().unwrap_or_default(), view::dumps(&c["arguments"]));
        let calls = calls.iter().map(line).collect::<Vec<_>>().join("\n");
        let count = state.steps.len();
        if self.shows == Shows::Page {
            // The browser agent's steps without a screenshot are its scrape
            // mode, long: the newest one stands for them all.
            state.calls.retain(|(c, _)| *c != count);
        }
        state.calls.push((count, calls));
    }

    /// Writes every text that is ready into its step's entry of the history.
    /// Gives back what is still open: the place of the first step without its
    /// text (the history's end when there is none; what comes before it stays
    /// as it is, so it can be cached and compressed), and the screenshots of
    /// those steps, oldest first, the newest `most` of them.
    pub fn place(&self, history: &Bound<'_, PyList>) -> PyResult<(usize, Vec<String>)> {
        let mut state = self.shared.lock();
        write(&mut state, history)?;
        let mut open = history.len();
        let mut pictures = Vec::new();
        for step in &state.steps {
            let Some(at) = step.entry.as_ref().and_then(|e| place_of(history, e)) else { continue };
            open = open.min(at);
            pictures.extend(step.picture.as_ref().map(|p| p.base64.clone()));
        }
        Ok((open, pictures.split_off(pictures.len().saturating_sub(self.most))))
    }
}

#[pymethods]
impl ImageToText {
    /// The run is over, however it ended: its last texts are waited for (a
    /// moment, LAST_WAIT at most) and written into `history`, the run's own
    /// list. How many were written.
    pub fn finish(&self, py: Python<'_>, history: &Bound<'_, PyList>) -> PyResult<usize> {
        let until = Instant::now() + LAST_WAIT;
        let open = |state: &State| state.steps.iter().any(|s| s.entry.is_some() && s.text.is_none());
        while Instant::now() < until {
            let waiting = py.detach(|| {
                let state = self.shared.lock();
                if !open(&state) {
                    return false;
                }
                let slept = self.shared.answered.wait_timeout(state, Duration::from_millis(100));
                open(&slept.unwrap_or_else(PoisonError::into_inner).0)
            });
            // A Ctrl+C ends the wait: the run is over as it is.
            if !waiting || py.check_signals().is_err() {
                break;
            }
        }
        write(&mut self.shared.lock(), history)
    }
}

/// Every text that is ready, into its step's entry of the history. How many.
fn write(state: &mut State, history: &Bound<'_, PyList>) -> PyResult<usize> {
    let mut written = 0;
    for step in &mut state.steps {
        let (Some(entry), Some(text)) = (&step.entry, &step.text) else { continue };
        // Not in the history any more: a step that left it (scrape mode, a compression).
        // And one with half an emoji in a call, which only Python can hold, stays without its text.
        let raw = entry.bind(history.py()).to_str().ok().filter(|_| !text.is_empty());
        if let (Some(raw), Some(at)) = (raw, place_of(history, entry)) {
            history.set_item(at, with_text(raw, text))?;
            written += 1;
        }
        step.entry = None;
    }
    Ok(written)
}

/// The run's model at the lowest thinking level it has: off where it can be
/// turned off (llm_provider/thinking.json, looked up once, when the agent
/// starts). Its calls go out at this level, whatever the run's own is. Its
/// name, and the entry: empty for a model that has no levels there, which goes
/// at the run's own.
fn lowest(py: Python<'_>, manager: &LLMManager) -> PyResult<(String, Py<PyDict>)> {
    let (provider, model) = (&manager.provider, &manager.model_short_name);
    let Some(level) = listed_levels(py, provider, model).and_then(|levels| levels.into_iter().next()) else {
        return Ok(("the run's own".into(), PyDict::new(py).unbind()));
    };
    let entry = pythonize::pythonize(py, &manager.primary_model_info)?.cast_into::<PyDict>()?;
    write_level(py, provider, model, &entry, &level)?;
    Ok((level, entry.unbind()))
}

/// The text for a screenshot that is the one before again after calls that act
/// on the page (`calls`, their names): that one's text, and in front of it that
/// they changed nothing, so the agent does not make them once more.
fn unchanged(text: &str, calls: &[String]) -> String {
    let said = format!("Nothing changed after `{}`: {UNCHANGED}. The record of that one, repeated:", calls.join("`, `"));
    match text.split_once("ImageToText:") {
        Some((place, record)) => format!("{place}ImageToText: {said} {}", record.trim_start()),
        None => format!("{said}\n{text}"),
    }
}

// ---------------------------------------------------------------------------
// The texts in the request an agent's loop makes
// ---------------------------------------------------------------------------

/// A step's assistant turn as the model gets it back: what its screenshot
/// showed stands in the turn itself, in front of its calls. `entry` is the step
/// in the history. A step without that text keeps its turn as it is.
pub fn into_turn(entry: &str, turn: &Bound<'_, PyDict>) -> PyResult<()> {
    let mut step = view::decode_step(entry);
    let seen = step.seen();
    if seen.is_empty() {
        return Ok(());
    }
    turn.set_item("content", step.text())?;
    if let Some(Value::Array(output)) = step.meta.get_mut("responses_output") {
        // GPT-6 over OpenRouter gets its turn back as it gave it, not from the content above.
        output.insert(0, json!({"role": "assistant", "content": [{"type": "output_text", "text": seen}]}));
        turn.set_item("provider_meta", pythonize::pythonize(turn.py(), &step.meta)?)?;
    }
    Ok(())
}

/// A step's text as into_turn puts it into the turn: `content` when its entry in
/// the history has no such text.
pub fn with_seen<'py>(entry: &Bound<'py, PyAny>, content: Bound<'py, PyAny>) -> Bound<'py, PyAny> {
    match entry.extract::<String>().map(|entry| view::decode_step(&entry)) {
        Ok(step) if !step.image_text.is_empty() => PyString::new(entry.py(), &step.text()).into_any(),
        _ => content,
    }
}

/// The live message's <image> line. `waiting`: how many screenshots of earlier
/// steps go out in front of the current one, because their text is not written
/// yet (place). `what` it shows: the page, or the screen.
pub fn image_line(waiting: usize, what: &str) -> String {
    match waiting {
        0 => "\n\n<image>Annotated screenshot with bounding boxes</image>".to_string(),
        n => format!(
            "\n\n<image>{} annotated screenshots with bounding boxes. The LAST one with boxes is the {what} now: act on that one. Before it, oldest first: {n} from earlier steps, still without an image description. They are only to look back at: their [id]s are out of date.</image>",
            n + 1,
        ),
    }
}

/// Prompt caching (where the provider caches up to a mark, `cached`): the newest
/// PERSISTENT turn is marked, never the live user message, never a step still
/// waiting for its screenshot's text: `cut` is where those start in `messages`.
/// It goes on a tool result. Claude over OpenRouter takes none there: it goes on
/// what the newest screenshot showed, in its assistant turn.
pub fn mark(manager: &LLMManager, messages: &Bound<'_, PyList>, cut: usize) -> PyResult<()> {
    let no_mark = if manager.claude && manager.provider == "openrouter" { "tool" } else { "assistant" };
    for i in (1..cut).rev() {
        let turn = messages.get_item(i)?;
        let role: String = turn.get_item("role")?.extract()?;
        let text = turn.get_item("content")?.extract::<String>().unwrap_or_default();
        if role != no_mark && !text.is_empty() {
            turn.set_item("content", pythonize::pythonize(messages.py(), &manager.cached(&text))?)?;
            break;
        }
    }
    Ok(())
}

/// The note that ended an earlier request of this chat (agent_conversation), as
/// fast mode sends it: how that request ended, without the notes fast mode does
/// not have. None for any other entry.
pub fn previous_run(entry: &str) -> Option<String> {
    let note: Value = serde_json::from_str(entry).ok()?;
    if !note.get("next_goal")?.as_str()?.starts_with("Previous run concluded.") || note.get("action").is_some() {
        return None;
    }
    Some(view::dumps_pretty(&json!({"previous_run": note.get("memory")?})))
}

/// One step of this agent's memory on disk (DEBUG), laid out as the browser
/// agent's conversation_<n>.txt. `sent`: the request's messages, None when
/// nothing went out.
fn keep(number: i64, about: &str, sent: Option<&[Value]>, picture: &Picture, text: &str) {
    let line = "=".repeat(60);
    let mut page = format!("=== IMAGE TO TEXT, STEP {number} ===\n{about}\n{line}\n\n");
    for message in sent.unwrap_or_default() {
        // The line with the cache mark is a list of one block, the rest plain text.
        let content = &message["content"];
        let content = content.as_str().or(content[0]["text"].as_str()).unwrap_or_default();
        page += &match message["role"].as_str().unwrap_or_default() {
            "system" => format!("=== SYSTEM PROMPT ===\n{content}\n\n{line}\n\n"),
            role => format!("--- {} ---\n{content}\n\n", role.to_uppercase()),
        };
    }
    page += &match sent {
        Some(_) => format!("[Screenshot sent with the latest user message: step_{number}.jpg]\n\n"),
        None => format!("[Nothing sent: step_{number}.jpg shows what was there before, so the last text is used again]\n\n"),
    };
    let text = if text.is_empty() { "(no answer: the call failed)" } else { text };
    page += &format!("--- ASSISTANT (response - step {number}) ---\n{text}\n");

    let dir = std::path::Path::new("debug").join("image_to_text");
    let jpeg = STANDARD.decode(&picture.base64).unwrap_or_default();
    let written = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join(format!("step_{number}.txt")), page))
        .and_then(|()| std::fs::write(dir.join(format!("step_{number}.jpg")), jpeg));
    if let Err(e) = written {
        println!("Error saving image to text, step {number}: {e}");
    }
}

/// Where a step's entry is in the history.
fn place_of(history: &Bound<'_, PyList>, entry: &Py<PyString>) -> Option<usize> {
    history.iter().position(|e| e.is(entry))
}

/// A step's entry with its text in it.
fn with_text(entry: &str, text: &str) -> String {
    match serde_json::from_str::<Value>(entry) {
        Ok(Value::Object(mut step)) => {
            step.insert(view::IMAGE_TEXT.into(), json!(text));
            view::dumps(&Value::Object(step))
        }
        _ => entry.to_string(),
    }
}
