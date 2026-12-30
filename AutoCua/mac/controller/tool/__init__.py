# This file makes tool a Python package
from AutoCua.universal_tool.shell.service import ShellService
# shell.rs, drag.rs, screenshot.rs and switch_app.rs are Rust, in the extension the shell tool's loader above has built.
from AutoCua.agent_native.mac.controller.tool.shell import AgentScreenShell, answer_permission_questions
from AutoCua.agent_native.mac.controller.tool.drag import agent_screen_drag
from AutoCua.agent_native.mac.controller.tool.screenshot import ScreenshotService
from AutoCua.agent_native.mac.controller.tool.switch_app import switch_app

__all__ = ['ShellService', 'AgentScreenShell', 'ScreenshotService', 'agent_screen_drag', 'answer_permission_questions',
           'switch_app']

# ios_agent.rs is Rust too, in place of ios_agent.py (its child process is
# ios_agent_child.py, which only starts ios_agent_child.rs). ios_agent.py was
# imported on its first use (`from .tool import ios_agent`) and never before:
# the app's close hook stops its runs only when it is in sys.modules. So it is
# loaded the same way, on that first use, by __getattr__ below. What
# ios_agent.py did when it was imported is done at that moment and in the same
# order: the Rust module goes in sys.modules under its old dotted name,
# AutoCua.mac.controller.tool.ios_agent, its import lines bind their names on
# it, then the Rust runs the rest of its lines (the constants, IOSAgentError,
# the link and run lists, stop_all and its atexit.register, the functions and
# PhoneLink), and it becomes an attribute of this package.

import sys as _sys
import threading as _threading

# One load at a time, as the import system ran one import of a .py at a time.
_ios_agent_lock = _threading.RLock()


def _bind_ios_agent(_module):
    """What ios_agent.py's lines did: its import lines bound on the module,
    then everything it made, made by the Rust in the same order."""
    import atexit
    import json
    import os
    import shutil
    import socket
    import subprocess
    import sys
    import threading
    import time
    import urllib.request
    import uuid
    from pathlib import Path

    from AutoCua import data_root, IS_COMPILED
    from AutoCua.universal_tool.browser_agent.service import _PROVIDER_ENV_KEY
    for name, value in list(locals().items()):
        if name != "_module":
            setattr(_module, name, value)
    _module._build()
    del _module._build


def __getattr__(name):
    if name != "ios_agent":
        raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
    key = f"{__name__}.ios_agent"
    with _ios_agent_lock:
        module = _sys.modules.get(key)
        if module is None:
            try:
                from AutoCua.agent_native.mac.controller.tool import ios_agent as module
            except ImportError as error:
                # The extension is loaded but has no ios_agent: it was built
                # before this code. An app that was open during an update
                # keeps the one it loaded when it started.
                raise ImportError(
                    "AutoCua/agent_native is an older build than this code: it has no "
                    "'mac.controller.tool.ios_agent' part (the ios_agent sub-agent tool). "
                    "Close every AutoCua window and start again.") from error
            # As the import system did: the name is in sys.modules while its
            # lines run, and a failure leaves it out.
            _sys.modules[key] = module
            try:
                _bind_ios_agent(module)
            except BaseException:
                _sys.modules.pop(key, None)
                raise
        globals()["ios_agent"] = module
    return module
