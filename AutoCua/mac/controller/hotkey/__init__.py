"""The hotkey tool's keyboard shortcuts on the Mac, sent through pynput.

The service is Rust (service.rs, in place of service.py), in the mac part of
the one Rust extension, AutoCua.agent_native (the crate is
AutoCua/Cargo.toml, and AutoCua/utils/rust.py builds it).

This __init__ is the loader, like AutoCua/mac/controller/scratchpad/__init__.py.
The Rust module is put in sys.modules under its old dotted name,
AutoCua.mac.controller.hotkey.service, and set as an attribute here, so
every import of that name keeps working unchanged. What service.py did when
it was imported is done here, at that same moment: its import lines bind
their names on the module (the Rust reads them from there each time), then
the Rust makes the rest in service.py's order (its logger, _keyboard,
_get_keyboard, _SPECIAL_KEYS, _MODIFIER_NAMES, _resolve_key and the class).
Loading the extension imports nothing of pynput.
"""

import sys as _sys

from AutoCua.utils.rust import ensure_built as _ensure_built

# A checkout builds or refreshes the extension with cargo. A pip wheel ships
# it prebuilt (no Cargo.toml in it), so cargo is never touched from a wheel.
_ensure_built()

try:
    from AutoCua.agent_native import mac as _native  # noqa: E402
    service = _native.controller.hotkey.service
except (ImportError, AttributeError) as _error:
    if "AutoCua.agent_native" not in _sys.modules:
        raise
    # The extension is loaded but has no hotkey part: it was built before
    # this code. An app that was open during an update keeps the one it
    # loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: it has no "
        "'mac.controller.hotkey' part (the Mac agent's keyboard shortcuts). "
        "Close every AutoCua window and start again.") from _error


def _bind():
    """What service.py's lines did: each import bound on the module, then
    everything it made, made by the Rust in the same order."""
    import logging
    import time
    from pynput.keyboard import Controller, Key, KeyCode
    for name, value in list(locals().items()):
        setattr(service, name, value)
    service._build()
    del service._build


# A name already in sys.modules (a reload of this package) is left as it is:
# nothing is run again, as the import system did not run the .py again. A
# failure leaves it out of sys.modules, as a failed import of the .py did.
if __name__ + ".service" not in _sys.modules:
    _sys.modules[__name__ + ".service"] = service
    try:
        _bind()
    except BaseException:
        _sys.modules.pop(__name__ + ".service", None)
        raise
del _bind

from .service import HotkeyService  # noqa: E402

__all__ = ['HotkeyService']
