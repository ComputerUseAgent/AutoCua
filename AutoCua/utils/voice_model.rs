//! The voice model's download: what voice mode hears with
//! (voice_to_text/service.rs) is no part of AutoCua. When it is not on this
//! computer, voice mode's robot asks for it, and the person's click is the yes
//! (ui/voice_mode/voice_model.tsx; the route is /api/voice/model in
//! ui/service.py). It comes once, from its maker's own page, Telegram's on
//! Hugging Face, and a file of it is on the disk only once it is whole and the
//! very one named here. AutoCua.agent_native.utils for Python
//! (voice_to_text/__init__.py).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::thread;

use pyo3::prelude::*;
use pyo3::types::{IntoPyDict, PyBytes, PyDict};
use ring::digest::{digest, SHA256};

use crate::voice_to_text::service::{MODEL, SILENCE};

/// Telegram's page as it was on 2 January 2027: it changes, these files do not.
const PAGE: &str =
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/cff162d1ec1a8cd3bd18ad1ac893c5718f9a4f98/models";

/// Its two files, packed there as .gz: their bytes and their SHA-256.
const FILES: [(&str, usize, &str); 2] = [
    (MODEL, 33_400_935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),
    (SILENCE, 1_936_861, "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"),
];

/// How it stands, a dict for the page: is it here, is it on its way, how many
/// bytes came of how many, and why the last try failed.
#[derive(Clone, IntoPyObject)]
struct Model {
    here: bool,
    loading: bool,
    got: usize,
    size: usize,
    trouble: String,
}

static NOW: Mutex<Model> = Mutex::new(Model {
    here: false,
    loading: false,
    got: 0,
    size: FILES[0].1 + FILES[1].1,
    trouble: String::new(),
});

fn now() -> MutexGuard<'static, Model> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// How the voice model in `folder` stands. `fetch` downloads it, on a thread of
/// its own, unless it is here or on its way.
#[pyfunction]
fn voice_model(folder: PathBuf, fetch: bool) -> Model {
    let mut model = now();
    model.here = FILES.iter().all(|(name, ..)| folder.join(name).is_file());
    if fetch && !model.here && !model.loading {
        (model.loading, model.got, model.trouble) = (true, 0, String::new());
        thread::spawn(move || {
            let end = Python::attach(|py| bring(py, &folder));
            let mut model = now();
            model.loading = false;
            model.trouble = end.err().unwrap_or_default();
        });
    }
    model.clone()
}

/// Both files into `folder`, one after the other. One that is there stays.
fn bring(py: Python<'_>, folder: &Path) -> Result<(), String> {
    let mut before = 0;
    for (name, size, sha) in FILES {
        if !folder.join(name).is_file() {
            let packed = download(py, &format!("{PAGE}/{name}.gz"), size, before).map_err(|e| why(py, &e))?;
            let sum = py.detach(|| digest(&SHA256, &packed));
            if sum.as_ref().iter().map(|byte| format!("{byte:02x}")).collect::<String>() != sha {
                return Err("What came is not the right file.".to_string());
            }
            unpack(py, &packed, folder, name).map_err(|e| format!("It cannot be saved: {}.", e.value(py)))?;
        }
        before += size;
        now().got = before;
    }
    Ok(())
}

/// The file at `url` as it comes, never more than `size` bytes and a piece:
/// `before` and what is here of it is how far the whole is.
fn download(py: Python<'_>, url: &str, size: usize, before: usize) -> PyResult<Vec<u8>> {
    let requests = py.import("requests")?;
    let ask = PyDict::new(py);
    ask.set_item("stream", true)?;
    ask.set_item("timeout", (15, 30))?;      // to connect, and for each piece (seconds)
    ask.set_item("headers", [("User-Agent", "AutoCua")].into_py_dict(py)?)?;
    let get = |session: Bound<'_, PyAny>| -> PyResult<Vec<u8>> {
        let answer = session.call_method("get", (url,), Some(&ask))?;
        answer.call_method0("raise_for_status")?;
        let mut packed = Vec::with_capacity(size);
        for piece in answer.call_method1("iter_content", (1 << 17,))?.try_iter()? {
            packed.extend_from_slice(piece?.cast::<PyBytes>()?.as_bytes());
            now().got = before + packed.len().min(size);
            if packed.len() > size {
                break;
            }
        }
        Ok(packed)
    };
    match get(requests.call_method0("Session")?) {
        // An antivirus or a company's proxy signs with a certificate that only
        // the system knows.
        Err(e) if e.matches(py, requests.getattr("exceptions")?.getattr("SSLError")?)? => {
            get(py.import("AutoCua.utils.electron")?.call_method0("_os_store_session")?)
        }
        got => got,
    }
}

/// Why nothing came, in words for the person.
fn why(py: Python<'_>, e: &PyErr) -> String {
    let status = e.value(py).getattr("response").and_then(|answer| answer.getattr("status_code"));
    match status {
        Ok(status) => format!("The server answers with an error ({status})."),
        Err(_) => "No connection.".to_string(),
    }
}

/// Unpacks a file and puts it into `folder`, whole or not at all: under another
/// name first, its own at the end.
fn unpack(py: Python<'_>, packed: &[u8], folder: &Path, name: &str) -> PyResult<()> {
    let file = py.import("gzip")?.call_method1("decompress", (PyBytes::new(py, packed),))?;
    let bytes = file.cast::<PyBytes>()?.as_bytes();
    let new = folder.join(format!(".{name}.{}", std::process::id()));
    py.detach(|| {
        fs::create_dir_all(folder)?;
        fs::write(&new, bytes).and_then(|()| fs::rename(&new, folder.join(name))).inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
    })?;
    Ok(())
}

/// Fills AutoCua.agent_native.utils.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(voice_model, m)?)
}
