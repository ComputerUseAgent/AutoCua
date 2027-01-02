//! Voice to text: the microphone's sound in, the English words out, while the
//! person still speaks. Voice mode (ui/voice_mode) sends the sound piece by
//! piece; the routes are /api/voice/hear and /api/voice/stop
//! (ui/service.py). Everything happens on this computer, and no sound is kept.
//! The recognizer is TinyASR, Telegram's (tinyasr/); its model is in
//! AutoCua_data/voice_model. AutoCua.agent_native.voice_to_text for Python
//! (voice_to_text/__init__.py).
//!
//! One voice at a time, heard on a thread of its own (listen), which owns the
//! model: loaded with the first sound (0.1 s), gone with the last.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use tinyasr::{Event, Models, Options, Session};

/// The recognizer, and what tells it speech from silence: the model's files,
/// which utils/voice_model.rs downloads.
pub const MODEL: &str = "en-ru-uk.tzf";
pub const SILENCE: &str = "silero_vad.onnx";

/// A page that went away without a word (a reload) gives the model back after this.
const GONE: Duration = Duration::from_secs(20);

/// A word that nothing changed for this long stands, in samples (0.4 s): the
/// recognizer looks again every 0.32 s.
const STANDS: usize = 6400;

/// What was heard: `said`, the words that are final since the answer before,
/// and `live`, the words after them.
struct Heard {
    said: String,
    live: String,
}

/// The recognizer's last look at the sentence that is being spoken: its words,
/// how many of them are sure, and when it was (in samples). The newest word is
/// often only half spoken, and another one at the next look: it is sure, and
/// shown, once two looks agree on it. Shown at once, every second word would
/// come wrong first.
#[derive(Default)]
struct Look {
    words: Vec<String>,
    sure: usize,
    at: usize,
}

/// The voice that is heard now: whose it is (the page's own number for it),
/// its sound on the way in, the words on the way back, and who hears it.
struct Voice {
    id: String,
    sound: Sender<Vec<f32>>,
    words: Receiver<Result<Heard, String>>,
    ear: JoinHandle<()>,
}

static VOICE: Mutex<Option<Voice>> = Mutex::new(None);

/// The next piece of voice `id`'s sound (16 kHz, one channel, 16 bit), and
/// what is heard by now: (said, live). `folder`: where the model is. The first
/// piece of a new voice ends the one before.
#[pyfunction]
fn hear(py: Python<'_>, id: String, folder: PathBuf, sound: &[u8]) -> PyResult<(String, String)> {
    let sound: Vec<f32> =
        sound.chunks_exact(2).map(|two| f32::from(i16::from_le_bytes([two[0], two[1]])) / 32768.0).collect();
    let heard = py.detach(|| -> Result<Heard, String> {
        let mut now = VOICE.lock().unwrap_or_else(|e| e.into_inner());
        let voice = match now.take() {
            Some(voice) if voice.id == id && !voice.ear.is_finished() => voice,
            _ => start(id, folder),
        };
        let _ = voice.sound.send(sound);
        let heard = voice.words.recv().unwrap_or_else(|_| Err("The voice model stopped.".to_string()))?;
        *now = Some(voice);
        Ok(heard)
    });
    heard.map(|heard| (heard.said, heard.live)).map_err(PyRuntimeError::new_err)
}

/// Voice `id` is over: its model goes.
#[pyfunction]
fn stop(py: Python<'_>, id: String) {
    py.detach(|| {
        let mut now = VOICE.lock().unwrap_or_else(|e| e.into_inner());
        if now.as_ref().is_some_and(|voice| voice.id == id) {
            *now = None;
        }
    });
}

/// A new voice, and the thread that hears it.
fn start(id: String, folder: PathBuf) -> Voice {
    let (sound, pieces) = channel();
    let (answers, words) = channel();
    let ear = thread::spawn(move || {
        if let Err(why) = listen(&folder, &pieces, &answers) {
            let _ = answers.send(Err(why));
        }
    });
    Voice { id, sound, words, ear }
}

/// Hears one voice from its first piece to its last, an answer for each.
fn listen(folder: &Path, pieces: &Receiver<Vec<f32>>, answers: &Sender<Result<Heard, String>>) -> Result<(), String> {
    let files = [folder.join(MODEL), folder.join(SILENCE)];
    if !files.iter().all(|file| file.is_file()) {
        return Err("The voice model is missing.".to_string());
    }
    let mut models = Models::load_file(&files[0], &files[1]).map_err(|why| format!("The voice model does not load: {why}."))?;
    models.set_threads(2);      // a look takes two thirds of the time; more threads only keep the processor busy
    let mut session = Session::new(&models, "en", Options::default())?;
    let (mut look, mut now) = (Look::default(), 0);
    while let Ok(piece) = pieces.recv_timeout(GONE) {
        now += piece.len();
        let mut said = Vec::new();
        for event in session.push(&piece) {
            match event {
                Event::Commit(words) => {
                    let gone = words.len().min(look.words.len());
                    look.words.drain(..gone);
                    look.sure = look.sure.saturating_sub(gone);
                    said.extend(words.into_iter().map(|word| word.text));
                }
                Event::Partial { open, tail } => {
                    let words: Vec<String> = open.into_iter().chain(tail).map(|word| word.text).collect();
                    let sure = words.iter().zip(&look.words).take_while(|(new, old)| letters(new).eq(letters(old))).count();
                    look = Look { words, sure, at: now };
                }
                _ => {}
            }
        }
        if now - look.at >= STANDS {
            look.sure = look.words.len();
        }
        // Each look ends in a full stop, also in the middle of a sentence.
        let live = look.words[..look.sure].join(" ").trim_end_matches(['.', '\u{2026}', ',', '?', '!']).to_string();
        if answers.send(Ok(Heard { said: said.join(" "), live })).is_err() {
            break;
        }
    }
    Ok(())
}

/// A word without its marks and capitals.
fn letters(word: &str) -> impl Iterator<Item = char> + '_ {
    word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase)
}

/// Fills AutoCua.agent_native.voice_to_text.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(hear, m)?)?;
    m.add_function(wrap_pyfunction!(stop, m)?)
}
