"""Voice to text: what voice mode (ui/voice_mode) hears, as English words, on
this computer. Everything that runs the model is in this folder: service.rs,
and the recognizer it calls, TinyASR (tinyasr/, Telegram's, Apache-2.0). The
model itself is in AutoCua_data/voice_model, downloaded once, after the
person's click (voice_model, AutoCua/utils/voice_model.rs).

It is Rust, its part of the one Rust extension,
AutoCua.agent_native.voice_to_text (the crate is AutoCua/Cargo.toml). This
__init__ is the loader, like AutoCua/ai_browser/__init__.py: a checkout builds
or refreshes the extension with cargo (AutoCua/utils/rust.py).
"""

from AutoCua.utils.rust import ensure_built

ensure_built()

from AutoCua.agent_native.utils import voice_model  # noqa: E402
from AutoCua.agent_native.voice_to_text import hear, stop  # noqa: E402

__all__ = ["hear", "stop", "voice_model"]
