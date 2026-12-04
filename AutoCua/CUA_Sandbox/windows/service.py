"""AutoCua SB on Windows: the second desktop the computer-use agent works on
when the chat box's picker says AutoCua SB (ui/chat_input/sb_toggle.js).

This file only makes the sandbox and keeps it. The second desktop is kept by
the app itself: Win_CUA.rs beside this file is a part of the app's Rust module
(AutoCua.agent_native.cua_sandbox). This file starts it once, starts a program
on it (`launch`), gives its picture (`shot`) and passes an order on to it
(`ask`). No program is built or started for it: until 2026-11-27 one was,
Win_CUA.exe in the temp folder, and an antivirus took it for a threat. The
desktop is made on the first AutoCua SB run and lives as long as this app:
when the app ends, Windows ends every app on the second desktop with it. Stop
stops the agent, not the sandbox.

What a tool does on the second desktop is not here. The tools of the Windows
controller hold that, under their check for AutoCua SB (windows/controller:
service.py, hotkey/service.py, tool/open_app.py). What their orders do there
is windows/controller/tool/sandbox_tools.rs, which Win_CUA.rs takes in when
the module is built, and the scan is the Windows scanner's (SandboxScanner in
windows/tree/element.py).
"""
import json
import threading

from PIL import Image

try:
    # The extension is already loaded and fresh: the app built and imported it
    # at its start (computer/__init__.py).
    from ...agent_native import cua_sandbox as _desktop
    _desktop.order   # the line a tool's order goes over: a build from before 2026-12-04 has none
except (ImportError, AttributeError) as _error:
    # The extension is loaded but was built before this code: it has no
    # cua_sandbox part, or an older one. An app that was open during an update
    # keeps the one it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: its "
        "'cua_sandbox' part (AutoCua SB's second desktop) is missing or older. "
        "Close every AutoCua window and start again.") from _error


class SandboxError(RuntimeError):
    """AutoCua SB could not do what was asked; the words say why."""


def _ask(function, *args):
    """One call to the second desktop (cua_sandbox in Win_CUA.rs), its failure in AutoCua SB's own error."""
    try:
        return function(*args)
    except RuntimeError as e:
        raise SandboxError(str(e)) from None


class Sandbox:
    """The second desktop: its start, the programs on it, its picture, and the
    line an order goes over. Made on first use, and asked one thing at a time."""

    def __init__(self):
        self.screen = _ask(_desktop.start)   # where its picture sits on the screen: x0, y0, width, height

    def alive(self):
        return _desktop.running()

    def ask(self, order):
        """Pass one order on to the second desktop's thread and give its
        answer, as text: SandboxError with the reason when it could not be
        done. The orders themselves are the controller tools' (typed text, a
        key, the scan: `Tools::order` in windows/controller/tool/
        sandbox_tools.rs): this file only carries them."""
        return _ask(_desktop.order, order)

    def shot(self):
        """Its picture, as an RGB image."""
        size = (self.screen["width"], self.screen["height"])
        return Image.frombytes("RGB", size, _ask(_desktop.shot), "raw", "BGRX")

    def launch(self, command):
        """Start a command line there: {"pid", "window", "exited"} (device_open in Win_CUA.rs)."""
        return json.loads(_ask(_desktop.launch, command))


_one = None
_one_lock = threading.Lock()


def sandbox():
    """This app's sandbox, started on first use, and again if it ended."""
    global _one
    with _one_lock:
        if _one is None or not _one.alive():
            _one = Sandbox()
        return _one


def stop():
    """End every app on the second desktop and let it go. The app never calls
    this: its sandbox lives until the app itself ends. test.py beside this
    file does, when its window closes."""
    global _one
    with _one_lock:
        _one = None
        _desktop.stop()
