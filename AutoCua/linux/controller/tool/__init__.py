# This file makes tool a Python package
from AutoCua.universal_tool.shell.service import ShellService
# shell.rs, screenshot.rs, switch_app.rs and mouse_keyboard.rs are Rust, in the extension the shell tool's loader above has built.
from AutoCua.agent_native.linux.controller.tool.shell import AgentScreenShell
from AutoCua.agent_native.linux.controller.tool.screenshot import ScreenshotService
from AutoCua.agent_native.linux.controller.tool.switch_app import switch_app
from AutoCua.agent_native.linux.controller.tool import mouse_keyboard

__all__ = ['ShellService', 'AgentScreenShell', 'ScreenshotService', 'switch_app', 'mouse_keyboard']

# mouse_keyboard.rs is in sys.modules under this folder's name too, so its
# users import from it as from a Python file here
# (`from .tool.mouse_keyboard import get_input`), and this loader runs first.
import sys as _sys
_sys.modules[f"{__name__}.mouse_keyboard"] = mouse_keyboard
