"""The desktop app — the Flask server, every HTTP route, the agent run, the
window.* push callbacks, the provider/api-key/settings/path helpers, and (at
the end of this file) the order-sensitive process bootstrap plus the window
(the Chromium desktop shell in AutoCua/desktop when it is installed, else
pywebview's) and main(). It used to be split across app.py and this file;
app.py is gone and autocua.py is the only entry point:

    UI = True   in autocua.py  ->  AutoCua.ui.service.main()   (this file)
    UI = False  in autocua.py  ->  run_agent(...) in the terminal

This module is imported ONLY for UI mode, so its import-time bootstrap
(stdio fixup, banner-mode stdio, the compiled build's embedded open() patch)
never touches a terminal run. The controller/telegram modules
that did `from app import debug_log, IS_COMPILED, app_data_dir` take their
try/except fallbacks now. For binary builds, point Nuitka at autocua.py (or at
this file); Nuitka follows imports."""

import io
import os
import re
import sys
import json
import uuid
import secrets
import atexit
import logging
import signal
import platform
import importlib
import importlib.util
import threading
from AutoCua.utils.errors import error_text
import queue
import time
import shutil
import subprocess
import tempfile
import traceback
from datetime import datetime
from pathlib import Path

# The app runs as `python -m AutoCua.ui.service` (the desktop shell's backend,
# relaunch_app), which makes this module __main__. A module that then does
# `from AutoCua.ui import service` (the Telegram bot, to start a run) would
# get a SECOND copy of this file, with its own webview_window = None: the
# run would go, and be saved, but the page would never hear of it. One
# module, under both names.
if __name__ == "__main__":
    sys.modules.setdefault("AutoCua.ui.service", sys.modules[__name__])

from flask import Flask, jsonify, send_from_directory
if platform.system() == "Linux":
    # pywebview's GTK backend runs `import gi` at import time, and gi is a
    # system package a venv cannot see. The Linux scanner puts it on sys.path
    # the moment it is imported (element._add_system_gi_to_path), and the GUI
    # needs the scanner anyway — so import it first and webview finds gi.
    importlib.import_module("AutoCua.linux.tree.element")
import webview

# Where the user's data lives (AutoCua_data/, outside the install folder).
from AutoCua import read_env, set_env, skills_dir, skills_platform, data_root, default_skills
from AutoCua import APP_PORT, ENV_APP_PORT
from AutoCua import data_extraction


class _LazyConversation:
    """The resumable chat memory (AutoCua/agent_conversation), loaded on first
    use. It is Rust, part of agent_native, and importing it loads the
    extension: the process the person started only builds that, never loads
    it (_prepare_native says why), and it imports this module. Every
    conversation.<name> call works as it did on the module's own object."""

    def __getattr__(self, name):
        from AutoCua.agent_conversation.service import conversation as real
        return getattr(real, name)


conversation = _LazyConversation()
# MemoryTracker (memory_compression, Rust too) is imported where a run makes
# one, for the same reason.


# Markdown -> HTML for everything the agent writes to the user (scratchpad
# notes, done/exit summaries). The single place that formatting happens.
from AutoCua.ui.markdown import render as md_render, render_inline as md_render_inline, render_notes as md_render_notes
# The desktop look while a run is live: lavender cursor + breathing edge glow on
# Windows, the glow alone on macOS. Paired to the start/finally of every agent
# run below; a no-op on Linux.
from AutoCua.utils import agent_glow
# Every Computer use run is recorded (the main screen) into
# AutoCua_data/recordings, on every machine run_recorder.supported() says can;
# when it ends the video is compressed and shown in the screen box. Browser and
# iOS runs are not: their screen box goes once the task is done.
from AutoCua.utils import run_recorder
from AutoCua.utils import video_compress
# Electron for the Chromium desktop shell when no `npm install` put one in
# AutoCua/desktop (every pip install): fetched once the person says yes.
from AutoCua.utils import electron

# This file lives at <repo>/AutoCua/ui/service.py. Anchor everything
# off these.
_THIS_DIR = Path(__file__).resolve().parent     # <repo>/AutoCua/ui
_REPO_ROOT = _THIS_DIR.parent.parent             # <repo>

# =============================================================================
# Platform detection
# =============================================================================
# PLATFORM_PKG is the AutoCua sub-package with the platform-specific code.
IS_MAC = platform.system() == "Darwin"
IS_WINDOWS = platform.system() == "Windows"
IS_LINUX = platform.system() == "Linux"

if IS_MAC:
    PLATFORM_PKG = "mac"
elif IS_WINDOWS:
    PLATFORM_PKG = "windows"
elif IS_LINUX:
    PLATFORM_PKG = "linux"
else:
    raise RuntimeError(f"Unsupported OS: {platform.system()}")

# =============================================================================
# Build / process flags + debug logging (compiled binary only)
# =============================================================================
IS_COMPILED = getattr(sys, 'frozen', False) or '__compiled__' in dir()
# Any re-exec of AutoCua.exe that must NOT clobber the parent's debug log / wipe
# the parent's scratchpad (--banner-mode, and the side panel's task: --panel-task).
IS_SECONDARY_PROCESS = "--banner-mode" in sys.argv or "--panel-task" in sys.argv
# Started by the Chromium desktop shell (AutoCua/desktop/main.js): this
# process is the backend only, and the window belongs to the shell (see
# DesktopWindow).
IS_DESKTOP_SHELL = "--desktop" in sys.argv

# Unique id for this build (gates the once-per-build macOS TCC repair). Absent in dev.
try:
    from _build_stamp import BUILD_STAMP
except Exception:
    BUILD_STAMP = "unknown"

# Bundle id of the packaged macOS app — used to target `tccutil reset`.
# Must match the bundle id stamped by the packaging step.
MACOS_BUNDLE_ID = "com.ashishyadav.AutoCua"


def app_data_dir() -> Path:
    """Root for cli_agent_result/ + settings/chats in the
    binary build. Compiled: ~/Library/Application Support/AutoCua (macOS) /
    %LOCALAPPDATA%/AutoCua (Windows). Dev: the repo root (where app.py lives)."""
    if IS_COMPILED:
        if sys.platform == "darwin":
            base = Path.home() / "Library" / "Application Support" / "AutoCua"
        elif sys.platform.startswith("win"):
            local = os.environ.get("LOCALAPPDATA")
            base = Path(local) / "AutoCua" if local else Path.home() / "AppData" / "Local" / "AutoCua"
        else:
            base = Path.home() / ".local" / "share" / "AutoCua"
    else:
        base = _REPO_ROOT
    base.mkdir(parents=True, exist_ok=True)
    return base


def get_log_path():
    """Get path for debug log file (only used in compiled mode)"""
    return os.path.join(os.path.dirname(sys.executable), "AutoCua_debug.log")

DEBUG_LOG_PATH = get_log_path() if IS_COMPILED else None


def debug_log(message, level="INFO"):
    """Write debug message to log file (only in compiled mode)"""
    if not IS_COMPILED or not DEBUG_LOG_PATH:
        return
    try:
        timestamp = datetime.now().strftime("%Y-%m-%d %H:%M:%S.%f")[:-3]
        log_line = f"[{timestamp}] [{level}] {message}\n"
        with open(DEBUG_LOG_PATH, 'a', encoding='utf-8') as f:
            f.write(log_line)
    except:
        pass


def debug_exception(context):
    """Log full exception traceback (only in compiled mode)"""
    if not IS_COMPILED:
        return
    debug_log(f"EXCEPTION in {context}:", "ERROR")
    debug_log(traceback.format_exc(), "ERROR")

# Initialize the log file on import (compiled mode, not in any secondary
# subprocess — those would clobber the parent's log on every spawn).
if IS_COMPILED and not IS_SECONDARY_PROCESS and DEBUG_LOG_PATH:
    try:
        with open(DEBUG_LOG_PATH, 'w', encoding='utf-8') as f:
            f.write(f"=== AutoCua Debug Log - Started {datetime.now()} ===\n")
            f.write(f"Python: {sys.version}\n")
            f.write(f"Platform: {platform.system()} ({PLATFORM_PKG})\n")
            f.write(f"Executable: {sys.executable}\n")
            f.write("=" * 60 + "\n\n")
    except:
        pass


# =============================================================================
# Embedded resource loader (Nuitka compiled binary)
# =============================================================================
def setup_embedded_resources():
    """Patch builtins.open so file reads resolve embedded resources (compiled
    binary only). Called EARLY from app.py's bootstrap, before any runtime file
    read. Returns True if the patch was installed."""
    import builtins
    import base64

    try:
        from _embedded_resources import RESOURCES  # type: ignore - generated by the binary build script
    except ImportError:
        return False

    _original_open = builtins.open

    def _patched_open(file, mode='r', *args, **kwargs):
        file_str = str(file).replace('\\', '/')

        for res_path, encoded_data in RESOURCES.items():
            if file_str.endswith(res_path) or res_path in file_str:
                file_parts = file_str.split('/')
                res_parts = res_path.split('/')

                if len(file_parts) >= 2 and len(res_parts) >= 2:
                    if file_parts[-1] == res_parts[-1] and file_parts[-2] == res_parts[-2]:
                        pass
                    elif file_str.endswith(res_path):
                        pass
                    else:
                        continue
                elif file_parts[-1] != res_parts[-1]:
                    continue

                content = base64.b64decode(encoded_data)

                if 'b' in mode:
                    return io.BytesIO(content)
                else:
                    encoding = kwargs.get('encoding', 'utf-8')
                    return io.StringIO(content.decode(encoding))

        return _original_open(file, mode, *args, **kwargs)

    builtins.open = _patched_open
    return True


# =============================================================================
# Flask app initialization
# =============================================================================
def get_ui_path():
    """Get correct UI path for dev mode (returns None in compiled mode).
    This file lives IN ui/, so the static folder is its own directory."""
    if IS_COMPILED:
        return None
    return str(_THIS_DIR)

ui_path = get_ui_path()
if ui_path:
    app = Flask(__name__, static_folder=ui_path, static_url_path='')
else:
    app = Flask(__name__)

# Suppress default Flask logging
logging.getLogger('werkzeug').setLevel(logging.ERROR)


@app.before_request
def _block_source_files():
    """ui/ is both the static-served folder AND where this service.py lives.
    Flask's static route (static_url_path='') would otherwise serve our own
    source — block any .py/.pyc/__pycache__ path before routing."""
    from flask import request
    p = request.path.lower()
    if p.endswith(('.py', '.pyc', '.pyo')) or '__pycache__' in p:
        return "Not found", 404


# The port this run serves on: AutoCua's own (APP_PORT), unless another
# program holds it (start_server). The allow-list below follows it.
_app_port = APP_PORT
_LOCAL_HOSTS = (f'127.0.0.1:{APP_PORT}', f'localhost:{APP_PORT}')
_LOCAL_ORIGINS = (f'http://127.0.0.1:{APP_PORT}', f'http://localhost:{APP_PORT}')

# This run's secret. Every /api/ call must carry it, so another program or
# another account on this machine can't drive the app through its port. Made
# fresh each start and kept in memory only. The window gets it once, in its
# start URL (_start_url): the answer sets it as a cookie that the page sends
# with every /api/ call (its videos too). The desktop shell's own event stream
# sends it as a header (AutoCua/desktop/main.js).
# The desktop shell (AutoCua/desktop/main.js) makes it and hands it over in
# AUTOCUA_API_TOKEN, taken out of the environment here so nothing started
# from this process inherits it; without the shell this process makes it.
_API_TOKEN = os.environ.pop("AUTOCUA_API_TOKEN", "") or secrets.token_urlsafe(32)
_TOKEN_COOKIE = 'autocua_token'
_TOKEN_HEADER = 'X-AutoCua-Token'


def _use_port(port):
    """Serve this run on `port`: the host/origin allow-list follows it, and
    every process started from here on (the banners) inherits it."""
    global _app_port, _LOCAL_HOSTS, _LOCAL_ORIGINS
    _app_port = port
    _LOCAL_HOSTS = (f'127.0.0.1:{port}', f'localhost:{port}')
    _LOCAL_ORIGINS = (f'http://127.0.0.1:{port}', f'http://localhost:{port}')
    os.environ[ENV_APP_PORT] = str(port)


def _start_url(start_path):
    """Where the window opens: the app at start_path, with this run's token
    for the server to hand over as a cookie."""
    return f'http://127.0.0.1:{_app_port}{start_path}?token={_API_TOKEN}'


def _token_ok(value):
    """Whether value is this run's token (compared in constant time)."""
    return bool(value) and secrets.compare_digest(value.encode(), _API_TOKEN.encode())


@app.before_request
def _block_foreign_requests():
    """The server is only for this machine's own app window. Refuse any other
    Host (a DNS-rebinding page), any /api/ call made from another web origin
    (some other site's page POSTing to the app's port), and any /api/ call
    without this run's token (another program or another account on this
    machine; they send no Origin). The UI's own files stay open: they hold
    nothing private, and the startup probe and the remote-connection banners
    load them without the token."""
    from flask import request, redirect
    if request.host.lower() not in _LOCAL_HOSTS:
        return "Forbidden", 403
    api = request.path.startswith('/api/')
    origin = request.headers.get('Origin')
    if origin is not None and api and origin.lower() not in _LOCAL_ORIGINS:
        return "Forbidden", 403
    if api and not (_token_ok(request.cookies.get(_TOKEN_COOKIE))
                    or _token_ok(request.headers.get(_TOKEN_HEADER))):
        return "Forbidden", 403
    if not api and _token_ok(request.args.get('token')):
        # The window's first load: the token becomes its cookie, and the
        # window goes on to the clean URL, so the token leaves its address.
        # A path on this host, one leading slash (as Werkzeug builds request.path).
        response = redirect('/' + request.path.lstrip('/'))
        response.set_cookie(_TOKEN_COOKIE, _API_TOKEN, path='/api',
                            httponly=True, samesite='Strict')
        return response


# =============================================================================
# Path / startup helpers
# =============================================================================
def get_AutoCua_path():
    """Get path to the AutoCua package root"""
    if IS_COMPILED:
        return Path(sys.executable).parent / "AutoCua"
    return _REPO_ROOT / "AutoCua"


def get_platform_path(pkg=None):
    """Get path to the active AutoCua/<platform>/ directory.
    pkg overrides the host default for mode-routed runs (e.g. "ios")."""
    return get_AutoCua_path() / (pkg or PLATFORM_PKG)


# run_pkg -> the per-chat mode marker saved with the session. One map, because
# the stamp and the lock message have to agree: a chat stamped 'computer' can
# only ever be reopened as Computer use, so stamping a browser run wrong locks it
# out of Browser permanently. "coder" is not here — that axis is its own marker,
# set by run_coder_task, and shares the desktop pkg.
_PKG_MODE = {'ios': 'mobile', 'android': 'mobile', 'browser': 'browser'}
_MODE_LABEL = {'mobile': 'Mobile use', 'browser': 'Browser', 'computer': 'Computer use'}


def agent_mode_for(pkg):
    """The mode marker a run on `pkg` is saved under."""
    return _PKG_MODE.get(pkg, 'computer')


def mode_label_for(pkg):
    """How a chat locked to `pkg` is named back to the user."""
    return _MODE_LABEL[agent_mode_for(pkg)]


def clean_scratchpad():
    """Clear contents of <platform>/scratchpad/ and sandbox_workspace/ on startup"""
    try:
        scratchpad_dir = get_platform_path() / "scratchpad"
        if scratchpad_dir.exists():
            for item in scratchpad_dir.iterdir():
                if item.is_dir():
                    shutil.rmtree(item)
                else:
                    item.unlink()
        else:
            scratchpad_dir.mkdir(parents=True, exist_ok=True)

        # Clean sandbox_workspace on Desktop
        sandbox_dir = Path.home() / "Desktop" / "sandbox_workspace"
        if sandbox_dir.exists():
            for item in sandbox_dir.iterdir():
                if item.is_dir():
                    shutil.rmtree(item)
                else:
                    item.unlink()

        # Coder conversation channel files leak only on an app crash (the
        # run's finally deletes them); durable memory lives in agent_conversation,
        # so sweeping the whole folder at startup is always safe.
        shell_hist = app_data_dir() / "cli_shell_history"
        if shell_hist.exists():
            shutil.rmtree(shell_hist, ignore_errors=True)
    except Exception:
        debug_exception("clean_scratchpad")


def _reset_todo_file(pkg=None):
    """Delete <platform>/scratchpad/todo/todo.md so a new agent run starts
    with an empty top-right todo card."""
    try:
        todo_file = get_platform_path(pkg) / "scratchpad" / "todo" / "todo.md"
        if todo_file.exists():
            todo_file.unlink()
    except Exception:
        debug_exception("_reset_todo_file")


def _reset_scratchpad_file(pkg=None):
    """Delete <platform>/scratchpad/milestone/milestone.md so a new run starts
    with an empty scratchpad."""
    try:
        notes_file = get_platform_path(pkg) / "scratchpad" / "milestone" / "milestone.md"
        if notes_file.exists():
            notes_file.unlink()
    except Exception:
        debug_exception("_reset_scratchpad_file")


def set_frontend_flag():
    """Override the FRONTEND flag in AutoCua.<platform>.tree.element to True"""
    try:
        element = importlib.import_module(f"AutoCua.{PLATFORM_PKG}.tree.element")
        element.FRONTEND = True
    except ImportError:
        pass
    except Exception:
        debug_exception("set_frontend_flag")


def _ax_granted():
    """True if Accessibility is currently granted (no prompt)."""
    try:
        from ApplicationServices import AXIsProcessTrusted
        return bool(AXIsProcessTrusted())
    except Exception:
        return True  # can't tell -> treat as granted so we never reset blindly


def _screen_granted():
    """True if Screen Recording is currently granted (no prompt)."""
    try:
        from Quartz import CGPreflightScreenCaptureAccess
        return bool(CGPreflightScreenCaptureAccess())
    except Exception:
        return True


def _fda_granted():
    """True if Full Disk Access is granted (probe an FDA-gated path)."""
    try:
        tcc_db = os.path.expanduser("~/Library/Application Support/com.apple.TCC/TCC.db")
        with open(tcc_db, "rb") as _f:
            _f.read(1)
        return True
    except PermissionError:
        return False
    except Exception:
        return True  # missing path / other -> don't reset


# =============================================================================
# macOS permission catalog + setup-wizard state
# =============================================================================
# The four macOS permissions AutoCua needs, in the order the setup wizard walks
# the user through them. Full Disk Access is gated BEFORE Screen Recording on
# purpose: once FDA is granted we can read TCC.db live to detect Screen
# Recording's real state (its in-process CGPreflight result is cached for the
# whole process lifetime, so it can't see a grant made after launch).
PERMISSION_CATALOG = [
    {
        "key": "accessibility",
        "label": "Accessibility",
        "description": "Lets AutoCua move the cursor, click, and type for you.",
        "tcc_service": "Accessibility",
        "settings_deep_link": "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
        "relaunch_sensitive": False,
        "auto_resettable": True,
    },
    {
        "key": "full_disk_access",
        "label": "Full Disk Access",
        "description": "Lets AutoCua read and save the files your tasks need.",
        "tcc_service": "SystemPolicyAllFiles",
        "settings_deep_link": "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
        "relaunch_sensitive": False,
        "auto_resettable": True,
    },
    {
        "key": "screen_recording",
        "label": "Screen Recording",
        "description": "Lets AutoCua see your screen to decide what to do next.",
        "tcc_service": "ScreenCapture",
        "settings_deep_link": "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
        "relaunch_sensitive": True,
        "auto_resettable": True,
    },
    {
        "key": "automation",
        "label": "Automation",
        "description": "Lets AutoCua tell apps like Finder and Safari what to do.",
        "tcc_service": "AppleEvents",
        "settings_deep_link": "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation",
        "relaunch_sensitive": False,
        "auto_resettable": False,
    },
]

# Cached result of the last System Events probe (Automation has no clean
# no-prompt API; we remember whether the probe last succeeded).
_AUTOMATION_CACHE = "automation_grant.json"


def _automation_marker() -> Path:
    """AutoCua_data/automation_grant.json — the probe cache lives with the rest
    of the user's data, not loose in the install folder / repo root. Moves a copy
    left at the old app_data_dir() location by an earlier build, so an already
    granted user isn't walked through the Automation step again. Best effort: a
    failed move only costs one extra probe."""
    dest = data_root() / _AUTOMATION_CACHE
    try:
        legacy = app_data_dir() / _AUTOMATION_CACHE
        if not dest.exists() and legacy.is_file() and legacy.resolve() != dest.resolve():
            os.replace(str(legacy), str(dest))
    except Exception:
        debug_exception("automation cache migrate")
    return dest


def _automation_granted():
    """Best-effort Automation (System Events) check. There is no reliable
    no-prompt API, so we read the cached result of the last probe (written by
    _request_automation when it runs). Defaults to False so the wizard shows the
    step rather than silently passing it."""
    try:
        marker = _automation_marker()
        if marker.exists():
            return bool(json.loads(marker.read_text()).get("granted"))
    except Exception:
        pass
    return False


def _screen_granted_live():
    """Live (uncached) Screen Recording grant by reading TCC.db directly.
    Needs Full Disk Access to read the DB and a stable client id (the bundle id),
    so it only works in the packaged app. Returns True/False, or None when we
    can't tell (no FDA / dev mode / schema mismatch). Used only to detect the
    'granted in Settings but not yet effective in this process' relaunch case."""
    if not (IS_COMPILED and IS_MAC):
        return None  # dev: client is the python/terminal path, not the bundle id
    try:
        import sqlite3
        tcc_db = os.path.expanduser("~/Library/Application Support/com.apple.TCC/TCC.db")
        con = sqlite3.connect(f"file:{tcc_db}?mode=ro", uri=True, timeout=1.0)
        try:
            cur = con.execute(
                "SELECT auth_value FROM access WHERE service=? AND client=?",
                ("kTCCServiceScreenCapture", MACOS_BUNDLE_ID),
            )
            row = cur.fetchone()
        finally:
            con.close()
        if row is None:
            return False
        return int(row[0]) >= 2  # auth_value: 0/1 denied, 2 allowed (modern schema)
    except Exception:
        return None


def _needs_relaunch():
    """True if a relaunch-sensitive permission (Screen Recording) is granted on
    disk but the cached in-process preflight still reports it as not granted."""
    if not IS_MAC:
        return False
    try:
        if not _screen_granted() and _screen_granted_live() is True:
            return True
    except Exception:
        pass
    return False


def _permission_states():
    """Per-permission live state (mac). Pure read, never prompts. Single source
    of truth for all_permissions_granted() and the /api/permissions/* routes."""
    checks = {
        "accessibility":    _ax_granted,
        "full_disk_access": _fda_granted,
        "screen_recording": _screen_granted,
        "automation":       _automation_granted,
    }
    states = []
    for spec in PERMISSION_CATALOG:
        try:
            granted = bool(checks[spec["key"]]())
        except Exception:
            granted = False
        states.append({
            "key": spec["key"],
            "label": spec["label"],
            "description": spec["description"],
            "settings_deep_link": spec["settings_deep_link"],
            "relaunch_sensitive": spec["relaunch_sensitive"],
            "granted": granted,
        })
    return states


def all_permissions_granted() -> bool:
    """True iff every required macOS permission is currently granted. Non-mac ->
    True. Used by app.py to decide whether to open the setup wizard or the app.
    Fails open (True) on internal error so a bug can never brick startup."""
    if not IS_MAC:
        return True
    try:
        return all(p["granted"] for p in _permission_states())
    except Exception:
        debug_exception("all_permissions_granted")
        return True


def repair_stale_tcc_entries():
    """Clear orphaned macOS TCC ("ghost") entries for our bundle id, once per build.

    When a previous build's code signature no longer matches the current binary,
    the old permission grant becomes a "ghost" entry: the toggle still shows but
    is bound to a binary that's gone, so the new build silently can't use it AND
    no fresh prompt appears. We `tccutil reset` such entries so
    request_macos_permissions() can re-prompt and rebind to the CURRENT binary.

    Safety: compiled macOS builds only; never reset a working permission
    (preflight skip); at most once per build identity (BUILD_STAMP marker).
    Automation (AppleEvents) is intentionally NOT auto-reset (no reliable
    no-prompt preflight); the System Events re-prompt rebinds it instead.
    """
    if not (IS_COMPILED and IS_MAC):
        return
    try:
        marker = app_data_dir() / "tcc_repair.json"
        already = None
        if marker.exists():
            try:
                already = json.loads(marker.read_text()).get("build_stamp")
            except Exception:
                already = None
        if already == BUILD_STAMP:
            return  # already repaired for this build identity

        # (tccutil service token, preflight returning True when already working)
        services = [
            ("Accessibility", _ax_granted),
            ("ScreenCapture", _screen_granted),
            ("SystemPolicyAllFiles", _fda_granted),
        ]
        for service, is_granted in services:
            try:
                if is_granted():
                    continue  # working — don't touch it
                # user-level reset of our own bundle's TCC entry (no sudo)
                subprocess.run(
                    ["tccutil", "reset", service, MACOS_BUNDLE_ID],
                    capture_output=True, text=True, timeout=10
                )
            except Exception:
                debug_exception(f"tccutil reset {service}")

        try:
            marker.write_text(json.dumps({
                "build_stamp": BUILD_STAMP,
                "repaired_at": datetime.now().isoformat(),
            }))
        except Exception:
            debug_exception("write tcc_repair marker")
    except Exception:
        debug_exception("repair_stale_tcc_entries")


# --- per-permission triggers (each pokes ONE macOS permission) ----------------
def _request_accessibility():
    """Show the Accessibility trust prompt if not already granted."""
    from ApplicationServices import AXIsProcessTrusted, AXIsProcessTrustedWithOptions
    if not AXIsProcessTrusted():
        AXIsProcessTrustedWithOptions({"AXTrustedCheckOptionPrompt": True})


def _request_screen_recording():
    """Show the Screen Recording prompt if not already granted (first call only;
    macOS shows nothing on later calls — the wizard opens the pane as fallback)."""
    from Quartz import CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess
    if not CGPreflightScreenCaptureAccess():
        CGRequestScreenCaptureAccess()


def _request_automation():
    """Run the System Events probe — this triggers the Automation consent dialog
    AND lets us learn whether Automation works. osascript BLOCKS until the user
    answers the dialog (up to the timeout), so the result usually reflects the
    user's choice. Caches the outcome for _automation_granted()."""
    granted = False
    try:
        result = subprocess.run(
            ["osascript", "-e", 'tell application "System Events" to return name of first process whose frontmost is true'],
            capture_output=True, text=True, timeout=10
        )
        granted = (result.returncode == 0 and bool(result.stdout.strip()))
    except Exception:
        granted = False
    try:
        _automation_marker().write_text(json.dumps({
            "granted": granted, "checked_at": datetime.now().isoformat(),
        }))
    except Exception:
        debug_exception("automation cache write")
    return granted


# Map of permission key -> programmatic trigger. Full Disk Access has none
# (macOS only lets us open the pane), so it's absent here.
_REQUEST_TRIGGERS = {
    "accessibility": _request_accessibility,
    "screen_recording": _request_screen_recording,
    "automation": _request_automation,
}


def _open_settings_pane(deep_link):
    """Open a specific System Settings privacy pane (best-effort)."""
    try:
        subprocess.run(["open", deep_link], capture_output=True, timeout=10)
    except Exception:
        debug_exception("open settings pane")


def _tccutil_reset(service):
    """Reset our own bundle's TCC entry for ONE service (user-level, no sudo).
    This is the per-permission ghost-entry repair: clears a stale grant left by a
    previous install so a fresh prompt can rebind to the CURRENT binary. No-op in
    dev (the bundle id isn't registered; the Terminal/python owns the grant)."""
    if not (IS_COMPILED and IS_MAC):
        return False
    try:
        subprocess.run(["tccutil", "reset", service, MACOS_BUNDLE_ID],
                       capture_output=True, text=True, timeout=10)
        return True
    except Exception:
        debug_exception(f"tccutil reset {service}")
        return False


def request_permission(key):
    """Drive ONE macOS permission for the setup wizard. Returns
    {ok, key, granted, reset_performed}. Flow: re-check first; if already
    granted, do nothing. Otherwise auto-repair any ghost entry (tccutil reset of
    just this service, when resettable), then trigger the OS prompt / open the
    exact Settings pane, then re-check."""
    spec = next((p for p in PERMISSION_CATALOG if p["key"] == key), None)
    if not IS_MAC or spec is None:
        return {"ok": False, "key": key, "granted": False, "reset_performed": False}
    checks = {
        "accessibility": _ax_granted, "full_disk_access": _fda_granted,
        "screen_recording": _screen_granted, "automation": _automation_granted,
    }
    try:
        if checks[key]():
            return {"ok": True, "key": key, "granted": True, "reset_performed": False}
        reset_performed = False
        if spec["auto_resettable"]:
            reset_performed = _tccutil_reset(spec["tcc_service"])
        trigger = _REQUEST_TRIGGERS.get(key)
        if trigger:
            try:
                trigger()
            except Exception:
                debug_exception(f"trigger {key}")
        _open_settings_pane(spec["settings_deep_link"])
        return {"ok": True, "key": key, "granted": bool(checks[key]()),
                "reset_performed": reset_performed}
    except Exception:
        debug_exception(f"request_permission {key}")
        return {"ok": False, "key": key, "granted": False, "reset_performed": False}


def reset_all_permissions():
    """Escape hatch: clear ALL of our bundle's TCC grants (the same reset the
    uninstaller does, minus removing the app) for a guaranteed clean slate, then
    relaunch. Compiled-mac only for the reset; the relaunch runs everywhere."""
    if IS_MAC and IS_COMPILED:
        try:
            subprocess.run(["tccutil", "reset", "All", MACOS_BUNDLE_ID],
                           capture_output=True, text=True, timeout=15)
        except Exception:
            debug_exception("tccutil reset All")
    try:
        _automation_marker().unlink(missing_ok=True)
    except Exception:
        pass
    request_relaunch()


# --- relaunch (needed so cached preflights re-evaluate) -----------------------
_relaunch_requested = False


def request_relaunch():
    """Ask for a relaunch after the GUI loop exits, and tear down the window so
    webview.start() returns on the main thread. The actual relaunch_app() runs
    from main() below right after webview.start()."""
    global _relaunch_requested
    w = get_window()
    if isinstance(w, DesktopWindow):
        # The desktop shell restarts this backend and reloads the page.
        w.relaunch()
        return
    _relaunch_requested = True
    try:
        if w:
            w.destroy()
    except Exception:
        debug_exception("request_relaunch destroy")


def relaunch_app():
    """Relaunch AutoCua cleanly so cached TCC preflights are re-evaluated. MUST
    be called after webview.start() returns (main thread; the app's port released).
    Compiled: re-open the .app bundle via LaunchServices (rebinds TCC identity to
    the bundle id) then hard-exit. Dev: replace the process image."""
    try:
        if IS_COMPILED and IS_MAC:
            app_bundle = Path(sys.executable).resolve().parents[2]  # .../AutoCua.app
            subprocess.Popen(["open", "-n", str(app_bundle)])
            os._exit(0)
        else:
            python = sys.executable
            os.execv(python, [python, "-m", "AutoCua.ui.service"])
    except Exception:
        debug_exception("relaunch_app")


def request_macos_permissions():
    """Bulk-prompt for required macOS permissions (no-op elsewhere). The setup
    wizard now drives prompts one-by-one via request_permission(); this is kept
    as a fallback for any non-wizard caller."""
    if not IS_MAC:
        return
    try:
        _request_accessibility()
        _request_screen_recording()
        _request_automation()
        if not _fda_granted():
            print(
                "\n⚠️  Full Disk Access not granted. AutoCua needs it so shell commands can\n"
                "    read/write Desktop, Documents and Downloads without macOS permission popups.\n"
                "    Opening System Settings — add to Full Disk Access:\n"
                "      • Packaged app: add 'AutoCua'\n"
                "      • Dev run: add your Terminal / VS Code / the python you launch from\n"
            )
            _open_settings_pane("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
    except Exception:
        debug_exception("request_macos_permissions")


# =============================================================================
# Providers / API keys / settings
# =============================================================================
def get_llm_providers():
    """Get list of available LLM providers and their models (the same on every platform)."""
    try:
        base = "AutoCua.llm_provider"
        openrouter_models = importlib.import_module(f"{base}.openrouter.view").MODEL_MAPPINGS
        groq_models       = importlib.import_module(f"{base}.groq.view").MODEL_MAPPINGS
        openai_models     = importlib.import_module(f"{base}.openai.view").MODEL_MAPPINGS
        anthropic_models  = importlib.import_module(f"{base}.anthropic.view").MODEL_MAPPINGS
        google_models     = importlib.import_module(f"{base}.google.view").MODEL_MAPPINGS
        perplexity_models = importlib.import_module(f"{base}.perplexity.view").MODEL_MAPPINGS
        # A missing module must drop just this provider, not the whole list.
        try:
            together_models = importlib.import_module(f"{base}.together.view").MODEL_MAPPINGS
        except ModuleNotFoundError:
            together_models = None
        try:
            cerebras_models = importlib.import_module(f"{base}.cerebras.view").MODEL_MAPPINGS
        except ModuleNotFoundError:
            cerebras_models = None
        try:
            requesty_models = importlib.import_module(f"{base}.requesty.view").MODEL_MAPPINGS
        except ModuleNotFoundError:
            requesty_models = None
        try:
            xindu_models = importlib.import_module(f"{base}.xindu.view").MODEL_MAPPINGS
        except ModuleNotFoundError:
            xindu_models = None
        try:
            aws_models = importlib.import_module(f"{base}.aws.view").MODEL_MAPPINGS
        except ModuleNotFoundError:
            aws_models = None
        try:
            hcompany_models = importlib.import_module(f"{base}.hcompany.view").MODEL_MAPPINGS
        except ModuleNotFoundError:
            hcompany_models = None
        try:
            inco_models = importlib.import_module(f"{base}.inco.view").MODEL_MAPPINGS
        except ModuleNotFoundError:
            inco_models = None
        # GitHub Copilot lists the models this person's account has: its
        # listed_models asks GitHub's own program, and with none it says why.
        # The pickers then show that (`problem`) and nothing to pick.
        copilot_problem = None
        try:
            copilot_models = importlib.import_module(f"{base}.copilot.view").listed_models()
        except ModuleNotFoundError:
            copilot_models = None
        except Exception as e:
            copilot_models, copilot_problem = {}, str(e).split('\n')[0]
        # Ollama lists the models pulled on this machine (listed_models asks
        # it), so any failure there, not only a missing module, must drop
        # just this provider.
        try:
            ollama_models = importlib.import_module(f"{base}.ollama.view").listed_models()
        except Exception:
            debug_exception("get_llm_providers: ollama")
            ollama_models = None

        def format_models(mappings):
            return [{
                'id': model_id,
                'display_name': info.get('display_name', model_id)
            } for model_id, info in mappings.items() if not info.get('hidden', False)]

        providers = [
            {'id': 'openrouter', 'name': 'openrouter', 'models': format_models(openrouter_models)},
            {'id': 'groq',       'name': 'groq',       'models': format_models(groq_models)},
            {'id': 'openai',     'name': 'openai',     'models': format_models(openai_models)},
            {'id': 'anthropic',  'name': 'anthropic',  'models': format_models(anthropic_models)},
            {'id': 'google',     'name': 'google',     'models': format_models(google_models)},
            {'id': 'perplexity', 'name': 'perplexity', 'models': format_models(perplexity_models)},
        ]
        if together_models:
            providers.append({'id': 'together', 'name': 'together', 'models': format_models(together_models)})
        if cerebras_models:
            providers.append({'id': 'cerebras', 'name': 'cerebras', 'models': format_models(cerebras_models)})
        if requesty_models:
            providers.append({'id': 'requesty', 'name': 'requesty', 'models': format_models(requesty_models)})
        if xindu_models:
            providers.append({'id': 'xindu', 'name': 'xindu', 'models': format_models(xindu_models)})
        if aws_models:
            providers.append({'id': 'aws', 'name': 'aws', 'models': format_models(aws_models)})
        if hcompany_models:
            providers.append({'id': 'hcompany', 'name': 'hcompany', 'models': format_models(hcompany_models)})
        if inco_models:
            providers.append({'id': 'inco', 'name': 'inco', 'models': format_models(inco_models)})
        if copilot_models is not None:
            providers.append({'id': 'copilot', 'name': 'copilot', 'models': format_models(copilot_models),
                              'problem': copilot_problem})
        if ollama_models:
            providers.append({'id': 'ollama', 'name': 'ollama', 'models': format_models(ollama_models)})
        # The Thinking button's levels for each model, lowest first
        # (llm_provider/thinking.json); none = no button for that model.
        try:
            thinking = importlib.import_module(f"{base}.llm_manager").thinking_levels()
        except Exception:
            debug_exception("get_llm_providers: thinking.json")
            thinking = {}
        for p in providers:
            levels = thinking.get(p['id']) or {}
            for m in p['models']:
                m['thinking'] = levels.get(m['id']) or []
        return providers
    except Exception:
        debug_exception("get_llm_providers")
        return []


PROVIDER_KEY_MAP = {
    'openrouter': 'OPENROUTER_API_KEY',
    'groq': 'GROQ_API_KEY',
    'openai': 'OPENAI_API_KEY',
    'anthropic': 'ANTHROPIC_API_KEY',
    'google': 'GOOGLE_API_KEY',
    'perplexity': 'PERPLEXITY_API_KEY',
    'together': 'TOGETHER_API_KEY',
    'cerebras': 'CEREBRAS_API_KEY',
    'requesty': 'REQUESTY_API_KEY',
    'xindu': 'XINDU_API_KEY',
    'aws': 'AWS_API_KEY',
    'hcompany': 'HCOMPANY_API_KEY',
    'inco': 'INCO_API_KEY',
}

# Providers that run without a key (a model on this machine, or GitHub
# Copilot, where GitHub's own program is signed in), so the app offers them
# with none saved. Not in PROVIDER_KEY_MAP, whose values are the key names
# written to the .env and shown as key rows in Settings.
KEYLESS_PROVIDERS = ('ollama', 'copilot')

# Extra keys stored in the same .env
EXTRA_KEYS = ['VERTEX_PROJECT_ID', 'VERTEX_LOCATION']


def search_services():
    """The web search services with a key row in Settings, [{id, name, key,
    key_page}]: the `web` tool's own list, in
    llm_provider/custom_search_provider/service.rs. [] when it cannot load,
    so the providers' keys still work."""
    try:
        from AutoCua.universal_tool.web import search_services as services
        return services()
    except Exception:
        debug_exception("search_services")
        return []


def key_names():
    """Settings' key rows, id -> key name in the .env: the search services
    and the LLM providers."""
    return {s['id']: s['key'] for s in search_services()} | PROVIDER_KEY_MAP


def read_api_keys():
    """Every key name the Settings panel shows ('' when unset), plus whatever
    else the .env sets, from the one .env (AutoCua.env_file): the file you
    edit by hand is the file the Settings panel writes."""
    keys = {k: '' for k in list(PROVIDER_KEY_MAP.values()) + EXTRA_KEYS}
    try:
        keys.update(read_env())
    except Exception:
        debug_exception("read_api_keys")
    return keys


# Persisted last-used selection (provider + model). Lives alongside the chat
# conversations — same folder the conversation service uses (conversation.root():
# AutoCua/agent_conversation/ in dev, <exe>/AutoCua/agent_conversation/ when
# compiled) — so all per-user UI state sits in one place.
def get_settings_file():
    return conversation.root() / "settings.json"


def read_settings():
    """Read settings.json -> {'provider':..., 'model':...} (or {} if missing/invalid)."""
    settings_file = get_settings_file()
    if settings_file.exists():
        try:
            with open(settings_file, 'r', encoding='utf-8') as f:
                data = json.load(f)
            if isinstance(data, dict):
                return data
        except Exception:
            debug_exception("read_settings")
    return {}


def write_settings(updates):
    """Merge a dict of fields into settings.json (None values written through)."""
    settings_file = get_settings_file()
    try:
        data = read_settings()
        data.update(updates)
        settings_file.parent.mkdir(parents=True, exist_ok=True)
        with open(settings_file, 'w', encoding='utf-8') as f:
            json.dump(data, f, indent=2)
    except Exception:
        debug_exception("write_settings")


def get_provider_api_key(provider):
    """Get API key for a specific provider from file"""
    env_name = PROVIDER_KEY_MAP.get(provider)
    if not env_name:
        return None
    keys = read_api_keys()
    return keys.get(env_name, '') or None


# =============================================================================
# Shared state — the window handle + the active-run guard
# =============================================================================
# webview_window is set by app.py after it creates the window (set_window); the
# callbacks read it back here. active_agent_* guard the running agent.
webview_window = None
active_agent_stop_event = None
active_agent_session_id = None
# The thread of the run going on (start-agent or start-coder), so a task from
# elsewhere (Telegram) can tell the app is busy.
_run_thread = None
# The newest run's id. Unlike active_agent_session_id, Stop and New chat leave
# it alone: an older run's late video must never land on a newer run's turn.
_latest_run_id = None
# The controller of the run going on the Mac's Agent screen, None otherwise: the
# page's Take back reaches it (/api/agent_screen/lent, /api/agent_screen/take_back).
_agent_screen_controller = None
# Live recordings by run id, so Stop and New chat can end the retired run's
# video at the click instead of when its thread finally unwinds.
_run_recorders = {}
# Recording folders whose screen.mp4 is being compressed right now. A reopened
# chat does not load that raw file (on Windows a file being read cannot be
# deleted, so it would stay); the video comes to its turn once it is done.
_compressing = set()


def _stop_run_recording(run_id, tail=0.0):
    rec = _run_recorders.pop(run_id, None) if run_id else None
    if rec:
        rec.stop(tail=tail)


def _recording_done(run_id, chat_id):
    """The recorder's finish callback for one run (it runs on the recorder's
    thread): compress screen.mp4 into screen_1080p.mp4 (utils/video_compress.py),
    which replaces it, then show the video in the run's turn, where its
    screenshots were. While it compresses the page shows "Preparing video"
    (run_bot.js). That and "no video" are for the latest run only: once a
    newer run has started, even one stopped since, the live screen box is its.
    The video itself goes out with the run's id either way: a run whose turn
    became an earlier one in the chat (the next task was sent meanwhile) gets
    it there (chat_scroll.js). The page drops a push for a chat the user has
    left."""
    def done(folder):
        def push(js, any_run=False):
            if webview_window and (any_run or run_id == _latest_run_id):
                try:
                    webview_window.evaluate_js(js)
                except Exception:
                    debug_exception("run video push")
        chat = _js_escape(chat_id)
        video = folder / "screen.mp4" if folder else None
        if video and video.exists():
            push(f"window.runVideoPreparing && window.runVideoPreparing('{chat}')")
            _compressing.add(folder.name)
            try:
                # Its ffmpeg: the system one, else imageio-ffmpeg's. Without
                # either, the uncompressed video is shown and kept.
                if shutil.which("ffmpeg") or importlib.util.find_spec("imageio_ffmpeg"):
                    small = video_compress.compress(str(video), str(folder / "screen_1080p.mp4"))
                    if small:
                        video.unlink()
                        video = Path(small)
            except Exception:
                debug_exception("compress recording")
            finally:
                _compressing.discard(folder.name)
        if video and video.exists():
            url = _js_escape(f"/api/recordings/{folder.name}/{video.name}")
            run = _js_escape(run_id)
            push(f"window.showRunVideo && window.showRunVideo('{url}', '{chat}', '{run}')", any_run=True)
        else:
            # Nothing to show: the page stops waiting for it.
            push(f"window.runVideoFailed && window.runVideoFailed('{chat}')")
    return done


def set_window(win):
    """Hand the pywebview window over from app.py so callbacks can reach it."""
    global webview_window
    webview_window = win


def get_window():
    return webview_window


# =============================================================================
# The Chromium desktop shell's window (AutoCua/desktop/main.js)
# =============================================================================
class _WindowEvent:
    """One of pywebview's window.events: handlers are added with +=."""

    def __init__(self):
        self._handlers = []

    def __iadd__(self, handler):
        self._handlers.append(handler)
        return self

    def fire(self):
        for handler in list(self._handlers):
            try:
                handler()
            except Exception:
                debug_exception("desktop window event handler")


class _WindowEvents:
    def __init__(self):
        self.closing = _WindowEvent()
        self.shown = _WindowEvent()
        self.loaded = _WindowEvent()


class DesktopWindow:
    """The window as this backend sees it when the Chromium desktop shell
    (AutoCua/desktop/main.js) owns the real one: the parts of pywebview's
    window that the code here and the telegram services use, turned into
    events the shell reads from /api/desktop/events.

    evaluate_js never waits. pywebview's runs the script on the window's main
    thread and blocks the caller until it has; here the script is queued and
    the shell runs it in the page, so the agent and the window never wait on
    each other. Nothing reads evaluate_js's result."""

    native = None       # no NSWindow / HWND in this process
    _BACKLOG_MAX = 200  # events kept while the shell is not connected

    def __init__(self):
        self.events = _WindowEvents()
        self._lock = threading.Lock()
        self._streams = []
        self._backlog = []

    def _post(self, event):
        with self._lock:
            if self._streams:
                for stream in self._streams:
                    stream.put(event)
            else:
                # Before the shell connects, so its first page still gets these
                # in order. Oldest dropped first: they are pushes for nobody.
                self._backlog.append(event)
                del self._backlog[:-self._BACKLOG_MAX]

    def subscribe(self):
        stream = queue.Queue()
        with self._lock:
            for event in self._backlog:
                stream.put(event)
            self._backlog.clear()
            self._streams.append(stream)
        return stream

    def unsubscribe(self, stream):
        with self._lock:
            if stream in self._streams:
                self._streams.remove(stream)

    def evaluate_js(self, script, *args, **kwargs):
        self._post({"type": "js", "code": script})

    run_js = evaluate_js

    def minimize(self):
        self._post({"type": "window", "action": "minimize"})

    def raise_window(self):
        self._post({"type": "window", "action": "raise"})

    def relaunch(self):
        self._post({"type": "window", "action": "relaunch"})

    def full_screen(self, on):
        # push_screen on Linux's Agent screen (ask_in_page): the page shows the
        # Agent screen to the user, and the window is as big as their screen for it.
        self._post({"type": "window", "action": "full_screen" if on else "leave_full_screen"})

    def destroy(self):
        self._post({"type": "window", "action": "close"})

    @property
    def on_top(self):
        return False

    @on_top.setter
    def on_top(self, value):
        # pywebview's raise is on_top = True then False: raise once, on True.
        if value:
            self.raise_window()


@app.route('/api/desktop/events')
def desktop_events():
    """The desktop shell's event stream, as server-sent events with one JSON
    object each: {"type": "js", "code"} to run in the page and {"type":
    "window", "action"} for the window, in the order they were posted."""
    from flask import Response
    win = get_window()
    if not isinstance(win, DesktopWindow):
        return "Not found", 404
    stream = win.subscribe()

    def events():
        try:
            yield ": connected\n\n"
            while True:
                try:
                    event = stream.get(timeout=15)
                except queue.Empty:
                    yield ": ping\n\n"      # also how a closed connection is noticed
                    continue
                yield "data: " + json.dumps(event) + "\n\n"
        finally:
            win.unsubscribe(stream)

    return Response(events(), mimetype='text/event-stream',
                    headers={'Cache-Control': 'no-cache'})


def raise_app_window():
    """Bring the desktop app back in front of whatever just took the screen.

    Browser only, and only once per run: Chrome is launched --start-maximized
    from inside the browser agent's constructor, so it lands on top of the app
    the moment a run starts. The browser is not what the user is meant to watch
    here — the annotated viewport streams into the image panel above, mark
    numbers and all — so the app takes the front back and Chrome works behind
    it. Safe to do: the agent drives the page over CDP
    (Input.dispatchMouseEvent), which needs neither focus nor a frontmost
    window, and Chrome is launched with --disable-backgrounding-occluded-windows
    and --disable-renderer-backgrounding so an occluded window keeps painting
    and keeps producing live screenshots.

    Never raises: this is a nicety, and it must not be able to fail a run.
    """
    try:
        if isinstance(webview_window, DesktopWindow):
            # The window is the desktop shell's, in another process.
            webview_window.raise_window()
            return
        if sys.platform == "darwin":
            # AppKit is main-thread only and the run lives on a worker, so it
            # goes through the same hand-off agent_glow uses.
            from AppKit import NSApplication
            from PyObjCTools import AppHelper
            AppHelper.callAfter(
                lambda: NSApplication.sharedApplication()
                .activateIgnoringOtherApps_(True))
        elif webview_window is not None:
            # pywebview's own portable raise. Pinning and unpinning is the
            # documented way to pull a window forward without leaving it
            # always-on-top.
            webview_window.on_top = True
            webview_window.on_top = False
    except Exception:
        debug_exception("raise_app_window")


# =============================================================================
# Embedded file serving (compiled mode)
# =============================================================================
MIME_TYPES = {
    '.html': 'text/html',
    '.css': 'text/css',
    '.js': 'application/javascript',
    '.json': 'application/json',
    '.png': 'image/png',
    '.jpg': 'image/jpeg',
    '.jpeg': 'image/jpeg',
    '.gif': 'image/gif',
    '.webp': 'image/webp',
    '.mp4': 'video/mp4',
    '.ico': 'image/x-icon',
    '.svg': 'image/svg+xml',
    '.woff': 'font/woff',
    '.woff2': 'font/woff2',
    '.ttf': 'font/ttf',
}


def serve_embedded_file(resource_path):
    """Serve a file from embedded resources (compiled mode only)"""
    try:
        from _embedded_resources import RESOURCES  # type: ignore - generated by the binary build script
        import base64
        from flask import Response, request

        resource_path = resource_path.replace('\\', '/')

        for res_key, encoded_data in RESOURCES.items():
            if res_key.endswith(resource_path) or resource_path in res_key:
                if res_key.split('/')[-1] == resource_path.split('/')[-1]:
                    content = base64.b64decode(encoded_data)
                    ext = os.path.splitext(resource_path)[1].lower()
                    mime_type = MIME_TYPES.get(ext, 'application/octet-stream')

                    # WKWebView's media player (macOS) requires HTTP Range support
                    # (206) to play <video>/<audio>; honour the Range header.
                    range_header = request.headers.get('Range')
                    if range_header and mime_type.startswith(('video/', 'audio/')):
                        size = len(content)
                        import re as _re
                        m = _re.match(r'bytes=(\d*)-(\d*)', range_header)
                        start, end = 0, size - 1
                        if m:
                            if m.group(1):
                                start = int(m.group(1))
                            if m.group(2):
                                end = int(m.group(2))
                        start = max(0, start)
                        end = min(end, size - 1)
                        chunk = content[start:end + 1]
                        resp = Response(chunk, status=206, mimetype=mime_type)
                        resp.headers['Content-Range'] = f'bytes {start}-{end}/{size}'
                        resp.headers['Accept-Ranges'] = 'bytes'
                        resp.headers['Content-Length'] = str(len(chunk))
                        return resp

                    resp = Response(content, mimetype=mime_type)
                    resp.headers['Accept-Ranges'] = 'bytes'
                    return resp

        return None
    except ImportError:
        return None


# =============================================================================
# Flask routes — static / assets
# =============================================================================
@app.route('/')
def index():
    if IS_COMPILED:
        response = serve_embedded_file('ui/index.html')
        if response:
            return response
        return "index.html not found in embedded resources", 500
    return send_from_directory(app.static_folder, 'index.html')


@app.route('/<path:filename>')
def serve_static(filename):
    """Serve static files - from embedded resources in compiled mode, filesystem in dev mode"""
    if IS_COMPILED:
        response = serve_embedded_file('ui/' + filename)
        if response:
            return response
        response = serve_embedded_file(filename)
        if response:
            return response
        return "Not found", 404

    if app.static_folder:
        return send_from_directory(app.static_folder, filename)
    return "Not found", 404


@app.route('/telegram/telergam_animation.html')
def serve_telegram_orb():
    """Serve the Telegram banner orb so the floating banner's webview can iframe it
    from the app's own server — single source of truth across dev/compiled."""
    rel = f"AutoCua/{PLATFORM_PKG}/remote_connection/telegram/telergam_animation.html"
    if IS_COMPILED:
        response = serve_embedded_file(rel)
        if response:
            return response
        return "Not found", 404
    tg_dir = get_platform_path() / 'remote_connection' / 'telegram'
    return send_from_directory(str(tg_dir), 'telergam_animation.html')


@app.route('/logo.png')
def serve_logo():
    """Serve the AutoCua brand logo (left bar + setup screen).

    logo.png is the ONLY brand image left in AutoCua/logo/. The old
    AutoCua.png / cursor.png were deleted in f9067f1 and logo_rounded.png in
    60183a9, but the routes (and the left bar's <img>) kept pointing at them —
    so the left-bar mark and the setup logo were both silently broken 404s.
    One file, one route, and everything brands from it."""
    if IS_COMPILED:
        response = serve_embedded_file('AutoCua/logo/logo.png')
        if response:
            return response
        return "Logo not found", 404
    return send_from_directory(str(get_AutoCua_path() / 'logo'), 'logo.png')


@app.route('/simulation_background.mp4')
def serve_simulation_background():
    """The moving background of the screen box during a Computer use run
    (container/screen/run_bot.js), from AutoCua/logo/."""
    if IS_COMPILED:
        response = serve_embedded_file('AutoCua/logo/simulation_background.mp4')
        if response:
            return response
        return "Not found", 404
    return send_from_directory(str(get_AutoCua_path() / 'logo'), 'simulation_background.mp4',
                               mimetype='video/mp4')


# =============================================================================
# Flask routes — macOS permission setup wizard
# =============================================================================
@app.route('/setup')
def setup_page():
    """Serve the permission setup wizard (mirrors index())."""
    if IS_COMPILED:
        response = serve_embedded_file('ui/setup/setup.html')
        if response:
            return response
        return "setup.html not found in embedded resources", 500
    return send_from_directory(app.static_folder, 'setup/setup.html')


@app.route('/api/permissions/status', methods=['GET'])
def api_permissions_status():
    """Live per-permission status. The wizard polls this ~every 1.5s. Stateless:
    re-reads the OS every call so it can never desync from System Settings."""
    if not IS_MAC:
        return jsonify({
            "platform": "other", "is_compiled": IS_COMPILED,
            "permissions": [], "all_granted": True, "needs_relaunch": False,
        })
    states = _permission_states()
    return jsonify({
        "platform": "mac",
        "is_compiled": IS_COMPILED,
        "permissions": states,
        "all_granted": all(p["granted"] for p in states),
        "needs_relaunch": _needs_relaunch(),
    })


@app.route('/api/permissions/request', methods=['POST'])
def api_permissions_request():
    """Drive ONE permission: auto-repair any ghost entry, trigger the prompt /
    open the right Settings pane, re-check. Body: {permission_key|key}."""
    from flask import request
    data = request.get_json(silent=True) or {}
    key = data.get("permission_key") or data.get("key")
    result = request_permission(key)
    return jsonify(result), (200 if result.get("ok") else 400)


@app.route('/api/permissions/reset_all', methods=['POST'])
def api_permissions_reset_all():
    """Escape hatch — reset every TCC grant for our bundle, then relaunch."""
    reset_all_permissions()
    return jsonify({"ok": True})


@app.route('/api/app/relaunch', methods=['POST'])
def api_app_relaunch():
    """Relaunch the app (so cached Screen Recording / Accessibility grants apply)."""
    request_relaunch()
    return jsonify({"ok": True})


@app.route('/api/app/quit', methods=['POST'])
def api_app_quit():
    """Close the window so the user is never trapped in the wizard."""
    try:
        w = get_window()
        if w:
            w.destroy()
    except Exception:
        debug_exception("api_app_quit")
    return jsonify({"ok": True})


# =============================================================================
# Flask route — iOS setup backend (Settings → Connect Device → iPhone)
# Runs the existing ios_connector/setup.py server (the full sign/build/install/
# trust tool with Add Apple Account, team + device select, live build stream) and
# hands its URL to the frontend, whose Connect Device panel talks to it directly.
# We do NOT reimplement any of that flow.
# =============================================================================
@app.route('/api/ios/setup-server', methods=['POST'])
def api_ios_setup_server():
    """Ensure the WDA setup server is running; return its URL for the iframe."""
    try:
        from AutoCua.ios_connector.setup_server import ensure_running
        return jsonify(ensure_running())
    except Exception:
        debug_exception("api_ios_setup_server")
        return jsonify({"ok": False, "ready": False, "error": "could not start setup server"}), 500


# =============================================================================
# Flask routes — iOS paired devices + WDA session toggle
# paired_devices.json (ios_connector) is the source of truth: a device in the
# list IS paired. The Apple logo in the chat box toggles a WDA session on the
# newest paired device — fresh session on, stopped on off. No reinstall, ever.
# =============================================================================
@app.route('/api/ios/paired', methods=['GET'])
def api_ios_paired():
    """List paired devices (for Settings and the activation toggle)."""
    try:
        from AutoCua.ios_connector.session import paired_devices
        return jsonify({"devices": paired_devices()})
    except Exception:
        debug_exception("api_ios_paired")
        return jsonify({"devices": []})


@app.route('/api/ios/bundle-prefix', methods=['GET'])
def api_ios_bundle_prefix():
    """The bundle ID prefix for Settings > Connect Device > iPhone > Bundle ID:
    `prefix`, the one the person set (IOS_BUNDLE_ID_PREFIX in the .env, "" when
    none), and `default`, the one pairing uses without it, for the Apple team
    `team` (com.AutoCua.<team ID>; session.bundle_prefix says why)."""
    from flask import request
    try:
        from AutoCua.ios_connector.session import user_bundle_prefix, default_bundle_prefix
        team = (request.args.get('team') or '').strip() or None
        return jsonify({"prefix": user_bundle_prefix(), "default": default_bundle_prefix(team)})
    except Exception:
        debug_exception("api_ios_bundle_prefix")
        return jsonify({"error": "Could not read the bundle ID"}), 500


@app.route('/api/ios/bundle-prefix', methods=['POST'])
def api_ios_bundle_prefix_save():
    """Save the bundle ID prefix as IOS_BUNDLE_ID_PREFIX in the .env. Empty goes
    back to the default; the next pairing signs with it. Answers as the GET
    does, for the Apple team `team`."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        prefix = str(data.get('prefix') or '').strip()
        team = str(data.get('team') or '').strip() or None
        from AutoCua.ios_connector.session import (user_bundle_prefix, default_bundle_prefix,
                                                   valid_bundle_prefix, BUNDLE_PREFIX_VAR)
        if prefix and not valid_bundle_prefix(prefix):
            return jsonify({"error": "Use letters, digits, - and . only, like com.yourname"}), 400
        set_env({BUNDLE_PREFIX_VAR: prefix})
        return jsonify({"ok": True, "prefix": user_bundle_prefix(), "default": default_bundle_prefix(team)})
    except Exception:
        debug_exception("api_ios_bundle_prefix_save")
        return jsonify({"error": "Could not save the bundle ID"}), 500


@app.route('/api/ios/paired/add', methods=['POST'])
def api_ios_paired_add():
    """Record a device as paired (called by Settings when pairing completes)."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        from AutoCua.ios_connector.session import add_paired
        return jsonify({"ok": True,
                        "devices": add_paired(data.get("udid"), data.get("name"),
                                              data.get("version"))})
    except Exception:
        debug_exception("api_ios_paired_add")
        return jsonify({"ok": False}), 500


@app.route('/api/ios/paired/remove', methods=['POST'])
def api_ios_paired_remove():
    """Delete a device from the paired list (Settings' × button)."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        from AutoCua.ios_connector.session import remove_paired
        return jsonify({"ok": True, "devices": remove_paired(data.get("udid"))})
    except Exception:
        debug_exception("api_ios_paired_remove")
        return jsonify({"ok": False}), 500


@app.route('/api/ios/activate', methods=['POST'])
def api_ios_activate():
    """Apple logo ON: fresh WDA session on the paired device (no reinstall).
    With {"sim": true} (the strip's Simulation): the iOS Simulator instead."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        from AutoCua.ios_connector.session import wda_session
        if data.get("sim"):
            # One simulator, the same one every time: sim_session is one per
            # app, and a live one answers 'connected' at once. The paired
            # iPhone's session goes first: both serve WDA on the same port.
            if not IS_MAC:
                return jsonify({"ok": False, "state": "error", "error": "The iOS Simulator needs a Mac"})
            from AutoCua.ios_connector.sim_session import sim_session
            wda_session.deactivate()
            return jsonify(sim_session.activate())
        _stop_simulator()   # Real device: a simulator from Simulation goes first
        # The chat box's Wireless / Wired toggle: Wi-Fi through Xcode, or the cable
        link = data.get("link")
        return jsonify(wda_session.activate(data.get("udid"), link=link if link in ("wireless", "wired") else None))
    except Exception:
        debug_exception("api_ios_activate")
        return jsonify({"ok": False, "state": "error", "error": "activate failed"}), 500


@app.route('/api/ios/session-status', methods=['GET'])
def api_ios_session_status():
    """Session state — 'connected' means WDA really answers on port 8100."""
    try:
        from AutoCua.ios_connector.session import wda_session
        if IS_MAC:
            # Simulation's simulator while one is up ('disconnected' when none is)
            from AutoCua.ios_connector.sim_session import sim_session
            sim = sim_session.status()
            if sim.get("state") != "disconnected":
                return jsonify(sim)
        return jsonify(wda_session.status())
    except Exception:
        debug_exception("api_ios_session_status")
        return jsonify({"state": "error", "error": "status failed"})


@app.route('/api/ios/deactivate', methods=['POST'])
def api_ios_deactivate():
    """Apple logo OFF: stop the session, the phone's or the simulator's."""
    try:
        from AutoCua.ios_connector.session import wda_session
        _stop_simulator()
        return jsonify(wda_session.deactivate())
    except Exception:
        debug_exception("api_ios_deactivate")
        return jsonify({"ok": False}), 500


# =============================================================================
# Flask routes — Android phone (Settings → Connect Device → Android, and the
# chat box's Android pick), the iPhone's steps for an Android phone.
# paired_devices.json (android_connector) lists the phones Settings connected.
# Connect reads the phone, starts its helper and reads one screen through it,
# then stops it; the Android pick in the chat box starts it for the run.
# Nothing is installed on the phone.
# =============================================================================
@app.route('/api/android/detect', methods=['GET'])
def api_android_detect():
    """The phones on USB, ready or not, for Settings' Device menu. With no adb
    on this computer it says so first, with whether Settings may offer Install
    adb, before anything could ask y/N on a terminal nobody is watching."""
    try:
        from AutoCua.android_connector.adb import ARCHIVES, FETCH, OWN_ADB
        if not (shutil.which("adb") or OWN_ADB.is_file()):
            # Google builds adb for macOS, Windows and Linux on x86_64 only
            google_has = sys.platform in ARCHIVES and not (
                sys.platform == "linux" and platform.machine() != "x86_64")
            return jsonify({"ok": False, "devices": [], "adb": False, "command": FETCH,
                            "can_install": google_has and not IS_COMPILED,
                            "error": "adb is not installed on this computer"})
        from AutoCua.android_connector.session import phones
        return jsonify({"ok": True, "devices": phones()})
    except Exception as e:
        debug_exception("api_android_detect")
        return jsonify({"ok": False, "devices": [], "error": error_text(e)})


@app.route('/api/android/install-adb', methods=['POST'])
def api_android_install_adb():
    """Settings → Android's Install adb, after its Yes. Nothing is downloaded
    in the app: only a terminal can say yes (android_connector/adb.py). This
    clears the start's remembered no (_ADB_NOT_NOW) and says to start AutoCua
    again from the terminal, which then asks today's y/N (_offer_adb). The
    page closes the app right after (/api/app/quit)."""
    if (_run_thread is not None and _run_thread.is_alive()) or _ext_running():
        return jsonify({"ok": False, "error": "AutoCua is busy with a task: try again once it is done"}), 409
    from AutoCua.android_connector.adb import FETCH
    try:
        (data_root() / _ADB_NOT_NOW).unlink(missing_ok=True)
    except Exception:
        debug_exception("install-adb marker")
    message = "Start AutoCua again from the terminal and answer y to install adb"
    print(f"📱 {message}. Or run:  {FETCH}", flush=True)
    return jsonify({"ok": True, "message": message, "command": FETCH})


@app.route('/api/android/connect', methods=['POST'])
def api_android_connect():
    """Settings' Connect: check the phone and its helper, then remember it."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        serial = data.get("serial")
        if not serial:
            return jsonify({"ok": False, "error": "No phone picked"})
        from AutoCua.android_connector.session import android_session, add_paired
        res = android_session.confirm(serial, keep=False)
        if not res.get("ok"):
            return jsonify(res)
        return jsonify({"ok": True, "devices": add_paired(serial, data.get("name") or res.get("model"),
                                                          data.get("version"))})
    except Exception:
        debug_exception("api_android_connect")
        return jsonify({"ok": False, "error": "connect failed"}), 500


@app.route('/api/android/paired', methods=['GET'])
def api_android_paired():
    """The phones Settings connected (for Settings and the Android pick)."""
    try:
        from AutoCua.android_connector.session import paired_devices
        return jsonify({"devices": paired_devices()})
    except Exception:
        debug_exception("api_android_paired")
        return jsonify({"devices": []})


@app.route('/api/android/paired/remove', methods=['POST'])
def api_android_paired_remove():
    """Forget a phone (Settings' × button)."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        from AutoCua.android_connector.session import remove_paired
        return jsonify({"ok": True, "devices": remove_paired(data.get("serial"))})
    except Exception:
        debug_exception("api_android_paired_remove")
        return jsonify({"ok": False}), 500


@app.route('/api/android/activate', methods=['POST'])
def api_android_activate():
    """Android pick ON: the helper on the newest connected phone, the way the
    chat box's Wireless / Wired toggle says ({"link": "wireless" | "wired"}).
    With {"sim": true} (the strip's Simulation): on the one emulator instead."""
    from flask import request
    try:
        from AutoCua.android_connector.session import android_session
        data = request.get_json(silent=True) or {}
        if data.get("sim"):
            return jsonify(_start_emulator())
        _stop_emulator()    # Real device: an emulator from Simulation goes first
        link = data.get("link")
        return jsonify(android_session.confirm(keep=True, link=link if link in ("wireless", "wired") else None))
    except Exception:
        debug_exception("api_android_activate")
        return jsonify({"ok": False, "state": "error", "error": "activate failed"}), 500


@app.route('/api/android/deactivate', methods=['POST'])
def api_android_deactivate():
    """Android pick OFF: stop the helper."""
    _release_android()
    return jsonify({"ok": True})


@app.route('/api/phone-link', methods=['POST'])
def api_phone_link():
    """The chat box's Wireless / Wired toggle ({"link": "wireless" | "wired"}),
    for computer use's phone sub-agents (universal_tool/android_agent and
    mac's ios_agent.py): they look for the phone at the start of every
    request, over the Wi-Fi only with Wireless, the cable only with Wired
    (the connectors' WIRELESS). The page sends it on every flip and once when
    it loads, so the app and the toggle agree. Mobile use's own pick carries
    its link itself (/api/android/activate, /api/ios/activate)."""
    from flask import request
    link = (request.get_json(silent=True) or {}).get("link")
    if link not in ("wireless", "wired"):
        return jsonify({"ok": False, "error": "link must be 'wireless' or 'wired'"}), 400
    from AutoCua.android_connector import session as android_connector
    android_connector.WIRELESS = link == "wireless"
    try:
        from AutoCua.ios_connector import session as ios_connector
        ios_connector.WIRELESS = link == "wireless"
    except Exception:
        debug_exception("api_phone_link ios")   # ios_agent is the Mac's; the Android side is set
    return jsonify({"ok": True, "link": link})


# =============================================================================
# Flask routes — providers / keys / settings / vertex
# =============================================================================
@app.route('/api/providers', methods=['GET'])
def get_providers():
    try:
        return jsonify(get_llm_providers())
    except Exception:
        debug_exception("get_providers API")
        return jsonify([])


@app.route('/api/keys/status', methods=['GET'])
def get_keys_status():
    """Return which providers have keys set (never returns actual keys)"""
    try:
        keys = read_api_keys()
        status = {}
        for provider_id, env_name in key_names().items():
            status[provider_id] = bool(keys.get(env_name, ''))
        # No key to save, so always usable here; a stopped Ollama is reported
        # by the run itself, with what to do, and a GitHub Copilot that is not
        # signed in comes with its `problem` (get_llm_providers).
        for provider_id in KEYLESS_PROVIDERS:
            status[provider_id] = True
        return jsonify(status)
    except Exception:
        debug_exception("get_keys_status")
        return jsonify({})


@app.route('/api/search-services', methods=['GET'])
def get_search_services():
    """The web search services, for their key rows in Settings."""
    return jsonify(search_services())


@app.route('/api/ollama/status', methods=['GET'])
def get_ollama_status():
    """Ollama's row in Settings: whether an Ollama answers (at OLLAMA_HOST,
    else this machine) and the pulled models that can call tools, by the
    names the model pickers show."""
    try:
        from AutoCua.llm_provider.ollama import service as ollama, view as ollama_view
        host = ollama.base_url()
        if not ollama.reachable():
            return jsonify({'running': False, 'host': host, 'models': []})
        models = [ollama_view.get_model_info(name).get('display_name', name)
                  for name, _caps in ollama.pulled_models()]
        return jsonify({'running': True, 'host': host, 'models': models})
    except Exception:
        debug_exception("get_ollama_status")
        return jsonify({'running': False, 'host': '', 'models': []})


@app.route('/api/keys/save', methods=['POST'])
def save_api_key():
    """Save a single provider's API key into the .env (one line)"""
    from flask import request
    try:
        data = request.get_json()
        provider = data.get('provider')
        # Stripped, as the old key file's readers did: a key pasted with a
        # space or line break around it must not be saved with it.
        key_value = (data.get('key') or '').strip()

        env_name = key_names().get(provider)
        if not env_name:
            return jsonify({'error': 'Unknown provider'}), 400

        # set_env changes this one line in one locked write: one Save click
        # sends a request per key, and none drops another's change.
        set_env({env_name: key_value})
        return jsonify({'status': 'saved'})
    except Exception:
        debug_exception("save_api_key")
        return jsonify({'error': 'Failed to save'}), 500


@app.route('/api/keys/delete', methods=['POST'])
def delete_api_key():
    """Delete a single provider's API key from the .env (its line stays, empty)"""
    from flask import request
    try:
        data = request.get_json()
        provider = data.get('provider')

        env_name = key_names().get(provider)
        if not env_name:
            return jsonify({'error': 'Unknown provider'}), 400

        set_env({env_name: ''})
        return jsonify({'status': 'deleted'})
    except Exception:
        debug_exception("delete_api_key")
        return jsonify({'error': 'Failed to delete'}), 500


@app.route('/api/last-selection', methods=['GET'])
def get_last_selection():
    """Return the user's last-used {provider, model} so the app auto-loads it on launch."""
    try:
        return jsonify(read_settings())
    except Exception:
        debug_exception("get_last_selection")
        return jsonify({})


@app.route('/api/last-selection', methods=['POST'])
def save_last_selection():
    """Persist the user's selected provider and/or model (partial merge)."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        updates = {}
        if 'provider' in data:
            updates['provider'] = data['provider']
        if 'model' in data:
            updates['model'] = data['model']
        if updates:
            write_settings(updates)
        return jsonify({'status': 'saved'})
    except Exception:
        debug_exception("save_last_selection")
        return jsonify({'error': 'Failed to save'}), 500


@app.route('/api/chrome', methods=['GET'])
def get_chrome_status():
    """Whether Google Chrome is installed, for the popup the page shows on
    start while it is not (AutoCua never downloads it, utils/chrome.py).
    Checked on every call, so installing Chrome counts at the next start."""
    from AutoCua.utils.chrome import POPUP, find_chrome
    return jsonify({'installed': find_chrome() is not None, 'message': POPUP})


@app.route('/api/vertex/status', methods=['GET'])
def get_vertex_status():
    """Return current Vertex AI config (project_id and location)"""
    try:
        keys = read_api_keys()
        return jsonify({
            'project_id': keys.get('VERTEX_PROJECT_ID', ''),
            'location': keys.get('VERTEX_LOCATION', '') or 'global'
        })
    except Exception:
        debug_exception("get_vertex_status")
        return jsonify({'project_id': '', 'location': 'global'})


@app.route('/api/vertex/save', methods=['POST'])
def save_vertex_config():
    """Save Vertex AI project ID and location into the .env, in one write"""
    from flask import request
    try:
        data = request.get_json()
        project_id = (data.get('project_id') or '').strip()
        location = (data.get('location', 'global') or '').strip()

        set_env({'VERTEX_PROJECT_ID': project_id, 'VERTEX_LOCATION': location})
        return jsonify({'status': 'saved'})
    except Exception:
        debug_exception("save_vertex_config")
        return jsonify({'error': 'Failed to save'}), 500


@app.route('/api/screenshot')
def get_screenshot():
    return jsonify({'image': None})


@app.route('/api/agent_screen/live')
def agent_screen_live():
    """The Agent screen as it is now, as a film, for the page's
    big live view (container/screen/live_view.js): JPEG pictures on one
    request that stays open, each taking the place of the one before it
    (multipart/x-mixed-replace, which an <img> shows). On a request of its own
    so the pictures do not ride on the stream that drives the page
    (DesktopWindow). `edge` is how many pixels the view's longer side can show.

    Only while a run has made the Agent screen: asking never makes one. On
    macOS, Windows and Linux; elsewhere the page shows the screen box's own pictures."""
    from flask import request, Response
    one = None
    if IS_MAC or IS_WINDOWS or IS_LINUX:
        try:
            if IS_MAC:
                from AutoCua.agent_screen.mac.service import running
            elif IS_WINDOWS:
                from AutoCua.agent_screen.windows.service import running
            else:
                from AutoCua.agent_screen.linux.service import running
            one = running()
        except Exception:
            debug_exception("agent screen live")
    if one is None:
        return "Not found", 404
    try:
        edge = int(request.args.get('edge', ''))
    except ValueError:
        edge = 1920

    # A picture's first lines: the line that ends the one before, and its own header.
    head = b"--frame\r\nContent-Type: image/jpeg\r\n\r\n"

    def pictures():
        film = one.film(edge)
        try:
            # Each picture goes out with the first lines of the next one. The
            # page shows a picture only once it has those: with the ending
            # line alone it showed each one a picture late, up to a second on
            # a screen that stands still (measured in Chromium, 2026-12-05).
            yield head
            for jpeg in film:
                yield jpeg + b"\r\n" + head
        finally:
            film.close()   # the page left: the Agent screen goes back to its own pace

    return Response(pictures(), mimetype='multipart/x-mixed-replace; boundary=frame',
                    headers={'Cache-Control': 'no-store'})


@app.route('/api/agent_screen/opened')
def agent_screen_opened():
    """What is open on the Agent screen, for the list beside the
    page's big live view (container/screen/live_view.js): {"apps": [names]},
    the apps started there that still run. Empty while there is no Agent
    screen: asking never makes one. On macOS and Windows."""
    apps = []
    if IS_MAC or IS_WINDOWS:
        try:
            if IS_MAC:
                from AutoCua.agent_screen.mac.service import running
            else:
                from AutoCua.agent_screen.windows.service import running
            one = running()
            if one is not None:
                apps = one.opened()
        except Exception:
            debug_exception("agent screen opened")
    return jsonify({'apps': apps})


AGENT_SCREEN_MADE_WAIT = 5.0   # seconds /api/agent_screen/made waits at most


@app.route('/api/agent_screen/made')
def agent_screen_made():
    """Answers once the Agent screen a run makes is up: {"made": true}, or
    {"made": false} when none came within AGENT_SCREEN_MADE_WAIT seconds. One
    made already answers at once; asking never makes one. The page holds the
    run's bot till then (chat_input.js, mode_bot.js): macOS adding the
    Agent screen's display stopped the whole screen for about 0.3 s
    (measured 2026-12-14), and the bot's flight jumped in that stop. On
    macOS, Windows and Linux."""
    one = None
    if IS_MAC or IS_WINDOWS or IS_LINUX:
        try:
            if IS_MAC:
                from AutoCua.agent_screen.mac.service import running
            elif IS_WINDOWS:
                from AutoCua.agent_screen.windows.service import running
            else:
                from AutoCua.agent_screen.linux.service import running
            end = time.monotonic() + AGENT_SCREEN_MADE_WAIT
            one = running()
            while one is None and time.monotonic() < end:
                time.sleep(0.05)
                one = running()
        except Exception:
            debug_exception("agent screen made")
    return jsonify({'made': one is not None})


@app.route('/api/agent_screen/hands', methods=['POST'])
def agent_screen_hands():
    """push_screen on Linux's Agent screen: what the user's own mouse and
    keyboard did on the page's picture of the Agent screen while it is with
    them (container/screen/live_view.js screenHands), {"events": [...]}, done
    there in that order (linux/controller/service.py _agent_screen_hand).
    Answers {"ok": true}, or {"ok": false} with nothing done when the Agent
    screen is not with them: the page drives it at no other time. On Linux."""
    from flask import request
    ok = False
    if IS_LINUX:
        try:
            from AutoCua.linux.controller.service import _agent_screen_hand
            ok = _agent_screen_hand((request.get_json(silent=True) or {}).get('events'))
        except Exception:
            debug_exception("agent screen hands")
    return jsonify({'ok': bool(ok)})


@app.route('/api/agent_screen/lent')
def agent_screen_lent():
    """The user's own apps that are lent to the agent now (the Mac's
    app_exchange take), for the page's Take back buttons
    (container/screen/live_view.js): {"apps": [{"pid", "name"}]}. Empty with
    no run on the Mac's Agent screen, and when none is lent."""
    apps = []
    controller = _agent_screen_controller
    if controller is not None:
        try:
            apps = controller.lent_apps()
        except Exception:
            debug_exception("agent screen lent")
    return jsonify({'apps': apps})


@app.route('/api/agent_screen/take_back', methods=['POST'])
def agent_screen_take_back():
    """Take back: the user takes an app of theirs back from the agent, {pid},
    one of /api/agent_screen/lent. At once and with no question: it is on
    their own screen again, in front and on top, and the run goes on without
    it (mac/controller/view.py take_back). Answers {"ok": true, "app": its
    name}, or {"ok": false, "why": ...} with nothing moved."""
    from flask import request
    controller = _agent_screen_controller
    if controller is None:
        return jsonify({'ok': False, 'why': 'No run is on the Agent screen.'})
    try:
        said = controller.take_back((request.get_json(silent=True) or {}).get('pid'))
    except Exception as error:
        debug_exception("agent screen take back")
        said = {'ok': False, 'why': str(error)}
    return jsonify(said)


# =============================================================================
# Frontend push callbacks (agent -> webview)
# =============================================================================
def send_image_to_frontend(base64_image):
    global webview_window
    if webview_window:
        try:
            js_code = f"window.updateAgentImage('{base64_image}')"
            webview_window.evaluate_js(js_code)
        except Exception:
            debug_exception("send_image_to_frontend")


def send_text_to_frontend(text):
    global webview_window
    if webview_window:
        try:
            escaped_text = text.replace('\\', '\\\\').replace("'", "\\'").replace('\n', '\\n').replace('\r', '\\r')
            js_code = f"window.streamAgentText('{escaped_text}')"
            webview_window.evaluate_js(js_code)
        except Exception:
            debug_exception("send_text_to_frontend")


def send_milestone_to_frontend(text):
    """Push ONE scratchpad line to the live 'tracking progress' stream.

    Rendered through ui/markdown.py, exactly like the run-end notes, so
    the same entry looks the same while it streams and after it lands on the
    notes stage. render_notes() also strips the leading 'N. ' — the stream
    draws its own circle bullet."""
    global webview_window
    if webview_window:
        try:
            entries = md_render_notes(text)
            if not entries:
                return
            escaped_text = _js_escape(entries[0])
            js_code = f"window.streamMilestone('{escaped_text}')"
            webview_window.evaluate_js(js_code)
        except Exception:
            debug_exception("send_milestone_to_frontend")


def _parse_todo_md(content):
    """Parse the agent's todo.md into {objective, tasks:[{n, text, done}]}.

    Format written by TaskTrackerService:
        Objective: <goal>
        #1. - [ ] task one
        #2. - [x] task two
    The "#N." prefix is stripped, its number kept as `n` (a list with none is
    numbered as it comes); "- [x]" => done, "- [ ]" => pending.
    """
    objective = ""
    tasks = []
    for raw in (content or "").split('\n'):
        line = raw.strip()
        if not line:
            continue
        n = len(tasks) + 1
        if line.startswith('#'):
            dot = line.find('. ')
            if dot != -1 and line[1:dot].isdigit():
                n = int(line[1:dot])
                line = line[dot + 2:].strip()
        low = line.lower()
        if low.startswith('- [x]'):
            tasks.append({"n": n, "text": line[5:].strip(), "done": True})
        elif low.startswith('- [ ]'):
            tasks.append({"n": n, "text": line[5:].strip(), "done": False})
        elif low.startswith('objective:'):
            objective = line.split(':', 1)[1].strip()
        elif not tasks and not objective:
            objective = line
    return {"objective": objective, "tasks": tasks}


def send_todo_to_frontend(payload):
    """Push the main agent's parsed todo list to the top-right card."""
    global webview_window
    if not webview_window:
        return
    try:
        escaped = _js_escape(json.dumps(payload))
        webview_window.evaluate_js(
            f"window.updateTodoList && window.updateTodoList('{escaped}')"
        )
    except Exception:
        debug_exception("send_todo_to_frontend")


# The words save_run puts in front of every done message
# (agent_conversation/service.py _terminal_message). A Coder terminal shows
# the answer itself, as it showed it live, without them.
_DONE_PREFIX = re.compile(r'^(Task completed|Agent stopped before completing|'
                          r"Waiting for the user's answer|"
                          r'Agent terminated \(error / provider\)):\s*')


def _render_exchange_html(exchanges):
    """Add task_html/done_html (rendered Markdown) to each exchange row, in
    place, plus answer_html: the done message without its saved prefix. The
    shape the reopen view consumes (chat.js -> showRunReply, and Coder's
    terminal through cliCoderHistory)."""
    for x in (exchanges or []):
        if isinstance(x, dict):
            done = x.get('done_message', '') or ''
            x['task_html'] = md_render(x.get('task', ''))
            x['done_html'] = md_render(done)
            x['answer_html'] = md_render(_DONE_PREFIX.sub('', done))
            # Its questions, as the ask box showed them (container/ask): an
            # option picked comes as that option's HTML, words written as text.
            for a in (x.get('asks') or []):
                if not isinstance(a, dict):
                    continue
                options = [str(o) for o in (a.get('options') or [])]
                a['question_html'] = md_render(str(a.get('question') or ''))
                # For a question asked again (chat.js -> chatAskSaved): its
                # options as the live pop-up has them, and an approval's reason
                # without its command (the pop-up shows that in its own box).
                a['options_html'] = [md_render_inline(o) for o in options]
                if a.get('approve'):
                    a['reason_html'] = md_render(str(a.get('reason') or ''))
                answer = a.get('answer') if isinstance(a.get('answer'), dict) else None
                if answer:
                    pick = answer.get('pick')
                    if isinstance(pick, int) and 1 <= pick <= len(options):
                        a['answer_html'] = md_render_inline(options[pick - 1])
                    else:
                        a['answer_text'] = str(answer.get('text') or '')
    return exchanges or []


def _exchange_videos(exchanges):
    """Add video_url to each exchange row whose run was recorded (`recording`,
    its folder in AutoCua_data/recordings) while that video is still on disk:
    the reopen view (chat.js) shows it in the screen box again. screen.mp4 if
    it is still there (it could not be compressed, or the app closed while it
    was), else the compressed screen_1080p.mp4 (_recording_done). None while
    it is being compressed: it is pushed to its turn when done."""
    for x in (exchanges or []):
        name = str(x.get('recording') or '') if isinstance(x, dict) else ''
        if not re.fullmatch(r'[A-Za-z0-9_-]+', name):    # a folder name, nothing else
            continue
        if name in _compressing:            # its video is pushed to the turn when done
            continue
        for file in ('screen.mp4', 'screen_1080p.mp4'):
            if (data_root() / 'recordings' / name / file).is_file():
                x['video_url'] = f"/api/recordings/{name}/{file}"
                break
    return exchanges or []


def send_web_status_to_frontend(status):
    global webview_window
    if webview_window:
        try:
            if status == "start":
                webview_window.evaluate_js("window.webSearchStart()")
            elif status == "end":
                webview_window.evaluate_js("window.webSearchEnd()")
        except Exception:
            debug_exception("send_web_status_to_frontend")


def _js_escape(text):
    """Escape a string for safe interpolation into a single-quoted JS literal."""
    if text is None:
        return ""
    return (
        str(text)
        .replace('\\', '\\\\')
        .replace("'", "\\'")
        .replace('\n', '\\n')
        .replace('\r', '\\r')
    )


def _js_id(value):
    """A sub-agent id as a JS number literal, or null when it is not a number."""
    try:
        return str(int(value))
    except (TypeError, ValueError, OverflowError):
        return "null"


def send_cli_event_to_frontend(event_type, *args):
    """Forward CLI agent streaming events to the frontend (window.cli*()), and
    the browser / iOS / Android sub-agents' live view to their boxes (window.subAgents)."""
    global webview_window
    if not webview_window:
        return
    try:
        if event_type == "await_start":
            reason = _js_escape(args[0] if args else "")
            webview_window.evaluate_js(f"window.cliAwaitStart && window.cliAwaitStart('{reason}')")
        elif event_type == "await_end":
            webview_window.evaluate_js("window.cliAwaitEnd && window.cliAwaitEnd()")
        elif event_type == "task_start":
            task_id = _js_escape(args[0])
            desc = _js_escape(args[1] if len(args) > 1 else "")
            # The coder's sub-agent id: Computer use shows the coder as a box
            # in the chat. null for a minion, which has none.
            agent_id = _js_id(args[2] if len(args) > 2 else None)
            webview_window.evaluate_js(
                f"window.cliTaskStart && window.cliTaskStart('{task_id}', '{desc}', {agent_id})"
            )
        elif event_type == "task_line":
            task_id = _js_escape(args[0])
            line = _js_escape(args[1] if len(args) > 1 else "")
            stream = _js_escape(args[2] if len(args) > 2 else "out")
            webview_window.evaluate_js(
                f"window.cliTaskLine && window.cliTaskLine('{task_id}', '{line}', '{stream}')"
            )
        elif event_type == "task_end":
            task_id = _js_escape(args[0])
            status = _js_escape(args[1] if len(args) > 1 else "complete")
            raw_summary = args[2] if len(args) > 2 else ""
            summary = _js_escape(raw_summary)
            # The summary IS the coder's done message. Coder shows it under
            # the terminal the moment the run ends, rendered by the same
            # markdown.py pass a reopened chat's done_html gets.
            summary_html = _js_escape(md_render(raw_summary or ""))
            webview_window.evaluate_js(
                f"window.cliTaskEnd && window.cliTaskEnd('{task_id}', '{status}', '{summary}', '{summary_html}')"
            )
        elif event_type == "todo_update":
            task_id = _js_escape(args[0] if len(args) > 0 else "")
            todo_payload = _js_escape(json.dumps(_parse_todo_md(args[1] if len(args) > 1 else "")))
            webview_window.evaluate_js(
                f"window.cliTaskTodo && window.cliTaskTodo('{task_id}', '{todo_payload}')"
            )
        elif event_type == "subagent_start":
            parent_task_id = _js_escape(args[0] if len(args) > 0 else "")
            task_id = _js_escape(args[1] if len(args) > 1 else "")
            query = _js_escape(args[2] if len(args) > 2 else "")
            webview_window.evaluate_js(
                f"window.cliSubagentStart && window.cliSubagentStart('{parent_task_id}', '{task_id}', '{query}')"
            )
        elif event_type == "subagent_end":
            task_id = _js_escape(args[0] if len(args) > 0 else "")
            status = _js_escape(args[1] if len(args) > 1 else "complete")
            summary = _js_escape(args[2] if len(args) > 2 else "")
            webview_window.evaluate_js(
                f"window.cliSubagentEnd && window.cliSubagentEnd('{task_id}', '{status}', '{summary}')"
            )
        elif event_type == "subagent_line":
            task_id = _js_escape(args[0] if len(args) > 0 else "")
            line = _js_escape(args[1] if len(args) > 1 else "")
            stream = _js_escape(args[2] if len(args) > 2 else "out")
            webview_window.evaluate_js(
                f"window.cliSubagentLine && window.cliSubagentLine('{task_id}', '{line}', '{stream}')"
            )
        elif event_type == "pill_web_loading_start":
            task_id = _js_escape(args[0] if len(args) > 0 else "")
            webview_window.evaluate_js(
                f"window.cliPillWebLoadingStart && window.cliPillWebLoadingStart('{task_id}')"
            )
        elif event_type == "pill_web_loading_end":
            task_id = _js_escape(args[0] if len(args) > 0 else "")
            webview_window.evaluate_js(
                f"window.cliPillWebLoadingEnd && window.cliPillWebLoadingEnd('{task_id}')"
            )
        # A browser / iOS / Android sub-agent's box in the chat, keyed by its sub-agent
        # id. Its watcher in the controller relays what the child writes.
        elif event_type == "sub_start":
            agent_id = _js_id(args[0] if len(args) > 0 else None)
            kind = _js_escape(args[1] if len(args) > 1 else "")
            task = _js_escape(args[2] if len(args) > 2 else "")
            webview_window.evaluate_js(
                f"window.subAgents && window.subAgents.start({agent_id}, '{kind}', '{task}')"
            )
        elif event_type == "sub_flow":
            agent_id = _js_id(args[0] if len(args) > 0 else None)
            flow_event = _js_escape(args[1] if len(args) > 1 else "")
            payload = _js_escape(args[2] if len(args) > 2 else "")
            webview_window.evaluate_js(
                f"window.subAgents && window.subAgents.flow({agent_id}, '{flow_event}', '{payload}')"
            )
        elif event_type == "sub_frame":
            agent_id = _js_id(args[0] if len(args) > 0 else None)
            frame = _js_escape(args[1] if len(args) > 1 else "")
            webview_window.evaluate_js(
                f"window.subAgents && window.subAgents.frame({agent_id}, '{frame}')"
            )
        elif event_type == "sub_note":
            # One line of its notes, rendered like the main agent's
            # (send_milestone_to_frontend)
            entries = md_render_notes(args[1] if len(args) > 1 else "")
            if entries:
                agent_id = _js_id(args[0])
                note = _js_escape(entries[0])
                webview_window.evaluate_js(
                    f"window.subAgents && window.subAgents.note({agent_id}, '{note}')"
                )
        elif event_type == "sub_end":
            agent_id = _js_id(args[0] if len(args) > 0 else None)
            status = _js_escape(args[1] if len(args) > 1 else "complete")
            webview_window.evaluate_js(
                f"window.subAgents && window.subAgents.end({agent_id}, '{status}')"
            )
    except Exception:
        debug_exception(f"send_cli_event_to_frontend({event_type})")


def send_shell_status_to_frontend(event, data=None, label=None):
    """Send shell / AppleScript execution status to frontend for terminal animation."""
    global webview_window
    if webview_window:
        try:
            if event == "start":
                escaped_cmd = (data or "").replace('\\', '\\\\').replace("'", "\\'").replace('\n', '\\n').replace('\r', '\\r')
                escaped_label = (label or "Shell").replace("'", "\\'")
                webview_window.evaluate_js(f"window.shellStart('{escaped_cmd}', '{escaped_label}')")
            elif event == "result":
                status = (data or {}).get("status", "success")
                output = (data or {}).get("output", "")
                escaped_output = output.replace('\\', '\\\\').replace("'", "\\'").replace('\n', '\\n').replace('\r', '\\r')
                webview_window.evaluate_js(f"window.shellResult('{status}', '{escaped_output}')")
            elif event == "end":
                webview_window.evaluate_js("window.shellEnd()")
        except Exception:
            debug_exception("send_shell_status_to_frontend")


def send_flow_to_frontend(event, payload=None):
    """Drive the run's tool line (window.toolFlow.onFlow, ui/container/tool_line/tool_line.js)."""
    global webview_window
    if webview_window:
        try:
            ev = str(event).replace("'", "\\'")
            if payload is None:
                webview_window.evaluate_js(f"window.toolFlow && window.toolFlow.onFlow('{ev}')")
            else:
                pj = json.dumps(payload, ensure_ascii=False)
                pj = pj.replace('\\', '\\\\').replace("'", "\\'").replace('\n', '\\n').replace('\r', '\\r')
                webview_window.evaluate_js(f"window.toolFlow && window.toolFlow.onFlow('{ev}', '{pj}')")
        except Exception:
            debug_exception("send_flow_to_frontend")


# =============================================================================
# Agent run
# =============================================================================
@app.route('/api/recordings/<path:name>')
def recording_video(name):
    """A run's video for the screen box (showRunVideo in container/screen).
    send_from_directory keeps the path inside the recordings folder and answers
    range requests, so the player can seek."""
    return send_from_directory(str(data_root() / 'recordings'), name, mimetype='video/mp4')


@app.route('/api/start-agent', methods=['POST'])
def start_agent():
    """Start the agent with the provided provider, model, and task"""
    from flask import request
    return _start_agent_run(request.get_json() or {})


def _set_thinking(provider, model, level):
    """The run's thinking level (llm_manager.set_thinking): the chat box's
    Thinking pick for its model, the lowest level that thinks for every other
    model, and for all of them when nothing was picked. A level the model does
    not list (a page from before a model change) falls back to the lowest."""
    from AutoCua.llm_provider.llm_manager import set_thinking
    try:
        set_thinking(provider, model, level or None)
    except ValueError:
        set_thinking(provider, model, None)


def _start_agent_run(data, via=None, hooks=None):
    """The run behind /api/start-agent, so a task from elsewhere (the Telegram
    bot) starts the same way and the page shows it as a sent message. data:
    the chat box's fields (provider, model, task, session_id, mode, os,
    speed). via: where the task came from, named on the message's pill; the
    page is told the run started (window.remoteRunStarted), since it did not
    send it. hooks: {"text", "cli", "done"}, the caller's own callbacks beside
    the page's (the bot's banner, and its reply to the phone: done(outcome,
    chat session id)). Returns the route's response."""
    global active_agent_stop_event, active_agent_session_id, _latest_run_id, _run_thread

    try:
        hooks = hooks or {}
        if via and _run_thread is not None and _run_thread.is_alive():
            return jsonify({'error': 'AutoCua is busy with another task'}), 409
        # A task from the extension's chat runs beside this one, on a lane of its
        # own (_ext_session_child): its own process, folders and line to Chrome.
        # A question still waiting that the page shows no more (it was
        # reloaded): that run is saved as waiting first, so this task's chat
        # reads it and goes on from there.
        if not via:
            _pause_question(wait=5.0)
        provider = data.get('provider')
        model = data.get('model')
        task = data.get('task')
        req_session_id = data.get('session_id')   # None / "new" / existing chat id

        if not all([provider, model, task]):
            return jsonify({'error': 'Missing provider, model, or task'}), 400
        _set_thinking(provider, model, data.get('thinking'))

        # ── Agent mode: mobile+ios runs the iOS agent, mobile+android the Android
        # agent; anything else = host desktop ──
        agent_mode = (data.get('mode') or 'computer').strip().lower()
        device_os = (data.get('os') or '').strip().lower()
        speed = (data.get('speed') or 'quality').strip().lower()   # ⚡/✨ toggle
        # Agent screen (the chat box's picker, strip_picker.js): Computer use works on
        # a second desktop of its own (AutoCua/agent_screen/windows) or, on a
        # Mac, on a display of its own (AutoCua/agent_screen/mac), so the
        # user keeps their screen, mouse and keyboard. On Linux, on a display
        # of its own too (AutoCua/agent_screen/linux), with the shell, the
        # scan, left_click, right_click, input, typewrite, scroll, hotkey,
        # screenshot and switch_app joined to it: see run_agent.
        agent_screen_asked = (data.get('control') or '').strip().lower() == 'agent_screen'
        agent_screen_run = agent_mode == 'computer' and agent_screen_asked
        # A saved push_screen or app_exchange question's Yes (an approval with no
        # command, so popup.tsx sends its Yes as the task alone): set below, from
        # the chat.
        if agent_screen_run and not (IS_WINDOWS or IS_MAC or IS_LINUX):
            return jsonify({'error': 'Agent screen runs on Windows, macOS and Linux only. '
                                     'Pick Full control to run on this computer.'}), 400
        # The strip's picker in Browser: Headless runs Chrome with no window;
        # Headful, the default, in a window as always. Every headless run
        # takes the one headless Chrome on port 9222 (launch_chrome_impl
        # attaches to a Chrome already there), so there is never a second.
        # In Mobile use, Real device / Simulation needs nothing here: the pick
        # itself connected the phone or started the one simulator or emulator
        # (/api/ios/activate, /api/android/activate), and the run takes that.
        headless = agent_mode == 'browser' and bool(data.get('headless'))
        run_pkg = ('ios' if (agent_mode == 'mobile' and device_os == 'ios')
                   else 'android' if (agent_mode == 'mobile' and device_os == 'android')
                   else 'browser' if agent_mode == 'browser'
                   else PLATFORM_PKG)
        # Every Computer use run is recorded, on a machine that can (not Browser
        # or iOS: their screen box goes once the task is done).
        # Not Agent screen yet: the recorder films the user's screen, where that
        # agent does not work.
        record = agent_mode == 'computer' and run_recorder.supported() and not agent_screen_run
        # The run's package folder — the todo/milestone watchers and resets below
        # must follow the agent that actually runs, not the host desktop package.
        run_pkg_path = get_platform_path(run_pkg)

        api_key = get_provider_api_key(provider)

        # ── Resolve the CHAT session via the conversation service ────────────
        # A freshly minted chat is stamped with its mode right away, so the
        # per-chat lock is correct even if this run never reaches save_run.
        chat_session_id, prior_history = conversation.start_or_resume(
            req_session_id, task,
            agent_mode=agent_mode_for(run_pkg))

        # ── Memory bar: current memory fullness for the MAIN agent, shown against
        # the fixed 300k budget (MemoryTracker.MEMORY_CAP — headroom for the future
        # memory-compression system). Seed from the chat's last saved context size
        # so a reopened chat restores where memory was.
        _sess = conversation.get_session(chat_session_id) or {}
        # This chat was left waiting on a push_screen question, or the Mac's
        # app_exchange one (ask_in_page), and the task is its Yes: this run's
        # push_screen or app_exchange, if it asks that again, is answered Yes at
        # once, so it is not asked twice. Its reason is kept to tell it by.
        _was = (_sess.get("exchanges") or [None])[-1]
        _left = ((_was.get("asks") or [None])[-1]
                 if isinstance(_was, dict) and _was.get("status") == "waiting" else None)
        _reason = str(_left.get("reason") or "").strip() if isinstance(_left, dict) else ""
        take_yes = ([_reason] if agent_screen_run and _reason and _left.get("approve") and not _left.get("command")
                    and not _left.get("answer") and str(task).strip() == "Yes" else [])

        # Per-chat mode lock, coder axis FIRST: a chat owned by Coder never
        # runs the main agent. run_pkg alone can't catch this — coder chats
        # share the desktop PLATFORM_PKG — hence the dedicated agent_mode marker.
        if (_sess.get("agent_mode") or "") == "coder":
            return jsonify({'error': 'This chat is locked to Coder — open a new chat to switch mode'}), 400

        # Per-chat mode lock: a chat that already ran in one mode only accepts
        # that mode (the UI greys the other option; this is the backstop).
        locked_pkg = _sess.get("run_pkg") or ""
        if locked_pkg and locked_pkg != run_pkg:
            locked_label = mode_label_for(locked_pkg)
            return jsonify({'error': f'This chat is locked to {locked_label} — open a new chat to switch mode'}), 400

        # Backstop for legacy UNTAGGED sessions (saved before run_pkg existed —
        # host-desktop runs by construction): never replay their memory into a
        # different agent; start fresh on the same chat thread instead.
        saved_pkg = locked_pkg or (PLATFORM_PKG if _sess else "")
        if prior_history is not None and saved_pkg and saved_pkg != run_pkg:
            prior_history = None

        from AutoCua.memory_compression.memory_tracker import MemoryTracker
        token_tracker = MemoryTracker(initial_context=_sess.get("context_tokens", 0))

        # Memory-bar push — shared factory (Coder builds the identical
        # sender around its own tracker).
        send_token_to_frontend = _make_token_sender(token_tracker)

        active_agent_stop_event = threading.Event()
        active_agent_session_id = str(time.time())   # per-RUN guard
        _latest_run_id = active_agent_session_id
        current_session_id = active_agent_session_id

        def run_agent():
            global _agent_screen_controller
            nonlocal prior_history
            stop_event = active_agent_stop_event

            # Clear stale todo/scratchpad and blank the top-right card immediately;
            # the watchers below repopulate it as soon as the agent writes its plan.
            _reset_todo_file(run_pkg)
            _reset_scratchpad_file(run_pkg)
            send_todo_to_frontend({"objective": "", "tasks": []})

            def run_is_current():
                # False once a newer run started OR the user clicked New chat
                # (/api/new-chat nulls active_agent_session_id) — a stale run's
                # watcher/final pushes must not repaint the freshly reset UI.
                return current_session_id == active_agent_session_id

            def only_if_current(push):
                # EVERY push this run makes to the UI goes through here. The
                # instant Stop (or New chat) is pressed the run id is cleared,
                # but the run itself may be parked in an LLM call and keep
                # emitting for seconds afterwards — screenshots, agent text,
                # tool-chain steps, the memory bar. Once retired, none of it
                # reaches the screen: the user sees nothing more from a session
                # they already ended, and nothing lands on the run they start
                # next.
                def guarded(*args, **kwargs):
                    if run_is_current():
                        push(*args, **kwargs)
                return guarded

            def cli_push(event_type, *args):
                # CLI events need one exception to that rule: the teardown
                # events CLOSE the coder card and unpin the stage, so they must
                # land even for a retired run - otherwise the terminal is stuck
                # mid-run forever. Keyed by task_id, so a stale one is a no-op.
                # A browser / iOS / Android sub-agent's box closes the same way (sub_end),
                # but its id is a small number a newer run can use again, so it
                # stops once a newer run is on (sending it cleared the old boxes).
                if (event_type in ("task_end", "await_end", "subagent_end") or run_is_current()
                        or (event_type == "sub_end" and active_agent_session_id is None)):
                    send_cli_event_to_frontend(event_type, *args)

            def monitor_milestones():
                milestone_path = run_pkg_path / "scratchpad" / "milestone" / "milestone.md"
                last_pos = 0

                while not milestone_path.exists() and not stop_event.is_set():
                    time.sleep(0.5)

                while not stop_event.is_set() and run_is_current():
                    if milestone_path.exists():
                        try:
                            with open(milestone_path, 'r', encoding='utf-8') as f:
                                f.seek(last_pos)
                                new_content = f.read()
                                if new_content:
                                    last_pos = f.tell()
                                    lines = new_content.strip().split('\n')
                                    for line in lines:
                                        if line.strip():
                                            send_milestone_to_frontend(line.strip())
                        except Exception:
                            debug_exception("monitor_milestones")
                    time.sleep(1)

                # Final read to stream any remaining milestones after agent stopped
                if milestone_path.exists() and run_is_current():
                    try:
                        with open(milestone_path, 'r', encoding='utf-8') as f:
                            f.seek(last_pos)
                            new_content = f.read()
                            if new_content:
                                lines = new_content.strip().split('\n')
                                for line in lines:
                                    if line.strip():
                                        send_milestone_to_frontend(line.strip())
                    except Exception:
                        debug_exception("monitor_milestones final read")

            def monitor_todo():
                # todo.md is REWRITTEN on every update (not appended), so re-read
                # the whole file and push it whenever the content changes.
                todo_path = run_pkg_path / "scratchpad" / "todo" / "todo.md"
                last_content = None
                while not stop_event.is_set() and run_is_current():
                    try:
                        if todo_path.exists():
                            content = todo_path.read_text(encoding='utf-8')
                            if content != last_content:
                                last_content = content
                                send_todo_to_frontend(_parse_todo_md(content))
                    except Exception:
                        debug_exception("monitor_todo")
                    time.sleep(0.3)
                # Final read so the terminal state (e.g. all tasks complete) shows.
                try:
                    if todo_path.exists() and run_is_current():
                        content = todo_path.read_text(encoding='utf-8')
                        if content != last_content:
                            send_todo_to_frontend(_parse_todo_md(content))
                except Exception:
                    debug_exception("monitor_todo final read")

            # Outcome reported back to the web UI.
            run_outcome = {"status": "success", "message": ""}
            agent = None  # bound below; kept defined so the finally save is safe
            recorder = None
            try:
                # The recording: from the moment the task is sent. Inside the
                # try, so the finally below always ends the video.
                if record:
                    recorder = run_recorder.start(
                        webview_window, 'browser' if run_pkg == 'browser' else 'computer',
                        on_done=_recording_done(current_session_id, chat_session_id))
                    if recorder:
                        _run_recorders[current_session_id] = recorder
                        # Stop or New chat came before the recorder was up:
                        # end its video at the click, as they do once it is.
                        if not run_is_current():
                            _stop_run_recording(current_session_id, tail=1.0)
                # Desktop says an agent is driving: lavender cursor + edge glow.
                # Computer use only — browser and iOS runs don't drive this desktop.
                # Inside the try, so the finally below always takes it back —
                # on completion, on error, and on Stop.
                # Not Agent screen: that agent does not drive this desktop.
                if run_pkg == PLATFORM_PKG and not agent_screen_run:
                    agent_glow.start()
                # The browser and Android agents are Rust extensions
                # (AutoCua/browser/agent and AutoCua/android/agent hold .rs, not .py):
                # their AgentService is re-exported from the package facade. iOS
                # is agent/iphone_use (Rust too, under its old name). Computer use
                # is AutoCua/computer, one agent for macOS, Windows and Linux.
                AgentService = importlib.import_module(
                    "AutoCua.browser.agent" if run_pkg == 'browser'
                    else "AutoCua.android.agent" if run_pkg == 'android'
                    else "AutoCua.ios.agent.iphone_use.service" if run_pkg == 'ios'
                    else "AutoCua.computer.service"
                ).AgentService

                # Browser: Google Chrome is never downloaded (utils/chrome.py),
                # so a run without it stops here, saying so, before any agent starts.
                if run_pkg == 'browser':
                    from AutoCua.utils.chrome import MISSING as CHROME_MISSING, ensure_chrome
                    if ensure_chrome() is None:
                        raise RuntimeError(CHROME_MISSING)

                # Android: the phone the chat box's pick connected, the way its
                # toggle said. Its helper is normally still up (this answers at
                # once); a phone gone since stops the run in seconds with why,
                # not after the scanner's minute-long wait for a phone.
                if run_pkg == 'android':
                    from AutoCua.android_connector.session import APP_WAIT, android_session
                    phone = android_session.activate(android_session.phone, wait=APP_WAIT,
                                                     link=android_session.link)
                    if not phone.get("ok"):
                        raise RuntimeError(f"📱 Android connection failed: {phone.get('error')}")

                # The page's pushes, and the caller's own beside them (hooks).
                page_text = only_if_current(send_text_to_frontend)

                def text_push(text):
                    page_text(text)
                    if hooks.get("text"):
                        hooks["text"](text)

                def cli_push_all(event_type, *args):
                    cli_push(event_type, *args)
                    if hooks.get("cli"):
                        hooks["cli"](event_type, *args)

                # The question the user left waiting (_pause_question): the run
                # is saved as waiting with it, not as stopped (run_outcome below).
                left_question = []
                # This run's questions and the answers, saved with it (save_run
                # asks=) so a reopened chat shows them as they were (chat.js).
                run_asks = []

                def ask_in_page(tool, question, options, command="", done=None):
                    """The browser agent's user_choice / ask_user (controller/view.rs
                    ask_user), Computer use's ask_user on the Agent screen of the
                    Mac, of Windows and of Linux (mac/, windows/ and
                    linux/controller/view.py), asked
                    as the browser agent's ask_user, push_screen on Windows' Agent
                    screen and on Linux's (its Yes or No, then on Linux its
                    Done), and app_exchange on the Mac's
                    (its Yes or No, then its Done): the question in the pop-up in
                    the strip above the chat box (chat_input/popup), and the run
                    held, with no time
                    limit, until the user answers there (/api/user-answer). Returns
                    (row picked, text); None once the run is stopped; "paused" once
                    the user left the question waiting (New chat, another chat,
                    the app closing): the chat then asks it again when opened
                    (chat.js), and the answer is its next request."""
                    global _question
                    # app_exchange (the Mac's Agent screen, mac/controller/view.py). Its first question is an
                    # approval with no command, as push_screen's: its reason with Yes and No, and a Yes said
                    # already in this chat's saved question answers it at once (`take_yes`). Its second has
                    # the one option Done and shows no pop-up: the app is on the user's own screen by then,
                    # and Done, in the strip above the chat box (live_view.js exchangeDone), is the answer.
                    exchange = tool == "app_exchange"
                    # push_screen on Linux's Agent screen (linux/controller/view.py) has such a second
                    # question too: the Agent screen is with the user by then. The page shows it to them, as
                    # big as their screen (live_view.js screenHands; the window goes full screen for it), takes
                    # their mouse and keyboard to it (/api/agent_screen/hands), and its white button is Done.
                    hands = tool == "push_screen" and list(options) == ["Done"]
                    shown = "screenHands" if hands else "exchangeDone"
                    if hands or (exchange and list(options) == ["Done"]):
                        waiting = {"event": threading.Event(), "answer": None, "paused": False, "stop": stop_event}
                        with _question_lock:
                            _question = waiting
                        if webview_window and run_is_current():
                            webview_window.evaluate_js(f"window.{shown} && window.{shown}(true)")
                            if hands and hasattr(webview_window, "full_screen"):
                                webview_window.full_screen(True)
                        try:
                            while not stop_event.is_set():
                                if waiting["event"].wait(0.05):
                                    return waiting["answer"]
                                # "Click when done", the button on their own screen (agent_screen/mac/done_bar.rs)
                                if done is not None and done.is_set():
                                    return (1, "Done")
                            if waiting["paused"]:
                                # Left while the app was with them: the chat, opened, asks its Yes or No again.
                                run_asks.append({"question": question, "options": ["Yes", "No"], "answer": None,
                                                 "approve": True, "reason": question, "command": ""})
                                left_question.append(question + "\n\n1. Yes\n2. No")
                                return "paused"
                            return None
                        finally:
                            with _question_lock:
                                if _question is waiting:
                                    _question = None
                            if webview_window:
                                webview_window.evaluate_js(f"window.{shown} && window.{shown}(false)")
                                if hands and hasattr(webview_window, "full_screen"):
                                    webview_window.full_screen(False)
                    if exchange:
                        said = bool(take_yes) and question.strip() == take_yes[0]
                        take_yes.clear()
                        if said:
                            return (1, "Yes")
                    # push_screen (Windows' Agent screen, windows/controller/view.py): asked as an approval with
                    # no command, its reason with Yes and No. Yes is the answer: the tool then puts the user's
                    # real screen on the Agent screen itself. Said Yes to already, in this chat's saved question
                    # (`take_yes`), and this run's first push asks just that: no pop-up, and nothing kept, as
                    # the page shows none. A first push that asks something else is asked.
                    push = tool == "push_screen"
                    if push:
                        said_yes = bool(take_yes) and question.strip() == take_yes[0]
                        take_yes.clear()
                        if said_yes:
                            return (1, "Yes")
                    waiting = {"event": threading.Event(), "answer": None, "paused": False, "stop": stop_event}
                    # As the chat keeps it: a command, when one is asked about, under its reason.
                    kept = question + (f"\n\n```\n{command}\n```" if command else "")
                    asked = {"question": kept, "options": list(options), "answer": None}
                    # An approval keeps its parts apart too, so a chat reopened on
                    # it asks it again in the same pop-up (chat.js -> chatAskSaved):
                    # its reason, its command, Yes and No.
                    if push or exchange:
                        asked.update({"approve": True, "reason": question, "command": command})
                    run_asks.append(asked)
                    with _question_lock:
                        _question = waiting
                    # An approval: its reason, with Yes and No (popup.tsx)
                    box = {"question": md_render(question), "options": [md_render_inline(o) for o in options],
                           "approve": push or exchange,
                           "command": command}
                    if webview_window and run_is_current():
                        webview_window.evaluate_js(f"window.showUserChoice && window.showUserChoice({json.dumps(box)})")
                    try:
                        while not stop_event.is_set():
                            if waiting["event"].wait(0.25):
                                pick, text = waiting["answer"]
                                asked["answer"] = {"pick": pick, "text": text}
                                return waiting["answer"]
                        if waiting["paused"]:
                            listed = "".join(f"\n{n}. {o}" for n, o in enumerate(options, 1))
                            left_question.append(kept + ("\n" + listed if listed else ""))
                            return "paused"
                        return None
                    finally:
                        with _question_lock:
                            if _question is waiting:
                                _question = None

                # Linux's Agent screen (AutoCua/agent_screen/linux) is made here and
                # its first picture shown in the page (the screen box, then LIVE).
                # The shell, the scan, left_click, right_click, input, typewrite,
                # scroll, hotkey and screenshot are joined to it: all of the
                # controller's own screen tools, so none of them acts on the
                # user's own screen in such a run. switch_app is a tool of that
                # screen alone: it brings one of its windows on top. So are
                # push_screen and ask_user, which reach the user (ask_in_page).
                if agent_screen_run and IS_LINUX:
                    import base64
                    from AutoCua.agent_screen.linux.service import agent_screen
                    picture = io.BytesIO()
                    agent_screen().shot().save(picture, "JPEG", quality=72)
                    only_if_current(send_image_to_frontend)(base64.b64encode(picture.getvalue()).decode())

                # Computer use → Daisy chain (os "daisy", sent the way Mobile use
                # sends its device): the phone sub-agents are reachable. This PC,
                # and every Telegram task, lists them offline. Computer use only
                # (run_pkg is the host's package): the other agents have no flag.
                # Agent screen rides the same way (control: 'agent_screen' or 'full').
                daisy = ({"daisy_chain": device_os == "daisy", "control": "agent_screen" if agent_screen_run else "full"}
                         if run_pkg == PLATFORM_PKG else {})

                # The chat's last run may still write its last screenshots
                # as text, and this run goes on from them. Waited for in here, where
                # Stop and New chat already reach this run.
                if _wait_images(chat_session_id, stop_event):
                    prior_history = conversation._read_session(chat_session_id) or prior_history

                agent = AgentService(
                    provider=provider,
                    model=model,
                    frontend_callback=only_if_current(send_image_to_frontend),
                    text_callback=text_push,
                    web_callback=only_if_current(send_web_status_to_frontend),
                    shell_callback=only_if_current(send_shell_status_to_frontend),
                    cli_callback=cli_push_all,
                    tool_callback=only_if_current(send_flow_to_frontend),
                    token_callback=only_if_current(send_token_to_frontend),
                    api_key=api_key,
                    stop_event=stop_event,
                    prior_history=prior_history,   # None for a fresh chat
                    speed=speed,                   # ⚡ fast / ✨ quality (all platforms)
                    **daisy,
                    # Browser only: the strip's Headless (Chrome with no window).
                    **({"headless": True} if headless else {}),
                    # Browser only (the chat box's; the extension's chat runs
                    # its own, _ext_session_run): user_choice and ask_user, which
                    # wait for the user. No other run gets them (nobody to answer).
                    **({"ask_callback": ask_in_page} if run_pkg == 'browser' else {}),
                )
                # The page shows the phone in the iOS agent's box: no phone window
                if run_pkg == 'mac':
                    agent.phone_window = False
                # The Agent screen, the Mac's, Windows' and Linux's: ask_user asks the user
                # in the chat box, as the browser agent's ask_user (mac/, windows/ and
                # linux/controller/view.py). Windows' and Linux's push_screen asks Yes or No
                # in the same box as the browser's questions (Linux's then waits for Done),
                # and the Mac's app_exchange asks Yes or No the same way, and then waits for Done.
                if run_pkg in ('mac', 'windows', 'linux') and agent_screen_run:
                    agent.controller.ask = ask_in_page
                # The Mac's Agent screen: an app of the user's that is lent to the agent
                # (app_exchange take) has a Take back button in the page while the run goes.
                if run_pkg == 'mac' and agent_screen_run:
                    _agent_screen_controller = agent.controller

                # Browser: Chrome came up maximised during the construction
                # above and took the screen with it. Hand the front back to the
                # app — see raise_app_window for why that is safe here.
                # A headless Chrome has no window to take it.
                if run_pkg == 'browser' and not headless:
                    raise_app_window()

                monitor_thread = threading.Thread(target=monitor_milestones)
                monitor_thread.daemon = True
                monitor_thread.start()

                todo_thread = threading.Thread(target=monitor_todo)
                todo_thread.daemon = True
                todo_thread.start()

                # Training data: tag this run's episode with the chat it belongs
                # to, so the follow-up tasks of one chat can be put back together.
                data_extraction.chat_id = chat_session_id
                run_outcome = agent.process_request(task)
                if not isinstance(run_outcome, dict):
                    run_outcome = {"status": "success", "message": ""}
                if left_question:
                    run_outcome = {"status": "waiting", "message": left_question[-1]}

            except Exception as agent_exc:
                debug_exception("run_agent")
                run_outcome = {"status": "error", "message": str(agent_exc)}
            finally:
                data_extraction.chat_id = None
                stop_event.set()
                agent_glow.stop()   # desktop back to normal, whatever happened
                # This run's Take back is over (a newer run's controller is left alone).
                if _agent_screen_controller is not None and _agent_screen_controller is getattr(agent, "controller", None):
                    _agent_screen_controller = None

                # ── Persist this run via the conversation service ───────────
                # Runs for BOTH completion and stop, and BEFORE the window guard,
                # so memory is saved even if the window closed or a newer run
                # superseded this one. agent may be None if construction failed.
                # A run that made no steps of its own (its start failed: no
                # agent, or none kept) saves the chat's earlier steps back, so
                # a reopened chat keeps its memory, not just the ending note.
                steps = getattr(agent, "assistant_messages", None)
                results = getattr(agent, "tool_responses", None)
                if not steps and isinstance(prior_history, dict):
                    steps = prior_history.get("assistant_messages")
                    results = prior_history.get("tool_responses")
                try:
                    conversation.save_run(
                        chat_session_id,
                        steps,
                        results,
                        run_outcome.get("status", "success"),
                        run_outcome.get("message", "") or "",
                        task,
                        getattr(agent, "last_messages", None),  # exact payload -> true memory log
                        context_tokens=token_tracker.current,   # latest context size for the bar
                        context_cap=token_tracker.cap,          # fixed 300k memory budget
                        run_pkg=run_pkg,                        # which agent produced this memory
                        agent_mode=agent_mode_for(run_pkg),     # per-chat lock
                        sub_agent_last_id=getattr(agent, "sub_agent_last_id", None),  # ids keep counting
                        recording=recorder.path.name if recorder else None,  # its video, for reopen
                        tabs=getattr(agent, "tabs", None),  # browser: its tabs, for the next request
                        asks=run_asks or None,              # its questions + answers, for reopen
                    )
                except Exception:
                    debug_exception("persist chat session on finish")
                # Its last screenshots still become text, beside the end below.
                images = getattr(agent, "images", None)
                if images:
                    _after_run(chat_session_id, _finish_images, chat_session_id, images, steps)

                if webview_window and current_session_id == active_agent_session_id:
                    try:
                        status = run_outcome.get("status", "success")
                        message = run_outcome.get("message", "") or ""
                        if status == "success":
                            webview_window.evaluate_js("window.agentComplete()")
                        else:
                            # Surface the real reason instead of a silent "complete".
                            prefix = "❌ Error: " if status == "error" else "⚠️ Stopped without completing: "
                            reason = prefix + message if message else prefix.strip()
                            webview_window.evaluate_js(
                                f"window.agentError('{_js_escape(reason)}')"
                            )
                    except Exception:
                        debug_exception("signaling agent completion")

                    # The run's reply in the bottom container, like a chat: the
                    # done message, or why the run ended. It takes the place of
                    # the tool chain and tracking progress until the next run.
                    try:
                        status = run_outcome.get("status", "success")
                        message = run_outcome.get("message", "") or ""
                        if status == "success":
                            reply = message or "Done."
                        else:
                            reply = ("Error: " if status == "error" else "Stopped without completing: ") + message
                        webview_window.evaluate_js(
                            f"window.showRunReply && window.showRunReply("
                            f"'{_js_escape(md_render(reply))}', '{_js_escape(status)}')")
                    except Exception:
                        debug_exception("show run reply")

                # The caller's own ending (the Telegram bot's reply to the
                # phone), whatever happened to the run.
                if hooks.get("done"):
                    try:
                        hooks["done"](run_outcome, chat_session_id)
                    except Exception:
                        debug_exception("run done hook")

                # Last, so the video ends on the run's final UI (the done
                # reply); the tail gives it time to paint.
                # Already stopped if Stop or New chat retired this run.
                if recorder:
                    _run_recorders.pop(current_session_id, None)
                    recorder.stop(tail=2.0)

        thread = threading.Thread(target=run_agent)
        thread.daemon = True
        thread.start()
        _run_thread = thread

        if via and webview_window:
            # The page did not send this task: it shows it as a sent message,
            # with where it came from over it, and the run as started.
            info = json.dumps({"task": task, "mode": agent_mode, "os": device_os or None, "speed": speed,
                               "session_id": chat_session_id, "run_id": current_session_id, "via": via,
                               "control": "agent_screen" if agent_screen_run else "full"},
                              ensure_ascii=False)
            try:
                webview_window.evaluate_js(f"window.remoteRunStarted && window.remoteRunStarted('{_js_escape(info)}')")
            except Exception:
                debug_exception("remote run started push")

        # Return the chat session id so a brand-new chat's id reaches the frontend,
        # and the run's id: its video finds its turn in the chat by it. `control`
        # says where the run works: on the Agent screen the page
        # marks the tool box LIVE (container/screen/live_view.js).
        return jsonify({'status': 'started', 'session_id': chat_session_id, 'run_id': current_session_id,
                        'control': 'agent_screen' if agent_screen_run else 'full'})

    except Exception as e:
        debug_exception("start_agent API")
        return jsonify({'error': error_text(e)}), 500


def start_run_from_telegram(task, provider, model, session_id=None, text_callback=None, cli_callback=None,
                            on_done=None):
    """A task from the Telegram bot (remote_connection/telegram/service.py),
    run and shown exactly as a message sent from the chat box, with "sent
    via: Telegram" over it. session_id: the chat to go on with, None for a new
    one. text_callback and cli_callback feed the bot's desktop banner;
    on_done(outcome, chat session id) is its reply to the phone. Returns
    (status code, the response's fields): 'started' with session_id and
    run_id, or 'error' (409 while the app runs another task)."""
    with app.app_context():
        # Always This PC (os "thispc"): the phone sub-agents are off.
        resp = _start_agent_run(
            {"provider": provider, "model": model, "task": task, "session_id": session_id or "new",
             "mode": "computer", "os": "thispc", "speed": "quality"},
            via="telegram",
            hooks={"text": text_callback, "cli": cli_callback, "done": on_done})
    body, code = resp if isinstance(resp, tuple) else (resp, 200)
    return code, body.get_json()


def _make_token_sender(token_tracker):
    """Build the per-run memory-bar push around one MemoryTracker — the closure
    moved verbatim from /api/start-agent so Coder drives the EXACT same
    updateMemoryBar pipe with its own tracker."""
    def send_token_to_frontend(usage):
        # Cosmetic gauge ONLY — updates the visual memory bar each LLM call.
        # It never gates the agent: the run does not stop when the bar fills
        # (the agent keeps working past 300k / 1M); the bar just reads full.
        global webview_window
        if not webview_window:
            return
        try:
            # Memory-compression indicator events ride the same pipe as the
            # token usage: {"memory_compression": "start"|"end"} makes the
            # memory ring's arc breathe while the background handoff compression runs.
            mc = (usage or {}).get("memory_compression")
            if mc:
                fn = "memoryCompressionStart" if mc == "start" else "memoryCompressionEnd"
                webview_window.evaluate_js(f"window.{fn} && window.{fn}()")
                return
            p = token_tracker.record(usage)
            webview_window.evaluate_js(
                f"window.updateMemoryBar && window.updateMemoryBar({p['used']}, {p['cap']})"
            )
        except Exception:
            debug_exception("send_token_to_frontend")
    return send_token_to_frontend


# ── Coder conversation channel ───────────────────────────────────────────────
# The coder runs as a SUBPROCESS (argv-only), so a coder chat's conversation
# crosses the process boundary through ONE JSON file: the seed is written here
# before the spawn, the coder rewrites the file atomically after every step,
# and run_coder reads it back for conversation.save_run. It lives OUTSIDE any
# scratchpad/ folder — those are wiped on app start AND on every main-agent
# construction, and this must survive both for the life of the run.
def _coder_history_dir() -> Path:
    return app_data_dir() / "cli_shell_history"


def _new_coder_history_file() -> Path:
    d = _coder_history_dir()
    d.mkdir(parents=True, exist_ok=True)
    # uuid suffix: a double-send landing in the same millisecond must never
    # share (and cross-clobber) one channel file.
    return d / f"history_{int(time.time() * 1000)}_{uuid.uuid4().hex[:8]}.json"


def _write_coder_seed(path: Path, task: str, prior_history, manual_block: str = "") -> dict:
    """Write the coder's seed (the chat's saved history, or empty lists for a
    fresh chat). Returns the seed dict — run_coder's fallback if the file can't
    be read back (e.g. the run died before its first snapshot)."""
    seed = {
        "task": (prior_history or {}).get("task") or task,
        "assistant_messages": list((prior_history or {}).get("assistant_messages") or []),
        "tool_responses": list((prior_history or {}).get("tool_responses") or []),
        "last_messages": None,
    }
    if manual_block:
        # consumed once by the coder's _load_seed; its snapshots never echo the
        # key back, so a record can't be delivered twice
        seed["manual_mode"] = manual_block
    try:
        with open(path, "w", encoding="utf-8") as fh:
            json.dump(seed, fh, ensure_ascii=False)
    except Exception:
        debug_exception("write coder history seed")
    return seed


def _read_coder_history(path: Path):
    """The coder's latest snapshot, or None. The coder rewrites via tmp +
    os.replace, so a torn read can't happen — None means no snapshot landed."""
    try:
        with open(path, "r", encoding="utf-8") as fh:
            data = json.load(fh)
        return data if isinstance(data, dict) else None
    except Exception:
        return None


# PID of the coder subprocess driving the LIVE Coder run. /api/stop-agent
# kills this tree the instant Stop is pressed - it has to happen while the coder
# is still alive, because a process tree is resolved THROUGH the parent.
_active_coder_pids = []


def _live_cli_pids(controller) -> list:
    """PIDs of the coder subprocesses the controller is tracking right now."""
    pids = []
    try:
        for entry in list(getattr(controller, "_cli_tasks", None) or []):
            proc = entry.get("subprocess")
            if proc is not None and proc.poll() is None:
                pids.append(proc.pid)
    except Exception:
        debug_exception("read cli pids")
    return pids


def _kill_process_trees(pids) -> None:
    """Kill each pid AND everything it spawned.

    The coder runs minions as its OWN child processes, so terminating the coder
    leaves them orphaned and still working. taskkill /T walks the tree on
    Windows; killpg does the same on POSIX (the coder is started in its own
    process group - mac/controller/view.py passes start_new_session=True).
    Best-effort and idempotent: on a normal finish the tree is already gone and
    every call below is a no-op.

    NEVER signals our own process group. That is not paranoia: the coder used to
    be spawned WITHOUT start_new_session, so it inherited our group, getpgid()
    resolved to the app's own pgid, and pressing Stop SIGKILLed the entire
    application instead of the agent. The spawn is fixed, but a SIGKILL aimed at
    ourselves is unrecoverable and untraceable - so it is refused here too, and
    the caller is left with a dead-obvious log line rather than a dead app.
    """
    own_pgid = None if IS_WINDOWS else os.getpgrp()
    own_pid = os.getpid()
    for pid in pids or []:
        try:
            if not pid or int(pid) <= 0 or int(pid) == own_pid:
                debug_log(f"refusing to kill pid {pid!r} - not a child", "ERROR")
                continue
            if IS_WINDOWS:
                subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"],
                               capture_output=True, timeout=10)
            else:
                pgid = os.getpgid(pid)
                if pgid == own_pgid:
                    # Shares OUR group -> killpg would take the app with it. Fall
                    # back to killing just this process; any children it spawned
                    # are in the same group and cannot be reached safely.
                    debug_log(f"pid {pid} shares our process group ({pgid}) - "
                              f"killing it alone, NOT the group", "ERROR")
                    os.kill(pid, signal.SIGKILL)
                    continue
                os.killpg(pgid, signal.SIGKILL)
        except Exception:
            pass


def _start_idle_bridge() -> None:
    """The app's own line to the AutoCua extension (browser/connector/bridge.rs
    idle_bridge_start), open for as long as the app is, runs or no runs: the
    line the extension's chat panel talks to the app on. Its Scan button saves
    a scan under debug/ through it too when no run is on, so the button works
    whenever the app is open, not only with test.command. On a thread of its
    own: a checkout's first import builds the Rust crate. The thread then
    serves the extension's chat for the app's life (_serve_extension_chats)."""
    try:
        from AutoCua.browser.agent import idle_bridge_start
        idle_bridge_start()
    except Exception:
        debug_exception("idle bridge start")
        return
    _serve_extension_chats()


def _serve_extension_chats() -> None:
    """The extension's chat panel (AutoCuaBridge/sidepanel.js): each request
    the app's line took (browser/connector/bridge.rs idle_bridge_requests) is
    answered here (idle_bridge_answer). `models`: the panel's provider and
    model menus (_extension_models). `chat`: a task, run as the extension's
    own session (_run_extension_chat), never as an app chat. `key`: an API
    key typed in at the panel's Insert key, or Google's Vertex project and
    region, or either deleted with its bin (_extension_key). `status`: the
    panel's look at its task while it runs and once it ended, and its History:
    the extension's saved chats, and one of them to show again
    (_extension_status). `stop`: the panel's Stop (_extension_stop). A look
    every quarter second."""
    from AutoCua.browser.agent import idle_bridge_requests, idle_bridge_answer
    while True:
        try:
            for req in idle_bridge_requests():
                kind = req.get("type")
                if kind == "models":
                    # On a thread: GitHub Copilot's list can take seconds, and
                    # the panel's Stop must not wait for it.
                    threading.Thread(target=lambda id=req.get("id"): idle_bridge_answer(id, result=_extension_models()),
                                     daemon=True).start()
                elif kind == "key":
                    try:
                        idle_bridge_answer(req.get("id"), result=_extension_key(req))
                    except ValueError as e:
                        idle_bridge_answer(req.get("id"), error=str(e))
                    except Exception:
                        debug_exception("extension key")
                        idle_bridge_answer(req.get("id"), error="the app could not save the key")
                elif kind == "status":
                    try:
                        idle_bridge_answer(req.get("id"), result=_extension_status(req))
                    except ValueError as e:
                        idle_bridge_answer(req.get("id"), error=str(e))
                elif kind == "stop":
                    idle_bridge_answer(req.get("id"), result=_extension_stop(req))
                elif kind == "chat":
                    _run_extension_chat(req, idle_bridge_answer)
                else:
                    idle_bridge_answer(req.get("id"), error="unknown request")
        except Exception:
            debug_exception("extension chat")
        time.sleep(0.25)


def _extension_models():
    """The panel's menus: every provider as the app's own picker lists it
    (get_llm_providers), `ready` when it can run (its key saved; Ollama needs
    none; GitHub Copilot when it has no `problem`), `has_key` when a key is
    saved (the panel's bin), Ollama's
    `online` (the panel's green dot) or not (orange), and the app's current
    pick, which the panel starts on. Google has two ways in, and either makes
    it ready: its key, and `vertex`, the project and region of the Settings'
    GCP Vertex (None when not set), which its "-vertex" models run on; `ready`
    on each of its models says whether its own way in is saved."""
    keys = read_api_keys()
    try:
        from AutoCua.llm_provider.ollama import service as ollama
        online = bool(ollama.reachable())
    except Exception:
        online = False
    providers = []
    for p in get_llm_providers():
        pid = p.get('id')
        has_key = bool(keys.get(PROVIDER_KEY_MAP.get(pid, ''), ''))
        entry = dict(p, ready=(pid in KEYLESS_PROVIDERS and not p.get('problem')) or has_key, has_key=has_key)
        if pid == 'ollama':
            entry['online'] = online
        if pid == 'google':
            project = keys.get('VERTEX_PROJECT_ID', '')
            entry.update(
                ready=has_key or bool(project),
                vertex={'project_id': project, 'location': keys.get('VERTEX_LOCATION', '') or 'global'} if project else None,
                models=[dict(m, ready=bool(project) if m['id'].endswith('-vertex') else has_key) for m in p['models']])
        providers.append(entry)
    sel = read_settings()
    return {"providers": providers, "current": {"provider": sel.get('provider'), "model": sel.get('model')}}


def _extension_key(req):
    """The panel's Insert key: that provider's API key into the .env, one
    line, as the Settings panel's Save does (save_api_key); with `delete`,
    the panel's bin: the key out of it, as the Settings bin does
    (delete_api_key). With `vertex`, Google's project and region in place of
    its key, as the Settings' GCP Vertex saves them (save_vertex_config).
    ValueError says what is wrong with the request."""
    env_name = PROVIDER_KEY_MAP.get(req.get("provider"))
    if not env_name:
        raise ValueError("unknown provider")
    vertex = req.get("vertex")
    if vertex and req.get("provider") != "google":
        raise ValueError("only Google has Vertex")
    if req.get("delete") is True:
        set_env({'VERTEX_PROJECT_ID': '', 'VERTEX_LOCATION': ''} if vertex else {env_name: ''})
        return {"status": "deleted"}
    if vertex:
        project = str(vertex.get("project_id") or "").strip()
        if not project:
            raise ValueError("the project ID is empty")
        set_env({'VERTEX_PROJECT_ID': project,
                 'VERTEX_LOCATION': str(vertex.get("location") or "").strip() or 'global'})
        return {"status": "saved"}
    key = str(req.get("key") or "").strip()
    if not key:
        raise ValueError("the key is empty")
    set_env({env_name: key})
    return {"status": "saved"}


# The extension's chat (AutoCuaBridge side panel) has sessions of its own,
# never the app's chats: nothing of them shows in the app window or goes into
# its chat list (owner, 2026-12-09: "a different session, don't mix it up").
# Each is saved in the app's chat store (conversation), as an app chat is,
# marked as the extension's (_EXT_MODE, its agent_mode): the app's chat list
# leaves them out (list_chats), and the panel's History lists them alone
# (_extension_status). Titled with its first message, as the store titles a
# chat. The panel sends its session's id with each message, starts a new one
# with its New chat, and goes back to one from its History.
_EXT_MODE = "extension"
# Their tasks, by session, for as long as the app is open: {"run": the last
# task's}. The last few used are kept (_EXT_SESSIONS_KEPT): only a panel's
# current task is looked at.
_ext_sessions = {}
_EXT_SESSIONS_KEPT = 10
# Chats whose last run is over while its last screenshots still become text
# (_finish_images): the thread that ends with that, by chat id.
_late_images = {}


def _after_run(sid, work, *args):
    """What is left to do for a chat once its run's end is told: `work`, on a
    thread its next message waits for (_wait_images)."""
    late = threading.Thread(target=work, args=args, daemon=True)
    late.start()
    _late_images[sid] = late


def _finish_images(sid, images, steps):
    """After a run, with its end told and its chat saved: the last
    screenshots still become text (AutoCua/image_to_text), and the text goes
    into the saved chat's steps."""
    try:
        before = list(steps or [])
        if not before or not images.finish(steps):
            return
        history = conversation._read_session(sid) or {}
        saved = history.get("assistant_messages") or []
        if saved[:len(before)] == before:  # this run's steps are still in it
            saved[:len(before)] = steps
            conversation._write_session(sid, history)
    except Exception:
        debug_exception("last screenshots as text")


def _wait_images(sid, stop=None):
    """Before a chat goes on: what its last run still writes into it, for 5 s at
    most (the panel gives up on an answer after 10) and not past a `stop`. True
    when there was something: the chat has to be read after it."""
    late, end = _late_images.get(sid), time.time() + 5
    while late and late.is_alive() and time.time() < end and not (stop and stop.is_set()):
        late.join(0.1)
    return late is not None


_ext_lock = threading.Lock()
# The extension's task running now, if one is: the thread that looks after its
# process (_ext_session_child).
_ext_thread = None
# The extension's tasks, numbered as they start: a session's task carries its
# number in its "run" ({seq, running, task, stop, stopped, outcome, tools,
# tool_n, memory, compressing, meta}), and the panel takes only its own task's
# ending. _ext_current is the session of the task running now, or of the last
# one.
_ext_seq = 0
_ext_current = None


def _ext_running() -> bool:
    return _ext_thread is not None and _ext_thread.is_alive()


def _ext_chat(sid):
    """The extension's saved chat with this id, as the store gives a chat
    (conversation.get_session), or None: no such chat, or one of the app's,
    which the panel never goes on in nor shows."""
    if not isinstance(sid, str) or not sid:
        return None
    data = conversation.get_session(sid)
    return data if data and data.get("agent_mode") == _EXT_MODE else None


def _run_extension_chat(req, answer) -> None:
    """One task from the extension's chat panel: run in the extension's own
    session (_ext_session_run), the saved chat its `session_id` names or a new
    one, on the provider and model picked in the panel (the app's own pick
    when the panel has none) and the speed picked in its strip. Answered with
    the session's id, which the panel's next message sends back, and the
    task's number, which its `status` answers carry. It runs in a process of
    its own (_ext_session_child), beside the app's runs and their sub-agents:
    one panel task at a time, refused while one runs."""
    global _ext_thread, _ext_seq, _ext_current
    rid = req.get("id")
    task = str(req.get("text") or "").strip()
    pick = req if req.get("provider") and req.get("model") else read_settings()
    if not task:
        answer(rid, error="the message is empty")
        return
    if not pick.get('provider') or not pick.get('model'):
        answer(rid, error="pick a provider and a model first")
        return
    _wait_images(req.get("session_id"))
    with _ext_lock:
        if _ext_running():
            answer(rid, error="a task is running now: try again when it ends")
            return
        # The chat it goes on in, with the agent's memory and tabs from there,
        # or a new one, in the store at once (titled with this message), so
        # History has it while it runs.
        try:
            saved = _ext_chat(req.get("session_id"))
            sid, prior = conversation.start_or_resume(
                saved["id"] if saved else None, task, agent_mode=_EXT_MODE)
        except Exception:
            debug_exception("extension chat store")
            answer(rid, error="the app could not open its chats")
            return
        _ext_sessions.pop(sid, None)
        _ext_sessions[sid] = {}   # the last used goes last
        while len(_ext_sessions) > _EXT_SESSIONS_KEPT:
            _ext_sessions.pop(next(iter(_ext_sessions)))
        _ext_seq += 1
        # `turn`: the chat's saved turns before this task, whose own is saved at its end.
        run = {"seq": _ext_seq, "running": True, "task": task,
               "stop": threading.Event(), "stopped": False, "outcome": None,
               "tools": [], "tool_n": 0, "memory": None, "compressing": False,
               "meta": None, "turn": len((saved or {}).get("exchanges") or [])}
        _ext_sessions[sid]["run"] = run
        _ext_current = sid
        _ext_thread = threading.Thread(
            target=_ext_session_child, daemon=True,
            args=(sid, pick['provider'], pick['model'], task,
                  "fast" if req.get("speed") == "fast" else "quality", run,
                  prior, (saved or {}).get("context_tokens") or 0, req.get('thinking')))
        _ext_thread.start()
    answer(rid, result={"status": "started", "session_id": sid, "seq": run["seq"]})


def _ext_reply(status, message):
    """What the panel shows when its task ends, in the words the app's reply
    has (run_agent's end): the answer, else "Done."; the question a task left
    waiting (its user_choice or ask_user), whose answer is the next message;
    or why it ended short."""
    if status == "success":
        return message or "Done."
    if status == "waiting":
        return message
    return ("Error: " if status == "error" else "Stopped without completing: ") + message


def _extension_status(req):
    """The panel's look at its task (sidepanel.js, about once a second while
    it runs): whether it runs, with the tools it called last (`tools`, each
    numbered, with "thinking" at each step's start, for the panel's
    rectangle), and, once it ended, how: the reply
    in HTML, rendered as the app renders its reply (ui/markdown.py), and its
    status; a task that ended waiting on a question also has the question and
    its options apart (`ask`). With no session (the panel just opened): the
    extension's task running now, if one is, with its session, its request
    and its tools, so the panel shows it and can stop it, and whether it is
    stopping already (`stopping`: a Stop or New chat came first, and the
    panel shows nothing of it), and how many of the chat's saved turns came
    before it (`turn`: the panel shows those above it). A task's answers have
    its token meter too,
    for the ring under the panel's chat box (`memory`: {used, cap}, the size
    of the context its model calls sent, against the fixed budget, and
    `compressing` while a memory compression runs), and what it wrote so far,
    for its meta data box (`meta`, _ext_meta).

    And the panel's History: with `history`, the extension's saved chats
    (_ext_chats); with `open`, the one its session_id names, to show again
    (_ext_open); with `download`, that one written to the Downloads folder
    (_ext_download). With `scrape`: one piece of scraped data, for its preview
    in the meta data box (_ext_scrape). A store that cannot be read is a
    ValueError, said to the panel."""
    if req.get("scrape"):
        return _ext_scrape(req.get("scrape"))
    if req.get("download"):
        return _ext_download(req.get("session_id"))
    if req.get("history") or req.get("open"):
        try:
            if req.get("history"):
                return {"chats": _ext_chats()}
            return {"chat": _ext_open(req.get("session_id"))}
        except Exception:
            debug_exception("extension history")
            raise ValueError("the app could not read its chats")
    sid = req.get("session_id")
    with _ext_lock:
        if not isinstance(sid, str) or not sid:
            run = (_ext_sessions.get(_ext_current) or {}).get("run") if _ext_current else None
            if not run or not run["running"] or not _ext_running():
                return {"running": False}
            return {"running": True, "session_id": _ext_current, "seq": run["seq"],
                    "task": run["task"], "stopping": run["stopped"], "tools": run["tools"],
                    "memory": run["memory"], "compressing": run["compressing"],
                    "meta": run["meta"], "turn": run["turn"]}
        run = (_ext_sessions.get(sid) or {}).get("run")
        if not run:
            return {"running": False, "seq": 0, "outcome": None}
        # Its thread gone without an ending (it cannot, short of a crash in its
        # own finally): ended all the same, so the panel is never left locked.
        alive = run["running"] and sid == _ext_current and _ext_running()
        if alive:
            return {"running": True, "seq": run["seq"], "outcome": None, "tools": run["tools"],
                    "memory": run["memory"], "compressing": run["compressing"], "meta": run["meta"]}
        outcome = run["outcome"] or {"status": "error",
                                     "html": md_render("Error: the task ended with no answer")}
        return {"running": False, "seq": run["seq"], "outcome": outcome, "memory": run["memory"],
                "meta": run["meta"]}


# The reason rewrite_todo leaves at a line's end: the agent's own.
_TODO_WHY = re.compile(r' \(why: .*\)$')


def _ext_meta(wrote):
    """What a task wrote (`wrote`: the agent's `meta`, saved with the chat's
    turn), as the panel's meta data box draws it (meta_data.js): its to-do,
    each line with its number, whether it is done, what it is and what proves
    it (a line says "what: proof"); its notes; and the data it scraped, each
    with its id, its name and its title. None when it wrote nothing."""
    if not isinstance(wrote, dict):
        return None
    todo = []
    for t in _parse_todo_md(wrote.get("todo"))["tasks"]:
        line = _TODO_WHY.sub("", t["text"])
        what, _, proof = line.partition(": ")
        if what.count("**") % 2 or what.count("`") % 2:
            what, proof = line, ""  # the colon is inside bold or code
        todo.append({"n": t["n"], "done": t["done"],
                     "text": md_render_inline(what), "proof": md_render_inline(proof)})
    meta = {"todo": todo, "notes": md_render_notes(wrote.get("notes")),
            "scrapes": [{"id": s["id"], "name": f"scrape{s['id'].rpartition('/')[2]}.txt",
                         "title": s.get("title") or ""} for s in wrote.get("scrapes") or []]}
    return meta if any(meta.values()) else None


def _ext_scrape(scrape):
    """The preview of one piece of scraped data (its id, "<folder>/<n>": the
    file AutoCua_data/scrapes/<folder>/<n>.json): what was scraped, as JSON
    laid out over lines, or as the text it is. A ValueError is said to the
    panel."""
    at = re.fullmatch(r"([\w-]+)/(\d+)", str(scrape))
    try:
        path = data_root() / "scrapes" / at[1] / f"{at[2]}.json"
        value = json.loads(path.read_text(encoding="utf-8"))["value"]
    except (OSError, ValueError, TypeError, KeyError):
        raise ValueError("the data is gone")
    if isinstance(value, str):
        return {"text": value, "json": False}
    return {"text": json.dumps(value, indent=2, ensure_ascii=False), "json": True}


def _ext_chats():
    """The panel's History: the extension's saved chats, the last used first
    (as the store lists chats), each with its title (its first message, as
    the store titles a chat) and when it was last used, in seconds since the
    epoch. The app's own chats are not in it."""
    return [{"id": c.get("id"), "title": c.get("name") or "New chat", "at": c.get("updated_at") or 0}
            for c in conversation.list_sessions() if c.get("agent_mode") == _EXT_MODE]


def _ext_download(sid):
    """The panel's Download conversation (a chat's ⋯ in its History): the
    agent's memory of one of the extension's saved chats written to the
    Downloads folder, as the app's own Download conversation writes one of
    its chats (download_chat): memory_log.txt, what the model was sent. The
    path, or a ValueError said to the panel: no such chat (or one of the
    app's), nothing saved for it yet, or a store or file that failed."""
    try:
        data = _ext_chat(sid)
        path = conversation.export_to_downloads(sid) if data else None
    except Exception:
        debug_exception("extension download")
        raise ValueError("the app could not save the conversation")
    if not data:
        raise ValueError("the chat is gone")
    if not path:
        raise ValueError("nothing is saved for this chat yet")
    return {"path": path}


def _ext_said(done):
    """What a saved task's agent said: its done message without the words the
    store puts in front of it (_DONE_PREFIX), which end with no colon when
    nothing came after them."""
    done = str(done or "")
    said = _DONE_PREFIX.sub("", done, count=1)
    if said == done and _DONE_PREFIX.fullmatch(done + ": "):
        return ""
    return said


def _ext_open(sid):
    """One of the extension's saved chats, shown again in the panel (its
    History): its title, each of its requests with the reply the panel showed
    at that task's end (`html`, as its status gives it: _ext_reply rendered
    by ui/markdown.py) and how it ended (`running`: its task running now, no
    reply yet), and its token meter as it was left. None for no such chat,
    or one of the app's.

    Each turn has what its task wrote (`meta`, _ext_meta); one saved before
    that was has the data it scraped alone, which its files still hold.

    A chat whose last task ended on a question (`waiting`) has it on that
    turn (`ask`, as the status of a task that ends on one gives it: the
    question and its options in HTML), so the panel asks it again and the
    next message is its answer; a chat saved before its questions were has
    the reply as the question, with no options."""
    data = _ext_chat(sid)
    if not data:
        return None
    exchanges = data.get("exchanges") or []
    stored = []
    if any(isinstance(x, dict) and "meta" not in x for x in exchanges):
        try:
            from AutoCua.browser.agent import AgentService
            history = conversation._read_session(sid) or {}
            stored = AgentService.scrapes_of(history.get("tool_responses") or [])
        except Exception:
            debug_exception("extension scraped data")
    turns = []
    before = 0
    for x in exchanges:
        if not isinstance(x, dict):
            continue
        status = str(x.get("status") or "success")
        at = x.get("at") or 0  # when it ended: what was scraped since the one before is its own
        wrote = x.get("meta") or {"scrapes": [s for s in stored if before < s["at"] <= at]}
        before = at
        turns.append({"task": str(x.get("task") or ""), "status": status,
                      "html": md_render(_ext_reply(status, _ext_said(x.get("done_message")))),
                      "meta": _ext_meta(wrote)})
    last = exchanges[-1] if exchanges and isinstance(exchanges[-1], dict) else None
    if turns and last and turns[-1]["status"] == "waiting":
        asks = [a for a in (last.get("asks") or []) if isinstance(a, dict)]
        left = asks[-1] if asks and not asks[-1].get("answer") else None
        turns[-1]["ask"] = ({"question": md_render(str(left.get("question") or "")),
                             "options": [md_render_inline(str(o)) for o in (left.get("options") or [])]}
                            if left else {"question": turns[-1]["html"], "options": []})
    # Its task running now, not saved yet (a task is saved at its end): its request
    # last, with no reply, as when the panel's New chat let go of it and the chat was
    # opened again before it had ended.
    with _ext_lock:
        run = (_ext_sessions.get(sid) or {}).get("run")
        if (run and run["running"] and sid == _ext_current and _ext_running()
                and len(exchanges) == run["turn"]):
            # (the question it ended on, if any, is answered by this one)
            if turns:
                turns[-1].pop("ask", None)
            turns.append({"task": run["task"], "status": "running", "html": "", "meta": run["meta"]})
    # The meter as the app's reopen gives it (get_chat): 0 for a cap never
    # saved, which the ring takes as its fixed budget.
    return {"id": data["id"], "title": data.get("name") or "New chat", "turns": turns,
            "memory": {"used": data.get("context_tokens") or 0, "cap": data.get("context_cap") or 0}}


def _extension_stop(req):
    """The panel's Stop: its task stops at once, as the app's Stop stops a
    run (/api/stop-agent); a model call under way is let go, its answer
    thrown away. Another task can start only once it has ended: after
    a Stop the panel keeps its box locked till `status` says so, and shows
    its reply; its New chat (and a chat opened from its History) lets go of
    the task at once and sends a next message once it has ended."""
    sid = req.get("session_id")
    with _ext_lock:
        run = (_ext_sessions.get(sid) or {}).get("run") if isinstance(sid, str) else None
        if not run or not run["running"]:
            return {"status": "not_running"}
        run["stopped"] = True
        run["stop"].set()
    return {"status": "stopping"}


# What the panel's task process (_run_panel_task) prints for the app: a line
# with this mark, then the keys of its `run` that changed, in JSON, which the
# app copies into the task's own `run` for the panel's `status`. Its other
# lines are the agent's prints, passed on.
_EXT_MARK = "\x1eAUTOCUA_PANEL_RUN "
_EXT_STREAMED = ("tools", "tool_n", "memory", "compressing", "meta", "outcome", "over")


def _ext_session_child(sid, provider, model, task, speed, run, prior, context, thinking) -> None:
    """The extension's task on a lane of its own, beside the app's runs and
    their sub-agents: this module again in a process of its own
    (--panel-task, _run_panel_task), with its own folder
    (AutoCua_data/browser_agent/extension, the run's conversation and debug
    folders), its own thinking level and its own line to Chrome, which holds
    the run lock while it lives (bridge.rs PANEL_TASK). What it reports goes
    into `run` as it comes; the panel's Stop goes to it on its stdin. The
    task is over for the panel once the process says so (`over`: its line and
    the run lock are gone, so the panel's next message is taken) or has
    ended; after that it only finishes its last screenshots (_finish_images)."""
    try:
        folder = data_root() / "browser_agent" / "extension"
        folder.mkdir(parents=True, exist_ok=True)
        job = folder / "task.json"
        job.write_text(json.dumps({"sid": sid, "provider": provider, "model": model,
                                   "task": task, "speed": speed, "prior": prior,
                                   "context": context, "thinking": thinking}), encoding="utf-8")
        # A packaged app has no -m: it is started again with the flag, as --banner-mode is.
        cmd = [sys.executable] + ([] if IS_COMPILED else ["-m", "AutoCua.ui.service"])
        env = dict(os.environ, PYTHONUNBUFFERED="1", AUTOCUA_PANEL_TASK="1")
        # Its folder is outside the repo: the package stays importable.
        env["PYTHONPATH"] = os.pathsep.join(p for p in (str(_REPO_ROOT), env.get("PYTHONPATH", "")) if p)
        flags = 0
        if IS_WINDOWS:
            import ctypes
            # An app with no console of its own: no console window comes up
            # for it (browser_agent's sub-agents have the same rule).
            if not ctypes.windll.kernel32.GetConsoleWindow():
                flags = subprocess.CREATE_NO_WINDOW
        proc = subprocess.Popen(cmd + ["--panel-task", str(job)], cwd=str(folder), env=env,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, creationflags=flags)
    except Exception as exc:
        debug_exception("extension task start")
        run["outcome"] = {"status": "error", "html": md_render(_ext_reply("error", str(exc)))}
        run["running"] = False
        return

    def stop_when_asked():
        # The panel's Stop or New chat (_extension_stop): the task stops as a
        # run's stop stops it, and is saved.
        while proc.poll() is None:
            if run["stop"].wait(0.25):
                try:
                    proc.stdin.write(b"stop\n")
                    proc.stdin.flush()
                except OSError:
                    pass
                return

    drained = threading.Event()
    over = threading.Event()

    def read_output():
        # Read to its end, whatever comes: a pipe left full would hold the task.
        try:
            for raw in proc.stdout:
                line = raw.decode("utf-8", "replace").rstrip("\r\n")
                at = line.find(_EXT_MARK)
                if at:
                    try:
                        print(line if at < 0 else line[:at], flush=True)
                    except Exception:
                        pass
                if at < 0:
                    continue
                try:
                    news = json.loads(line[at + len(_EXT_MARK):])
                except ValueError:
                    continue
                for key in _EXT_STREAMED:
                    if key in news:
                        run[key] = news[key]
                if "over" in news:
                    over.set()
        except Exception:
            debug_exception("extension task output")
        finally:
            drained.set()

    threading.Thread(target=stop_when_asked, daemon=True).start()
    threading.Thread(target=read_output, daemon=True).start()
    # Its word or the process's end is the task's, not the end of its output: a
    # Chrome it started keeps the pipe open for as long as Chrome runs (measured
    # 2026-12-19). Its reply, written before either, is read first.
    while not over.wait(0.25) and proc.poll() is None:
        pass
    _after_run(sid, proc.wait)
    until = time.time() + 5
    while run["outcome"] is None and not drained.is_set() and time.time() < until:
        time.sleep(0.05)
    if run["outcome"] is None:
        run["outcome"] = {"status": "error",
                          "html": md_render(_ext_reply("error", "the task ended with no answer"))}
    run["compressing"] = False
    run["running"] = False


def _run_panel_task():
    """--panel-task JOB: the side panel's task in this process of its own,
    started by the app (_ext_session_child) with the task in JOB. It runs as
    it ran in the app's process (_ext_session_run), its `run` passed to the
    app as it changes (_EXT_MARK lines on stdout); a "stop" on stdin stops
    it, and so does the app going (stdin closed). Its line to Chrome holds
    the run lock (AUTOCUA_PANEL_TASK, set by the app)."""
    job = json.loads(Path(sys.argv[sys.argv.index("--panel-task") + 1]).read_text(encoding="utf-8"))
    stop = threading.Event()

    def until_stop():
        try:
            while True:
                got = os.read(0, 64)
                if not got or b"stop" in got:
                    break
        except OSError:
            return
        stop.set()

    class Run(dict):
        # Each change of a key the panel reads goes to the app at once, in one
        # write (prints of the agent's own threads go between whole lines).
        def __setitem__(self, key, value):
            super().__setitem__(key, value)
            if key in _EXT_STREAMED:
                try:
                    data = (_EXT_MARK + json.dumps({key: value}) + "\n").encode("utf-8")
                    while data:
                        data = data[os.write(1, data):]
                except (OSError, TypeError, ValueError):
                    pass

    threading.Thread(target=until_stop, daemon=True).start()
    _set_thinking(job["provider"], job["model"], job.get("thinking"))
    run = Run(running=True, task=job["task"], stop=stop, stopped=False, outcome=None,
              tools=[], tool_n=0, memory=None, compressing=False, meta=None)
    _ext_session_run(job["sid"], job["provider"], job["model"], job["task"], job["speed"],
                     run, job.get("prior"), job.get("context") or 0)


def _ext_session_run(sid, provider, model, task, speed, run, prior, context) -> None:
    """The extension's task, in its own process (_run_panel_task): the app's
    Browser agent, with the tools of the
    app's Browser mode (user_choice and ask_user too), in Chrome through the
    extension, and nothing of it in the app window: no chat, no screenshots,
    no tool chain, no window brought up, and the app's Stop and New chat are
    not its own: the panel's are (`run`'s stop, _extension_stop). Its
    scratchpad is a folder of its own (session_id). It goes on from `prior`,
    the chat's saved memory and tabs (conversation.start_or_resume), its token
    meter from `context`, the size the chat's context was left at. At the end
    its reply goes to `run` (the panel's `status`), and the run is saved in
    the chat, as an app chat's run is (save_run), marked as the extension's."""
    left = []
    asked = []
    tracker = None

    def tokens(usage):
        # The token meter under the panel's chat box (its ring), as the app's
        # gets its own (_make_token_sender): the size of the context each model
        # call sent, against the fixed budget, and whether a memory compression
        # runs (its start and its end ride on the same callback).
        try:
            mc = (usage or {}).get("memory_compression")
            if mc:
                run["compressing"] = mc == "start"
                return
            p = tracker.record(usage)
            run["memory"] = {"used": p["used"], "cap": p["cap"]}
        except Exception:
            debug_exception("extension token meter")

    def ask(tool, question, options):
        # The run pauses here, saved as waiting with the question, as a
        # question left in the app is (ask_in_page), and the panel's next
        # message is the answer. The panel's rectangle asks it (its question
        # and options, kept apart for it).
        listed = "".join(f"\n{n}. {o}" for n, o in enumerate(options, 1))
        left.append(question + ("\n" + listed if listed else ""))
        asked.append({"question": question, "options": [str(o) for o in options]})
        return "paused"

    def tools(event, payload=None):
        # The tool chain's events, as the app's chain gets them (its
        # tool_callback): each tool the agent calls goes into `run`, numbered,
        # the last few kept, for the panel's rectangle beside its head (the
        # tool's logo and a line), and "thinking" at each step's start (its
        # `turn`: the agent reads the page and its model thinks). A question is
        # not one of them: the rectangle itself asks it once the run has ended
        # waiting.
        if event == "turn":
            names = ["thinking"]
        elif event == "received" and isinstance(payload, dict):
            names = [t.get("name") if isinstance(t, dict) else None for t in payload.get("tools") or []]
        else:
            return
        for name in names:
            if not isinstance(name, str) or not name or name in ("user_choice", "ask_user"):
                continue
            run["tool_n"] += 1
            run["tools"] = (run["tools"] + [{"n": run["tool_n"], "name": name}])[-8:]

    agent = None
    wrote = None
    over = threading.Event()

    def meta(last=False):
        # What the task has written so far, for the panel's meta data box: its
        # to-do, its notes and the data it scraped. Said when it changed, and
        # once more at the end.
        nonlocal wrote
        try:
            now = agent.meta()
            if last or now != wrote:
                wrote = now
                run["meta"] = _ext_meta(now)
        except Exception:
            debug_exception("extension meta data")

    def watch_meta():
        # A look three times a second, as the app's to-do has (monitor_todo).
        while not over.wait(0.3):
            meta()

    # The panel's ending when the task gives none of its own (a panic in the
    # agent is no Exception, below): an error, never a "Done.".
    outcome = {"status": "error", "message": "the task ended with no answer"}
    try:
        from AutoCua.memory_compression.memory_tracker import MemoryTracker
        tracker = MemoryTracker(initial_context=context)
        run["memory"] = {"used": tracker.current, "cap": tracker.cap}
        from AutoCua.utils.chrome import MISSING as CHROME_MISSING, ensure_chrome
        if ensure_chrome() is None:
            raise RuntimeError(CHROME_MISSING)
        from AutoCua.browser.agent import AgentService
        agent = AgentService(
            provider=provider,
            model=model,
            api_key=get_provider_api_key(provider),
            stop_event=run["stop"],
            prior_history=prior,
            speed=speed,
            session_id=sid,
            ask_callback=ask,
            tool_callback=tools,
            token_callback=tokens,
        )
        data_extraction.chat_id = sid
        watcher = threading.Thread(target=watch_meta, daemon=True)
        watcher.start()
        try:
            outcome = agent.process_request(task)
        finally:
            over.set()
            watcher.join()
            meta(last=True)
        if not isinstance(outcome, dict):
            outcome = {"status": "success", "message": ""}
        if left:
            outcome = {"status": "waiting", "message": left[-1]}
    except Exception as exc:
        debug_exception("extension run")
        outcome = {"status": "error", "message": str(exc)}
    finally:
        data_extraction.chat_id = None
        run["compressing"] = False
        # Saved for every ending (a Stop and a New chat too), as an app chat's
        # run is (run_agent's end). A run that made no steps of its own saves
        # the chat's earlier ones back; one that reports no tabs keeps the
        # chat's (save_run).
        steps = getattr(agent, "assistant_messages", None)
        results = getattr(agent, "tool_responses", None)
        if not steps and isinstance(prior, dict):
            steps = prior.get("assistant_messages")
            results = prior.get("tool_responses")
        try:
            conversation.save_run(
                sid,
                steps,
                results,
                outcome.get("status", "success"),
                outcome.get("message", "") or "",
                task,
                getattr(agent, "last_messages", None),
                context_tokens=tracker.current if tracker else context,
                context_cap=tracker.cap if tracker else None,
                agent_mode=_EXT_MODE,
                tabs=getattr(agent, "tabs", None),
                # the question it ended on, which the chat asks again (_ext_open)
                asks=([{"question": asked[-1]["question"], "options": asked[-1]["options"], "answer": None}]
                      if outcome.get("status") == "waiting" and asked else None),
                # what it wrote, which the chat shows with this turn (_ext_open)
                meta=wrote,
            )
        except Exception:
            debug_exception("extension chat save")
        # The panel's ending: the reply, then the task is over. The agent goes
        # first, and its line to Chrome with it (the run lock the extension's
        # next task needs free), before the panel is told.
        try:
            status = outcome.get("status", "success")
            reply = {"status": status,
                     "html": md_render(_ext_reply(status, outcome.get("message", "") or ""))}
            if status == "waiting" and asked:
                reply["ask"] = {"question": md_render(asked[-1]["question"]),
                                "options": [md_render_inline(o) for o in asked[-1]["options"]]}
            run["outcome"] = reply
        except Exception:
            debug_exception("extension reply")
        images = getattr(agent, "images", None)
        agent = None
        run["running"] = False
        run["over"] = True
        if images:
            _finish_images(sid, images, steps)


# In AutoCua_data once the person said no to adb at a start: not asked again
# there (the setup scripts and `adb fetch` ask any time).
_ADB_NOT_NOW = "adb-not-now"
# The same for Xvfb (_offer_xvfb).
_XVFB_NOT_NOW = "xvfb-not-now"


def _prepare_native() -> None:
    """What the terminal sees before any window: a checkout's build of the
    Rust agents, browser, Android, coder, computer use and iOS in one
    extension (the first start, a
    minute or two, cargo's lines as it goes), then Xvfb for Linux's Agent
    screen and adb for an Android phone, each offered once (_offer_xvfb,
    _offer_adb). Run by
    the process the person started, before the desktop shell or the window,
    so nothing builds or asks behind a window and the terminal shows it all,
    in order. Built, not imported: an import keeps agent_native.pyd loaded
    for the app's whole life, and on Windows a loaded .pyd cannot be
    replaced, so another process's rebuild (computer use's android_agent
    child, a terminal run) would fail to install. The emulator and its
    images are still fetched on first use, after their yes. A pip wheel
    ships the extension built, a packaged app too. Printed when a build fails,
    since debug_exception is silent in a checkout."""
    if IS_COMPILED:
        return
    built = True
    if (_REPO_ROOT / "autocua.py").is_file():
        from AutoCua.utils import rust
        try:
            rust.ensure_built()
        except Exception as e:
            built = False
            print(f"[rust] AGENTS NOT BUILT — {e}", flush=True)
    if built:                    # its module is a part of that build, and would start it again
        _offer_xvfb()
    _offer_adb()
    # Google Chrome is never downloaded: say once, here, when it is missing
    # (the page shows its popup too, /api/chrome)
    from AutoCua.utils.chrome import ensure_chrome
    ensure_chrome()


def _offer_xvfb() -> None:
    """Xvfb, which makes the Agent screen on Linux, where Computer use works
    from the start: one that is installed or was fetched before is used as it
    is; otherwise its download is offered here, as adb's is (_offer_adb). A
    no is remembered (_XVFB_NOT_NOW), and on a distro we cannot fetch it for,
    that its install line was shown. A download that failed is offered again
    at the next start."""
    if not IS_LINUX:
        return
    try:
        from AutoCua.agent_screen.linux.service import AgentScreenError, XvfbMissing, _xvfb
        from AutoCua.utils.consent import can_ask
        if _xvfb(fetch=False) or not can_ask():
            return
        marker = data_root() / _XVFB_NOT_NOW
        if marker.is_file():
            return
        try:
            _xvfb()
            print("🖥️ Xvfb is here now: the Agent screen is ready.", flush=True)
        except AgentScreenError as error:
            if isinstance(error, XvfbMissing):
                marker.write_text(f"Xvfb not fetched at a start on {time.strftime('%Y-%m-%d %H:%M')}: "
                                  f"{error}\n", encoding="utf-8")
            said = str(error)
            print(f"🖥️ {said[:1].upper()}{said[1:]}\n🖥️ Until then, pick Full control above the chat box.", flush=True)
    except Exception:
        debug_exception("xvfb offer")


def _offer_adb() -> None:
    """adb, for an Android phone: one on PATH or fetched before is used as it
    is; otherwise its download is offered here, where the question can be
    answered (the app window cannot ask it). A no is remembered
    (_ADB_NOT_NOW), so a start never nags; with no terminal to ask on,
    nothing is asked or remembered."""
    try:
        from AutoCua.android_connector.adb import FETCH, OWN_ADB, ensure_adb
        from AutoCua.utils.consent import can_ask
        if shutil.which("adb") or OWN_ADB.is_file() or not can_ask():
            return
        marker = data_root() / _ADB_NOT_NOW
        if marker.is_file():
            return
        print("📱 An Android phone needs adb. Asked here, once, before the window opens:", flush=True)
        if not ensure_adb():
            marker.write_text(f"adb declined at a start on {time.strftime('%Y-%m-%d %H:%M')}; "
                              f"fetch it any time with:  {FETCH}\n", encoding="utf-8")
            print(f"📱 Android phones wait for adb: run  {FETCH}  whenever you want it.", flush=True)
    except Exception:
        debug_exception("adb offer")


def _stop_idle_bridge() -> None:
    """The line goes with the window: its config.json entry comes off, so the
    extension stops dialling. Looked up rather than imported: never build the
    crate on the way out, and nothing to stop if the browser agent was never loaded."""
    agent = sys.modules.get("AutoCua.browser.agent")
    if agent is None:
        return
    try:
        agent.idle_bridge_stop()
    except Exception:
        debug_exception("idle bridge stop")


@atexit.register
def _kill_coder_trees_on_exit() -> None:
    """Quitting the app mid-run must not leave the coder running.

    The coder is spawned into its OWN session so Stop can killpg it without
    taking us down - which also means it no longer dies incidentally with us
    (a terminal-launched app used to SIGHUP its whole group on quit). Nothing
    else covers this: run_coder_task's finally only fires if the run unwinds,
    and app.py's closing hook is Windows-only and just shuts banners.

    Covers a clean quit and Ctrl+C; a SIGKILL of the app skips atexit entirely,
    same as any other cleanup.
    """
    try:
        pids = list(_active_coder_pids)
        if pids:
            debug_log(f"app exiting - killing {len(pids)} live coder tree(s)")
            _kill_process_trees(pids)
            _active_coder_pids.clear()
    except Exception:
        pass
    # Quitting the app must also release the iPhone: nothing else covers the
    # window being closed mid-session, and an orphaned WDA session leaves the
    # "Automation Running" overlay on the phone until testmanagerd times it
    # out. Deactivate is a no-op when no session is active.
    _release_iphone()


def _coder_outcome(result) -> dict:
    """Map run_coder_task's agent_wait result onto the {status, message} shape
    run_agent persists — so coder exchanges read identically across modes."""
    if not isinstance(result, dict) or result.get("status") == "stopped":
        return {"status": "incomplete", "message": "Stopped by user"}
    if result.get("status") == "error":
        # route_action's catch-all: surface the real reason, don't swallow it
        return {"status": "error", "message": str(result.get("message", "") or "Coder run failed")}
    completed = result.get("completed") or []
    if not completed:
        return {"status": "incomplete", "message": "Coder run ended without a result"}
    last = completed[-1]
    status = "success" if last.get("status") == "complete" else "incomplete"
    return {"status": status, "message": last.get("summary", "") or ""}


def run_coder_task(task, provider, model, api_key, run_pkg,
                   cli_callback=None, stop_event=None,
                   history_file=None, request_no=None, ask=None):
    """Coder — a DIRECT line from the composer to the coder (CLI) agent.

    Runs ONE task on the coder and BLOCKS until it finishes; call from a
    background thread. No main agent, no chat session, no conversation memory,
    no todo/milestone watchers — the CLI stage (ui/cli/) is the whole UI,
    showing the same terminal / tool-chain / tracking-progress card the coder
    shows when the MAIN agent dispatches one, because it is the same event
    stream.

    That reuse is the point. Rather than re-implement the subprocess spawn, the
    stdout reader threads and the cli_* lifecycle, this drives the platform
    ControllerView's existing `sub_agent` (dispatch) + `agent_wait` (block)
    actions, the two the main agent itself uses. Every OS goes through the same
    two calls; only run_pkg differs, and ControllerView starts the coder
    (python -m AutoCua.coder).

    Args:
        task: the user's typed request, handed to the coder verbatim.
        provider/model/api_key: same LLM selection the main agent would use.
        run_pkg: 'mac' | 'windows' | 'linux' (PLATFORM_PKG).
        cli_callback: send_cli_event_to_frontend — drives the CLI stage.
        stop_event: threading.Event shared with /api/stop-agent, so the
            composer's stop orb kills the coder subprocess mid-run.
        ask: Coder mode's question box (start_coder ask_coder): the coder
            gets ask_user and user_choice, and asks the user through it.

    Returns:
        The agent_wait result dict: {"status", "completed": [...]}, or
        {"status": "stopped"} if the user stopped the run.
    """
    ControllerView = importlib.import_module(
        f"AutoCua.{run_pkg}.controller.view"
    ).ControllerView

    # cli_report_usage, cli_history_file and cli_request_no reach the coder
    # as --report-usage, --history and --request-no: its token usage for the
    # memory bar, and the chat's conversation channel (the coder seeds from
    # the file, snapshots back into it, and tags its task <user_request=N>).
    controller = ControllerView(
        provider=provider,
        model=model,
        cli_callback=cli_callback,
        api_key=api_key,
        stop_event=stop_event,
        cli_report_usage=True,
        cli_history_file=history_file,
        cli_request_no=request_no,
        cli_ask=ask,
    )

    logging.getLogger(__name__).info(f"Coder: dispatching the coder agent for: {task[:120]}")
    coder_pids = []   # bound before the try: the finally below always reads it
    try:
        # 1. Dispatch: spawns the coder subprocess, emits task_start and starts
        #    streaming its stdout/stderr into the card.
        started = controller.route_action([{"type": "sub_agent", "agent_type": "coder_agent",
                                            "value": task}])
        if not isinstance(started, dict) or "id" not in started:
            return started   # the coder never started: surface that reason, hold for nothing
        # Remember the coder's pid NOW, while the controller still tracks it:
        # stop_cli_agent() clears its task list, so after the await there is
        # nothing left to read it from.
        coder_pids = _live_cli_pids(controller)
        # Publish it so /api/stop-agent can kill the tree IMMEDIATELY, while the
        # coder is still alive. agent_wait terminates the coder itself the moment
        # it sees the stop event, and once the parent is dead its children can no
        # longer be resolved from its pid - they would survive as orphans.
        _active_coder_pids[:] = coder_pids
        # 2. Await: emits await_start (stage slides up), blocks until the coder
        #    writes its result file, then emits task_end + await_end.
        return controller.route_action([{"type": "agent_wait", "agent_type": "coder_agent",
                                         "agent_id": (started or {}).get("id", 0),
                                         "value": "Coder"}])
    finally:
        # Tree FIRST, while the coder is still alive: stop_cli_agent() terminates
        # only the coder process, and the minions it spawned are its own
        # children - neither TerminateProcess nor SIGTERM walks a tree, so
        # killing the parent first would strand them (still running, still
        # calling the API). Harmless no-op on a normal finish.
        try:
            _kill_process_trees(coder_pids)
        except Exception:
            debug_exception("coder run tree kill")
        _active_coder_pids.clear()
        # Safety net for an early exception — a no-op on the normal path, where
        # agent_wait already drained the task list.
        try:
            controller.stop_cli_agent()
        except Exception:
            debug_exception("coder run cleanup")


@app.route('/api/start-coder', methods=['POST'])
def start_coder():
    """Agent mode → Coder: send the task STRAIGHT to the coder agent.

    Slim next to /api/start-agent — no main agent, no todo/milestone watchers
    (the CLI stage, its terminal beside the CoderUse bot, is the whole UI) —
    but a coder run IS a chat: the session is resolved/minted via the conversation service, the
    coder is seeded with the chat's saved history (--history file channel) and
    tags its task <user_request=N>, its token usage drives the memory bar, and
    every ending is persisted with save_run. The chat locks to Coder the
    same way Computer/Mobile chats lock to theirs.

    Shares active_agent_stop_event / active_agent_session_id with the normal
    run so the stop orb (/api/stop-agent) and New chat work unchanged.
    """
    from flask import request
    global active_agent_stop_event, active_agent_session_id, _latest_run_id, _run_thread

    try:
        # A question still waiting that the page shows no more (it was
        # reloaded): that run is saved as waiting first, so this task's chat
        # reads it and goes on from there (as _start_agent_run does).
        _pause_question(wait=5.0)
        data = request.get_json() or {}
        provider = data.get('provider')
        model = data.get('model')
        task = data.get('task')
        req_session_id = data.get('session_id')   # None / "new" / existing chat id

        if not all([provider, model, task]):
            return jsonify({'error': 'Missing provider, model, or task'}), 400
        _set_thinking(provider, model, data.get('thinking'))

        api_key = get_provider_api_key(provider)

        # ── Resolve the CHAT session (same service as /api/start-agent). A
        # freshly minted chat is stamped agent_mode='coder' at mint time, so the
        # per-chat lock is right even if this run never reaches save_run.
        chat_session_id, prior_history = conversation.start_or_resume(
            req_session_id, task, agent_mode='coder')
        _sess = conversation.get_session(chat_session_id) or {}

        # ── Per-chat mode lock backstop (mirror of start_agent's) ───────────
        locked_pkg = _sess.get("run_pkg") or ""
        locked_mode = _sess.get("agent_mode") or ""
        if not locked_mode and (locked_pkg or prior_history is not None
                                or (_sess.get("exchanges") or [])):
            # Legacy chats (saved before agent_mode existed) are computer/mobile
            # by construction — coder chats didn't exist yet. The exchanges
            # signal also catches a legacy chat whose conversation.json was
            # truncated by a crash (prior_history None, pkg untagged): its
            # transcript still proves it ran, so it must not convert to coder.
            locked_mode = agent_mode_for(locked_pkg)
        if locked_mode and locked_mode != 'coder':
            label = _MODE_LABEL.get(locked_mode, 'Computer use')
            return jsonify({'error': f'This chat is locked to {label} — open a new chat to switch mode'}), 400
        # Cross-OS: a coder chat's memory never seeds the other platform's coder.
        if locked_pkg and locked_pkg != PLATFORM_PKG:
            return jsonify({'error': 'This chat was created on a different OS — open a new chat'}), 400

        # Which request of the conversation this is — numbers the coder's
        # <user_request=N> tag. Exchanges append one entry per finished run.
        request_no = len(_sess.get("exchanges") or []) + 1

        # ── Memory bar: same tracker + push pipe as Computer use, seeded from
        # the chat's last saved context size so a resumed chat restores its bar.
        from AutoCua.memory_compression.memory_tracker import MemoryTracker
        token_tracker = MemoryTracker(initial_context=_sess.get("context_tokens", 0))
        send_token_to_frontend = _make_token_sender(token_tracker)

        # Teardown events are ALWAYS delivered, even for a retired run: they are
        # what CLOSES this run's card and unpins the stage. Swallowing them
        # (Stop retires the run, then stop_cli_agent immediately emits task_end)
        # freezes the terminal mid-run forever. They are keyed by task_id, so a
        # stale one is a no-op for whatever run is on screen now. (sub_end, a
        # sub-agent box's close, is one too; Coder starts none.)
        _CLI_TEARDOWN_EVENTS = ("task_end", "await_end", "subagent_end", "sub_end")

        def coder_cli_callback(event_type, *args):
            # Everything else follows the main agent's rule: once the run is
            # retired (Stop / New chat clears the id) its output does not reach
            # the screen. The coder keeps streaming until it actually dies, so
            # without this its lines would land on whatever the user started
            # next. Read at call time - the thread only runs after the id below
            # is assigned.
            if (event_type not in _CLI_TEARDOWN_EVENTS
                    and current_session_id != active_agent_session_id):
                return
            if event_type == "token_usage":
                send_token_to_frontend(args[0] if args and isinstance(args[0], dict) else {})
                return
            send_cli_event_to_frontend(event_type, *args)

        # ── Conversation file channel to/from the coder subprocess ──────────
        history_file = _new_coder_history_file()
        # Hand-typed terminal commands since the last run ride the seed as a
        # <manual_mode> block — the coder replays it as conversation, so the
        # agent resumes knowing what the user tried by hand.
        manual_records = _drain_manual_records(chat_session_id, request_no == 1)
        manual_block = _render_manual_block(manual_records)
        seed = _write_coder_seed(history_file, task, prior_history, manual_block)

        active_agent_stop_event = threading.Event()
        active_agent_session_id = str(time.time())   # per-RUN guard
        _latest_run_id = active_agent_session_id
        current_session_id = active_agent_session_id
        stop_event = active_agent_stop_event

        # The question the user left waiting (_pause_question): the run is
        # saved as waiting with it, not as stopped. And this run's questions
        # and their answers, saved with it (save_run asks=) for the reopened
        # chat (chat.js), which asks a waiting one again.
        left_question = []
        run_asks = []

        def ask_coder(tool, question, options):
            """The coder's ask_user / user_choice (AutoCua/coder, controller/service.rs
            ask_user), asked as the browser agent's are (ask_in_page in
            _start_agent_run): a choice in the pop-up above the chat box, ask_user's
            question in the chat with the chat box open for the answer (popup.tsx,
            through cli_stage.js cliCoderAsk, which also shows the run waiting). The
            run is held, with no time limit, until the user answers
            (/api/user-answer). Returns (row picked, text); None once the run is
            stopped; "paused" once the user left the question waiting (New chat,
            another chat, the app closing): the chat then asks it again when
            opened, and the answer is its next request."""
            global _question
            waiting = {"event": threading.Event(), "answer": None, "paused": False, "stop": stop_event}
            asked = {"question": question, "options": list(options), "answer": None}
            run_asks.append(asked)
            with _question_lock:
                _question = waiting
            box = {"question": md_render(question), "options": [md_render_inline(o) for o in options],
                   "approve": False, "command": ""}
            if webview_window and current_session_id == active_agent_session_id:
                webview_window.evaluate_js(f"window.cliCoderAsk && window.cliCoderAsk({json.dumps(box)})")
            try:
                while not stop_event.is_set():
                    if waiting["event"].wait(0.25):
                        pick, text = waiting["answer"]
                        asked["answer"] = {"pick": pick, "text": text}
                        return waiting["answer"]
                if waiting["paused"]:
                    listed = "".join(f"\n{n}. {o}" for n, o in enumerate(options, 1))
                    left_question.append(question + ("\n" + listed if listed else ""))
                    return "paused"
                return None
            finally:
                with _question_lock:
                    if _question is waiting:
                        _question = None

        def run_coder():
            outcome = {"status": "incomplete", "message": ""}
            try:
                result = run_coder_task(
                    task=task,
                    provider=provider,
                    model=model,
                    api_key=api_key,
                    run_pkg=PLATFORM_PKG,
                    cli_callback=coder_cli_callback,
                    stop_event=stop_event,
                    history_file=history_file,
                    request_no=request_no,
                    ask=ask_coder,
                )
                outcome = _coder_outcome(result)
            except Exception as coder_exc:
                debug_exception("run_coder")
                outcome = {"status": "error", "message": str(coder_exc)}
            finally:
                stop_event.set()
                if left_question:
                    outcome = {"status": "waiting", "message": left_question[-1]}

                # ── Persist this run via the conversation service — BEFORE the
                # window guard, same as run_agent, so memory survives a mid-run
                # New chat / closed window. The coder snapshots per step, so a
                # hard-killed run still reads back to its last finished step.
                hist = _read_coder_history(history_file) or seed

                # <manual_mode> delivery ack: the coder stamps every snapshot
                # with manual_delivered once its seed carried the block — so a
                # snapshot proves the model's transcript contained it (length /
                # substring heuristics break under mid-run compression). No
                # snapshot (died before step 1) or an unreadable seed leaves
                # the stamp absent — put the records back so the chat's next
                # run delivers them instead of dropping them.
                if manual_records and not hist.get("manual_delivered"):
                    _requeue_manual_records(manual_records)

                try:
                    conversation.save_run(
                        chat_session_id,
                        hist.get("assistant_messages"),
                        hist.get("tool_responses"),
                        outcome.get("status", "incomplete"),
                        outcome.get("message", "") or "",
                        task,
                        hist.get("last_messages"),      # exact payload -> true memory log
                        context_tokens=token_tracker.current,
                        context_cap=token_tracker.cap,
                        run_pkg=PLATFORM_PKG,
                        agent_mode="coder",             # keeps the chat locked to Coder
                        request_no=request_no,          # zero-step runs still record their request
                        asks=run_asks or None,          # its questions + answers, for reopen
                    )
                except Exception:
                    debug_exception("persist coder chat on finish")
                try:
                    history_file.unlink(missing_ok=True)
                except Exception:
                    pass

                # Same completion signal as a normal run: rolls the composer's
                # orb, placeholder and input box back to idle.
                if webview_window and current_session_id == active_agent_session_id:
                    try:
                        status = outcome.get("status", "incomplete")
                        if status == "success":
                            webview_window.evaluate_js("window.agentComplete()")
                        else:
                            prefix = "❌ Error: " if status == "error" else "⚠️ Stopped without completing: "
                            message = outcome.get("message", "") or ""
                            reason = prefix + message if message else prefix.strip()
                            # agentError writes to the milestone stream, which lives in a
                            # zone body.cli-stage hides — so ALSO put it on the terminal
                            # (as the run's answer if it has none). The chat id rides
                            # along: if the user has since opened a DIFFERENT chat, the
                            # frontend drops the note instead of writing this run's
                            # outcome onto that chat's terminal.
                            webview_window.evaluate_js(
                                f"window.cliCoderNote && window.cliCoderNote('{_js_escape(reason)}', '{_js_escape(chat_session_id)}')"
                            )
                            webview_window.evaluate_js(
                                f"window.agentError('{_js_escape(reason)}')"
                            )
                    except Exception:
                        debug_exception("signaling coder run completion")

        thread = threading.Thread(target=run_coder)
        _run_thread = thread
        thread.daemon = True
        thread.start()

        # Return the chat session id so a brand-new chat's id reaches the frontend.
        return jsonify({'status': 'started', 'session_id': chat_session_id})

    except Exception as e:
        debug_exception("start_coder API")
        return jsonify({'error': error_text(e)}), 500


# One Sandbox for the hand-typed terminal, kept for the life of the app so its
# working directory survives between commands (that's what makes `cd` stick).
_manual_shell = None


def _get_manual_shell():
    global _manual_shell
    if _manual_shell is None:
        Sandbox = importlib.import_module(f"AutoCua.{PLATFORM_PKG}.sandbox").Sandbox
        _manual_shell = Sandbox()
    return _manual_shell


# ── Manual-mode record: what the user typed, shown to the coder ──────────────
# Every hand-typed command is captured as {cmd, cwd, status, exit_code, output}
# and buffered here until the chat's NEXT coder run drains it into the coder's
# seed as a <manual_mode> block — so the agent resumes knowing what the user
# tried by hand and what it produced. Records are tagged with the chat's
# session id (None = typed before any chat existed) so one chat's commands
# never surface in another chat's run.
_manual_records = []
_manual_records_lock = threading.Lock()
_MANUAL_KEEP = 50           # records buffered between runs
_MANUAL_HEAD_TAIL = 150     # live-capture lines kept per side of a long output
_MANUAL_BLOCK_CMDS = 12     # newest commands shown per injection
_MANUAL_BLOCK_LINES = 60    # output lines per record in the rendered block
_MANUAL_BLOCK_CHARS = 6000  # hard char cap per record's output

# A command (or its output) may itself contain the transcript's control tags —
# e.g. the user greps this repo, or `type`s a saved conversation. Left intact,
# an embedded <user_request=N> pair would hijack the coder's compression
# regex and a stray </manual_mode> would fake-close the block. Defuse just
# those openers; everything else passes through verbatim.
_MANUAL_TAG_RE = re.compile(r"<(?=/?(?:user_request=|manual_mode>))")


def _queue_manual_record(record):
    with _manual_records_lock:
        _manual_records.append(record)
        del _manual_records[:-_MANUAL_KEEP]


def _finish_manual_record(rec, exit_code):
    """Close a live command's capture (head/tail line windows) into a final
    record and queue it for the next agent run."""
    omitted = rec["total"] - len(rec["head"]) - len(rec["tail"])
    lines = rec["head"] + ([f"... [{omitted} line(s) omitted] ..."] if omitted > 0 else []) + rec["tail"]
    if rec.get("interrupted"):
        status = "interrupted"
    else:
        status = "success" if exit_code == 0 else "error"
    _queue_manual_record({
        "cmd": rec["cmd"], "cwd": rec["cwd"], "session_id": rec.get("session_id"),
        "status": status, "exit_code": exit_code, "output": "\n".join(lines),
    })


def _drain_manual_records(chat_session_id, first_request):
    """Hand this chat its pending records and leave other chats' in the
    buffer. Untagged records (typed while no chat id existed yet) only go to
    a chat's FIRST request — so commands typed in a brand-new chat can never
    leak into an older chat the user switches to before sending anything."""
    take, keep = [], []
    with _manual_records_lock:
        for r in _manual_records:
            sid = r.get("session_id")
            match = sid == chat_session_id or (not sid and first_request)
            (take if match else keep).append(r)
        _manual_records[:] = keep
    return take


def _requeue_manual_records(records):
    """Delivery failed (the run died before its first snapshot) — put the
    records back at the FRONT so ordering survives for the next run."""
    with _manual_records_lock:
        _manual_records[:0] = records
        del _manual_records[:-_MANUAL_KEEP]


def _render_manual_block(records) -> str:
    """The <manual_mode> block the coder replays in its transcript: one JSON
    object per hand-typed command. Output is capped hard — the block becomes a
    permanent part of the saved conversation and of every later prompt prefix."""
    if not records:
        return ""
    shown = records[-_MANUAL_BLOCK_CMDS:]
    parts = []
    if len(records) > len(shown):
        parts.append(f"[{len(records) - len(shown)} earlier command(s) omitted]")
    for r in shown:
        out = r.get("output") or ""
        ls = out.split("\n")
        if len(ls) > _MANUAL_BLOCK_LINES:
            half = _MANUAL_BLOCK_LINES // 2
            ls = ls[:half] + [f"... [{len(ls) - 2 * half} line(s) omitted] ..."] + ls[-half:]
            out = "\n".join(ls)
        if len(out) > _MANUAL_BLOCK_CHARS:
            out = (out[:_MANUAL_BLOCK_CHARS // 2] + "\n... [output truncated] ...\n"
                   + out[-_MANUAL_BLOCK_CHARS // 2:])
        parts.append(json.dumps(
            {"cmd": _MANUAL_TAG_RE.sub("&lt;", r.get("cmd") or ""),
             "cwd": r.get("cwd") or "",
             "status": r.get("status") or "", "exit_code": r.get("exit_code"),
             "output": _MANUAL_TAG_RE.sub("&lt;", out)},
            ensure_ascii=False, indent=2))
    header = ("Commands the user ran BY HAND at the terminal's `>` prompt since the "
              "previous run. They executed in the user's OWN shell (cwd shown per "
              "command) — the agent's shell and cwd are untouched. Treat their "
              "effects on files and processes as already applied.")
    return "<manual_mode>\n" + header + "\n\n" + "\n".join(parts) + "\n</manual_mode>"


class _ManualTerminal:
    """The live process behind Coder's hand-typed `>` prompt.

    Deliberately NOT Sandbox.run(): that blocks until the command exits and hands
    back one blob, which is fine for an agent tool call but useless at a prompt —
    `ping 8.8.8.8` would show nothing until it died. This spawns the command in its
    OWN process group, streams stdout/stderr to the terminal as they arrive, and can
    deliver a real SIGINT to that group, which is what Ctrl+C actually does.

    One command at a time, because there is one prompt. Output is flushed in small
    batches (~80ms) rather than per line, so a chatty command can't drown the UI
    thread in evaluate_js calls.
    """

    FLUSH_MS = 0.08

    def __init__(self):
        self._proc = None
        self._lock = threading.Lock()
        self._buf = []
        self._buf_lock = threading.Lock()
        # The RUNNING command's record — used ONLY by interrupt() to flag it.
        # Everything else (reader, finalize) holds the record by closure: a
        # stale reader kept alive by an orphaned child that still owns the
        # pipe must keep writing into ITS OWN command's record, never into
        # whatever command runs next.
        self._rec = None

    def is_running(self):
        with self._lock:
            return self._proc is not None and self._proc.poll() is None

    # ---- output pump -------------------------------------------------------
    def _emit(self, line, rec=None):
        with self._buf_lock:
            self._buf.append(line)
            if rec is not None:
                # head+tail windows, so an endless `ping` can't grow the record
                # unbounded while still keeping the start and the ending
                rec["total"] += 1
                if rec["total"] <= _MANUAL_HEAD_TAIL:
                    rec["head"].append(line)
                else:
                    rec["tail"].append(line)
                    if len(rec["tail"]) > _MANUAL_HEAD_TAIL:
                        rec["tail"].pop(0)

    def _flush(self):
        with self._buf_lock:
            if not self._buf:
                return
            lines, self._buf = self._buf, []
        if not webview_window:
            return
        try:
            payload = json.dumps(lines, ensure_ascii=False)
            payload = _js_escape(payload)
            webview_window.evaluate_js(
                f"window.shellTermLines && window.shellTermLines('{payload}')"
            )
        except Exception:
            debug_exception("shell term flush")

    def _pump(self, proc):
        while proc.poll() is None:
            time.sleep(self.FLUSH_MS)
            self._flush()
        self._flush()   # drain whatever landed in the final moments

    def _read(self, pipe, rec=None):
        try:
            for raw in iter(pipe.readline, b""):
                if not raw:
                    break
                self._emit(raw.decode("utf-8", errors="replace").rstrip("\r\n"), rec)
        except Exception:
            pass
        finally:
            try:
                pipe.close()
            except Exception:
                pass

    # ---- lifecycle ---------------------------------------------------------
    def start(self, command, cwd, session_id=None):
        """Spawn `command`. Returns (started, error_message)."""
        if self.is_running():
            return False, "a command is already running — press Ctrl+C to stop it"

        if IS_WINDOWS:
            shell, flags = "powershell", ["-NoProfile", "-Command"]
            # own group so CTRL_BREAK_EVENT reaches it and not us
            kwargs = {"creationflags": getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)}
        else:
            # The platform's own shell: zsh on macOS, bash on Linux.
            shell, flags = ("/bin/zsh" if IS_MAC else "/bin/bash"), ["-c"]
            kwargs = {"start_new_session": True}   # setsid -> killpg targets only the child

        try:
            # The program run is the shell; the typed line is its argument, as a
            # terminal passes it. The list is written here so code scanning can
            # see that (py/command-line-injection reads only an inline list).
            proc = subprocess.Popen(
                [shell, *flags, command], cwd=cwd,
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                bufsize=0, **kwargs
            )
        except Exception as e:
            return False, error_text(e)

        # one record per command: everything the user saw, plus how it ended —
        # harvested into <manual_mode> for the next agent run. The reader and
        # _wait hold it by CLOSURE (identity-safe); the slot only serves
        # interrupt()'s flag, guarded by `is` checks.
        rec = {"cmd": command, "cwd": cwd, "session_id": session_id,
               "head": [], "tail": [], "total": 0, "interrupted": False}
        with self._lock:
            self._proc = proc
        with self._buf_lock:
            self._rec = rec

        reader = threading.Thread(target=self._read, args=(proc.stdout, rec), daemon=True)
        reader.start()
        threading.Thread(target=self._pump, args=(proc,), daemon=True).start()

        def _wait():
            code = proc.wait()
            # Give the reader a moment to drain the pipe's tail. Short on
            # purpose: an orphaned child holding the pipe would make a longer
            # join delay shellTermEnd (the prompt unlock) by its full timeout.
            reader.join(timeout=0.5)
            self._flush()
            with self._lock:
                if self._proc is proc:
                    self._proc = None
            with self._buf_lock:
                if self._rec is rec:
                    self._rec = None
            _finish_manual_record(rec, code)
            if webview_window:
                try:
                    webview_window.evaluate_js(
                        f"window.shellTermEnd && window.shellTermEnd({int(code)})"
                    )
                except Exception:
                    debug_exception("shell term end")

        threading.Thread(target=_wait, daemon=True).start()
        return True, ""

    def interrupt(self):
        """Ctrl+C: SIGINT the process GROUP (so pipelines and children go too),
        then SIGKILL anything still alive a moment later."""
        with self._lock:
            proc = self._proc
        if proc is None or proc.poll() is not None:
            return False
        with self._buf_lock:
            # flag before signalling — the process may die instantly
            if self._rec is not None:
                self._rec["interrupted"] = True
        try:
            if IS_WINDOWS:
                proc.send_signal(getattr(signal, "CTRL_BREAK_EVENT", signal.SIGTERM))
            else:
                os.killpg(os.getpgid(proc.pid), signal.SIGINT)
        except Exception:
            try:
                proc.terminate()
            except Exception:
                pass

        def _sigkill():
            time.sleep(1.5)
            if proc.poll() is None:
                try:
                    if IS_WINDOWS:
                        proc.kill()
                    else:
                        os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
                except Exception:
                    pass

        threading.Thread(target=_sigkill, daemon=True).start()
        return True


_manual_terminal = None


def _manual_term():
    global _manual_terminal
    if _manual_terminal is None:
        _manual_terminal = _ManualTerminal()
    return _manual_terminal


def _short_cwd(path):
    """Prompt-friendly cwd: the home prefix collapsed to ~ (…/a/b/c stays as-is)."""
    try:
        home = str(Path.home())
        p = str(path or "")
        return "~" + p[len(home):] if p.startswith(home) else p
    except Exception:
        return str(path or "")


@app.route('/api/shell-cwd', methods=['GET'])
def shell_cwd():
    """Where the hand-typed terminal currently is — the frontend shows this in the
    prompt while it's focused, so `cd` is obvious."""
    try:
        cwd = _get_manual_shell().get_cwd()
        return jsonify({'cwd': cwd, 'short': _short_cwd(cwd)})
    except Exception as e:
        debug_exception('shell_cwd API')
        return jsonify({'error': error_text(e)}), 500


@app.route('/api/shell-exec', methods=['POST'])
def shell_exec():
    """Coder → a command the USER typed at the `>` prompt. No agent, no LLM.

    Runs through the same Sandbox the coder's shell tool uses, so it's zsh on
    macOS / bash on Linux / PowerShell on Windows, the cwd persists between commands, and the
    macOS TCC-popup watcher still applies. trusted=True skips the agent-oriented
    blocked-path guard: the person typing is the one running it.
    """
    from flask import request
    try:
        data = request.get_json() or {}
        command = (data.get('command') or '').strip()
        # which CHAT the terminal belongs to right now — tags the manual-mode
        # record so another chat's next run never sees this command
        session_id = data.get('session_id') or None
        if not command:
            return jsonify({'error': 'Missing command'}), 400

        sh = _get_manual_shell()

        # `cd` has to move the Sandbox's own working dir — run as a subprocess it
        # would change directory, exit, and leave nothing behind.
        if command == 'cd' or command.startswith('cd '):
            # Sandbox._validate_path resolves relative to the cwd and does NOT expand `~`,
            # so `cd ~/Desktop` would look for "<cwd>/~/Desktop". Expand it here, and drop
            # any quotes the user wrapped a spaced path in.
            target = command[2:].strip().strip('"\'') or '~'
            res = sh.cd(os.path.expanduser(target))
            ok = bool(res.get('success'))
            output = '' if ok else (res.get('error') or 'Directory not found')
            # recorded too — a `cd` changes what the user's later commands mean
            # (the record's cwd is the RESULTING directory)
            _queue_manual_record({
                'cmd': command, 'cwd': sh.get_cwd(), 'session_id': session_id,
                'status': 'success' if ok else 'error', 'exit_code': None,
                'output': output,
            })
            return jsonify({
                'output': output,
                'status': 'success' if ok else 'error',
                'cwd': sh.get_cwd(),
                'short': _short_cwd(sh.get_cwd()),
            })

        # Everything else runs LIVE: the route returns as soon as the process is
        # spawned and its output is pushed to the terminal line by line, so `ping`
        # scrolls as it happens instead of appearing only once it dies.
        started, err = _manual_term().start(command, sh.get_cwd(), session_id)
        if not started:
            _queue_manual_record({
                'cmd': command, 'cwd': sh.get_cwd(), 'session_id': session_id,
                'status': 'error', 'exit_code': None, 'output': err,
            })
            return jsonify({'output': err, 'status': 'error',
                            'cwd': sh.get_cwd(), 'short': _short_cwd(sh.get_cwd())}), 200
        return jsonify({'status': 'started',
                        'cwd': sh.get_cwd(), 'short': _short_cwd(sh.get_cwd())})

    except Exception as e:
        debug_exception('shell_exec API')
        return jsonify({'error': error_text(e)}), 500


@app.route('/api/shell-kill', methods=['POST'])
def shell_kill():
    """Ctrl+C at the `>` prompt — interrupt whatever is running, exactly as a
    terminal would: SIGINT to the whole process group first, SIGKILL only if it
    refuses to die."""
    try:
        killed = _manual_term().interrupt()
        return jsonify({'status': 'killed' if killed else 'idle'})
    except Exception as e:
        debug_exception('shell_kill API')
        return jsonify({'error': error_text(e)}), 500


@app.route('/api/stop-agent', methods=['POST'])
def stop_agent():
    """Stop the currently running agent.

    The run is RETIRED here, not when it actually unwinds. It may be parked in
    an LLM call and only notice the stop when that call returns seconds later —
    by then the user may already have sent the next task. Clearing the run id
    (same as New chat) makes every late push it still makes — chain events,
    watcher reads, its own complete/error — fail run_is_current() and be
    dropped, so a discarded run can never repaint the run that replaced it.
    Its memory is still saved: save_run runs before that guard in run_agent's
    finally."""
    global active_agent_stop_event, active_agent_session_id
    if active_agent_stop_event:
        active_agent_stop_event.set()
        _stop_run_recording(active_agent_session_id, tail=1.0)
        active_agent_session_id = None
        # Kill the Coder run's whole process tree RIGHT NOW. Waiting for
        # the run to unwind is too late: agent_wait terminates the coder itself
        # within a second of seeing the stop event, and once that parent is dead
        # the minions it spawned can no longer be resolved from its pid - they
        # would keep running and keep burning API calls. Killing here, while the
        # coder is still alive, takes the minions down with it.
        try:
            _kill_process_trees(list(_active_coder_pids))
            _active_coder_pids.clear()
        except Exception:
            debug_exception("stop_agent tree kill")
        return jsonify({'status': 'stopped'})
    return jsonify({'status': 'no_agent_running'})


# The question a Browser run is waiting on (its user_choice / ask_user, see
# ask_in_page in _start_agent_run), while one is up.
_question = None
_question_lock = threading.Lock()


@app.route('/api/user-answer', methods=['POST'])
def user_answer():
    """The user's answer from the question box (chat_input/user_choice): {pick,
    text}, the row picked and its words. The waiting run goes on with it."""
    from flask import request
    data = request.get_json() or {}
    with _question_lock:
        waiting = _question
    if waiting is None:
        return jsonify({'status': 'no_question'})
    try:
        pick = int(data.get('pick') or 0)
    except (TypeError, ValueError):
        pick = 0
    waiting["answer"] = (pick, str(data.get('text') or '').strip())
    waiting["event"].set()
    return jsonify({'status': 'ok'})


def _pause_question(wait=0.0):
    """The run waiting on a question (ask_in_page) ends saved as waiting with
    it, not as stopped by the user: the user left it (New chat, another chat,
    a new task, the app closing). Retired first, so nothing it still sends
    reaches the page. With wait, until its save is done (at most that many
    seconds). Returns whether a question was waiting."""
    global active_agent_session_id
    with _question_lock:
        waiting = _question
    if waiting is None:
        return False
    waiting["paused"] = True
    active_agent_session_id = None
    waiting["stop"].set()
    run = _run_thread
    if wait and run is not None and run is not threading.current_thread():
        run.join(wait)
    return True


def _pause_question_on_quit():
    """The window's closing hook: a question still waiting ends saved as
    waiting (_pause_question), as quitting skips the run's own save. Returns
    None, so the close is never cancelled."""
    try:
        _pause_question(wait=5.0)
    except Exception:
        debug_exception("pause question on quit")


@app.route('/api/leave-question', methods=['POST'])
def leave_question():
    """Another chat opened while this one's question waits (chat.js openChat):
    the run ends saved as waiting, and this chat asks it again when opened."""
    return jsonify({'status': 'paused' if _pause_question(wait=5.0) else 'no_question'})


@app.route('/api/new-chat', methods=['POST'])
def new_chat():
    """The user abandoned the live view (New chat). Stop any running agent and
    invalidate its run id so late pushes — the todo/milestone watchers' final
    reads and the run-end agentComplete/Agent-Notes — can't repaint the freshly
    reset UI. The run's memory is still persisted: save_run executes before the
    session-id push guard in run_agent's finally. A run waiting on a question
    is saved as waiting with it (_pause_question)."""
    global active_agent_stop_event, active_agent_session_id
    _stop_run_recording(active_agent_session_id)
    _pause_question()
    active_agent_session_id = None
    if active_agent_stop_event:
        active_agent_stop_event.set()
    # Release the iPhone too. Switching modes kills the WDA session, but New
    # chat resets the mode picker with a SILENT set — deliberately no
    # agentmode:changed, so no side effects — and the phone disconnect was one
    # of the side effects it skipped: the UI showed Computer use while the
    # "Automation Running" overlay stayed on the phone. Deactivate is
    # idempotent (no session -> no-op) and phone-first (~1s), but that second
    # belongs to a background thread, not this endpoint's response.
    threading.Thread(target=_release_iphone, daemon=True).start()
    # The Android phone's helper the same way.
    threading.Thread(target=_release_android, daemon=True).start()
    return jsonify({'status': 'ok'})


def _release_iphone():
    """Best-effort WDA teardown — safe to call whether or not a session exists."""
    try:
        from AutoCua.ios_connector.session import wda_session
        wda_session.deactivate()
    except Exception:
        debug_exception("release iphone")
    _stop_simulator()


def _release_android():
    """Stop the Android phone's helper — safe to call whether or not it runs."""
    try:
        from AutoCua.android_connector.session import android_session
        android_session.deactivate()
    except Exception:
        debug_exception("release android")
    _stop_emulator()


def _stop_simulator():
    """Shut down the iOS Simulator that Simulation started, if one runs."""
    if not IS_MAC:
        return
    try:
        from AutoCua.ios_connector.sim_session import sim_session
        sim_session.deactivate()
    except Exception:
        debug_exception("stop simulator")


# Simulation on Android: ONE emulator, booted at the first pick and kept for
# the runs after it, until Android is left, New chat or the app closes.
_emulator = {"session": None}
_emulator_lock = threading.Lock()


def _start_emulator():
    """The emulator up (booted now, or the one already running) and the phone
    helper on it, as /api/android/activate answers for a phone."""
    from AutoCua.android_connector.session import SERIAL_ENV, android_session
    with _emulator_lock:
        emu = _emulator["session"]
        if emu is None or emu.proc is None or emu.proc.poll() is not None:
            android_session.deactivate()   # a real phone's helper goes first
            from AutoCua.android_connector.emulator import EmulatorSession
            emu = EmulatorSession()
            res = emu.activate()
            if not res.get("ok"):
                return {"ok": False, "state": "error", "error": res.get("error") or "the emulator did not start"}
            _emulator["session"] = emu
        if android_session.serial not in (None, emu.serial):
            android_session.deactivate()   # still on a real phone
        # The screen reader starts the helper again mid-run on this serial,
        # so a phone plugged in too is never taken; no Wi-Fi for an emulator.
        os.environ[SERIAL_ENV] = emu.serial
        android_session.link = None
        return android_session.activate(emu.serial)


def _stop_emulator():
    """Stop Simulation's emulator, if one runs, and unpin its serial."""
    from AutoCua.android_connector.session import SERIAL_ENV
    with _emulator_lock:
        emu, _emulator["session"] = _emulator["session"], None
    if emu is None:
        return
    if os.environ.get(SERIAL_ENV) == emu.serial:
        os.environ.pop(SERIAL_ENV, None)
    try:
        from AutoCua.android_connector.session import android_session
        if android_session.serial == emu.serial:
            android_session.deactivate()   # its helper goes with it
        emu.deactivate()
    except Exception:
        debug_exception("stop emulator")


@app.route('/api/open-github', methods=['POST'])
def open_github():
    """Open the project's GitHub repo in the SYSTEM browser (a plain link would
    navigate the pywebview window itself). Fixed URL — no arbitrary-URL opener."""
    try:
        import webbrowser
        webbrowser.open("https://github.com/ComputerUseAgent/AutoCua")
        return jsonify({'status': 'ok'})
    except Exception:
        debug_exception("open_github")
        return jsonify({'error': 'failed'}), 500


@app.route('/api/ai-browser', methods=['POST'])
def make_ai_browser():
    """The left bar's AI Browser button (ui/ai_browser/ai_browser.tsx): makes
    the AI Browser app (AutoCua/ai_browser) for this Python, with this app's
    data folder, .env and working folder, and keeps it in the dock (macOS,
    GNOME). Opening it runs this module with no window (--ai-browser,
    _run_ai_browser) behind Chrome with the extension. Made again on each
    press. Not in a packaged build: there is no Python to start it with."""
    if IS_COMPILED:
        return jsonify({'error': 'not in this build'}), 400
    try:
        import AutoCua
        from AutoCua import env_file
        from AutoCua.ai_browser import create_app
        made = create_app(sys.executable, os.getcwd(), str(data_root()), str(env_file()),
                          str(Path(AutoCua.__file__).resolve().parent.parent))
        return jsonify({'status': 'ok', **made})
    except Exception as e:
        debug_exception("ai_browser")
        return jsonify({'error': str(e)}), 500


@app.route('/api/voice/model', methods=['GET', 'POST'])
def voice_model():
    """What voice mode hears with (AutoCua_data/voice_model): is it here, and
    how its download goes. A POST starts that: the person's click on the
    robot that asks for it (ui/voice_mode/voice_model.tsx) is the yes.
    AutoCua/utils/voice_model.rs fetches it."""
    from flask import request
    try:
        from AutoCua.voice_to_text import voice_model as model
        return jsonify(model(str(data_root() / 'voice_model'), request.method == 'POST'))
    except Exception as e:
        debug_exception("voice_model")
        return jsonify({'error': str(e)}), 500


@app.route('/api/voice/hear', methods=['POST'])
def voice_hear():
    """Voice mode's sound (ui/voice_mode/voice_ear.ts), piece by piece: 16 kHz,
    one channel, 16 bit. The answer is what AutoCua/voice_to_text hears in it:
    `said`, the words that are final since the answer before, and `live`, the
    ones after them. Its model is in AutoCua_data/voice_model."""
    from flask import request
    try:
        from AutoCua.voice_to_text import hear
        said, live = hear(request.args['id'], str(data_root() / 'voice_model'), request.get_data())
        return jsonify({'said': said, 'live': live})
    except Exception as e:
        debug_exception("voice_hear")
        return jsonify({'error': str(e)}), 500


@app.route('/api/voice/stop', methods=['POST'])
def voice_stop():
    """Voice mode closed: its model leaves the memory."""
    from flask import request
    try:
        from AutoCua.voice_to_text import stop
        stop(request.args['id'])
        return jsonify({'status': 'ok'})
    except Exception as e:
        debug_exception("voice_stop")
        return jsonify({'error': str(e)}), 500


# =============================================================================
# Flask routes — skills (the Skills stage's Computer-use tab: list / preview /
# delete the active platform's AutoCua_data/skills/<platform>/*.md — the user's
# own skills; the defaults shipped in AutoCua/default_skills/<platform>/ are
# listed and previewed read-only. Same code serves windows on Windows and mac
# on Mac)
# =============================================================================
from werkzeug.exceptions import HTTPException


def _skills_dir():
    """The active platform's skill-markdown folder — AutoCua_data/skills/
    <windows|mac|ios>/, OUTSIDE the install folder so uninstalling never
    deletes the user's edited skills. `?platform=ios` selects the iOS folder
    (iOS is driven from a Mac, so it is never the host default)."""
    from flask import request, abort
    plat = (request.args.get("platform") or "").strip().lower() if request else ""
    if plat == "ios":
        return skills_dir("ios")
    if plat and plat != skills_platform():
        abort(400, f"unknown platform '{plat}' - this host serves '{skills_platform()}' and 'ios'")
    return skills_dir()


def _default_skills():
    """The shipped defaults for the platform the request selects
    ({filename: text}), read-only."""
    from flask import request
    plat = (request.args.get("platform") or "").strip().lower() if request else ""
    return default_skills("ios" if plat == "ios" else None)


def _safe_skill_path(name):
    """Resolve a skill filename inside the skills dir, or None. Only bare
    '<something>.md' basenames are accepted — no separators, no traversal.
    Extension check is case-insensitive to match Windows' case-insensitive
    glob in list_skills (a listed FOO.MD must also preview/delete)."""
    if (not name or not name.lower().endswith('.md')
            or '/' in name or '\\' in name or name != os.path.basename(name)
            or name.startswith('.')):
        return None
    p = _skills_dir() / name
    return p if p.is_file() else None


@app.route('/api/skills', methods=['GET'])
def list_skills():
    """List the platform's skill .md files (sorted, names only) for the
    Skills stage's default list view."""
    try:
        d = _skills_dir()
        files = sorted((f.name for f in d.glob('*.md')), key=str.lower) if d.is_dir() else []
        defaults = sorted((n for n in _default_skills() if n.lower().endswith('.md')), key=str.lower)
        return jsonify({'skills': files, 'defaults': defaults})
    except HTTPException:
        raise
    except Exception:
        debug_exception("list_skills")
        return jsonify({'skills': [], 'defaults': []})


class _SkillsIndexError(Exception):
    """skills.json exists but is not valid JSON - never overwrite it blindly."""


def _load_skills_index(idx):
    """skills.json as a dict ({} when absent). Raises _SkillsIndexError on a
    corrupt file so the caller can refuse instead of wiping every mapping."""
    if not idx.is_file():
        return {}
    try:
        with open(idx, 'r', encoding='utf-8') as f:
            loaded = json.load(f)
    except Exception:
        raise _SkillsIndexError()
    return loaded if isinstance(loaded, dict) else {}


def _save_skills_index(idx, data):
    """Atomic rewrite - the agent falls back to empty mappings on a broken index."""
    tmp = idx.with_suffix('.json.tmp')
    with open(tmp, 'w', encoding='utf-8') as f:
        json.dump(data, f, indent=2)
        f.write('\n')
    os.replace(tmp, idx)


_RESERVED_STEMS = re.compile(r'^(con|prn|aux|nul|com[1-9]|lpt[1-9])$', re.IGNORECASE)
_HOST_RE = re.compile(r'^[a-z0-9-]+(\.[a-z0-9-]+)+$', re.IGNORECASE)
# A dotted single word is an app, not a host, when its last label is a file /
# code suffix rather than a TLD: "Xcode.app", "Node.js", "setup.exe".
_NOT_TLD = {'app', 'exe', 'js', 'ts', 'py', 'sh', 'md', 'txt', 'dmg', 'pkg', 'msi', 'bat', 'zip'}


def _skill_target(target):
    """Classify the Computer add form's 'Link / Application' field the way the
    agent's DomainKnowledgeService will look it up: ('browser', host) for a
    URL / domain, ('os', app name) otherwise. A host is derived like the
    matcher derives it from the omnibox (no scheme, userinfo, port, path,
    query, fragment or www.) so the key actually matches at runtime."""
    t = target.strip()
    bare = re.sub(r'^[a-z][a-z0-9+.-]*://', '', t, flags=re.IGNORECASE)
    host = re.split(r'[/?#]', bare, 1)[0].rsplit('@', 1)[-1]
    host = re.sub(r':\d+$', '', host).strip().lower()
    last = host.rsplit('.', 1)[-1] if '.' in host else ''
    looks_url = ('://' in t or bare.lower().startswith('www.') or '/' in bare
                 or (_HOST_RE.match(host) and last.isalpha() and last not in _NOT_TLD))
    if not looks_url:
        return 'os', t
    if host.startswith('www.'):
        host = host[4:]
    return 'browser', host


@app.route('/api/skills', methods=['POST'])
def create_skill():
    """Create a skill .md AND register it in skills.json so the agent loads it.
    Body: {content, app?, bundle_id?, target?, name?}. Mobile (?platform=ios):
    `app` (the name on the home screen, required) and optional `bundle_id`
    map to the file under "apps". Computer: `target` is a URL/domain ->
    "browser", else an app name -> "os" (the two maps DomainKnowledgeService
    matches on). The file is named after the app / host unless `name` is
    given. A key that already points at another skill is refused (409), and
    the index is validated BEFORE the .md is written so a failure never
    leaves an unregistered file behind."""
    from flask import request
    try:
        data = request.get_json(silent=True) or {}
        content = data.get('content')
        is_mobile = (request.args.get('platform') or '').strip().lower() == 'ios'
        app_name = str(data.get('app') or '').strip()
        bundle_id = str(data.get('bundle_id') or '').strip()
        target = str(data.get('target') or '').strip()
        raw = str(data.get('name') or '').strip()
        if not isinstance(content, str) or not content.strip():
            return jsonify({'error': 'Write the skill text'}), 400

        # The mappings this skill will own, in the agent's own index shape.
        mappings = []                                  # (bucket, key)
        if is_mobile:
            if not app_name:
                return jsonify({'error': 'The app name (as shown on the home screen) is required'}), 400
            mappings.append(('apps', app_name))
            if bundle_id:
                mappings.append(('apps', bundle_id))
            raw = raw or app_name
        else:
            if not target:
                return jsonify({'error': 'Enter a link or application name'}), 400
            bucket, key = _skill_target(target)
            if not key:
                return jsonify({'error': 'Could not read a domain from that link'}), 400
            mappings.append((bucket, key))
            raw = raw or (key.split('.')[0] if bucket == 'browser' else key)

        # Bare filename only: spaces -> _, keep [A-Za-z0-9._-], force .md
        stem = re.sub(r'[^A-Za-z0-9._-]+', '_', raw[:-3] if raw.lower().endswith('.md') else raw).strip('._-').lower()
        if not stem or _RESERVED_STEMS.match(stem):
            return jsonify({'error': 'Invalid skill name'}), 400
        name = stem + '.md'
        d = _skills_dir()
        d.mkdir(parents=True, exist_ok=True)
        p = d / name
        if p.exists():
            return jsonify({'error': f'{name} already exists - open it and Edit instead'}), 409
        defaults = _default_skills()
        if name in defaults:
            return jsonify({'error': f'{name} is a default skill - pick another name'}), 409

        # Validate the index and the keys before anything is written. The
        # defaults' index counts too: the agent reads both, default first.
        idx = d / 'skills.json'
        try:
            index = _load_skills_index(idx)
        except _SkillsIndexError:
            return jsonify({'error': 'skills.json is not valid JSON - fix it first'}), 500
        try:
            default_index = json.loads(defaults.get('skills.json') or '{}')
        except Exception:
            default_index = {}
        for bucket, key in mappings:
            for m in (index.get(bucket), default_index.get(bucket)):
                if isinstance(m, dict):
                    for existing, owner in m.items():
                        if existing.lower() == key.lower() and owner != name:
                            return jsonify({'error': f'"{existing}" already points at {owner} - edit that skill instead'}), 409

        tmp = p.parent / (p.name + '.tmp')
        with open(tmp, 'w', encoding='utf-8') as f:
            f.write(content)
        os.replace(tmp, p)
        try:
            for bucket, key in mappings:
                m = index.get(bucket)
                if not isinstance(m, dict):
                    m = index[bucket] = {}
                m[key] = name
            _save_skills_index(idx, index)
        except Exception:
            # Never leave an unregistered .md the UI can't re-register.
            try:
                p.unlink()
            except OSError:
                pass
            raise
        return jsonify({'status': 'created', 'name': name, 'mapped': [k for _, k in mappings]})
    except HTTPException:
        raise                                   # _skills_dir's abort(400) for an unknown ?platform
    except Exception:
        debug_exception("create_skill")
        return jsonify({'error': 'Failed to create'}), 500


@app.route('/api/skills/<name>', methods=['GET'])
def get_skill(name):
    """A single skill file's raw markdown, for the preview view. A shipped
    default is served too, flagged read-only (Edit/Delete are user-only)."""
    try:
        p = _safe_skill_path(name)
        if not p:
            defaults = _default_skills()
            if name in defaults and name.lower().endswith('.md') and name == os.path.basename(name):
                return jsonify({'name': name, 'content': defaults[name], 'default': True})
            return jsonify({'error': 'Not found'}), 404
        with open(p, 'r', encoding='utf-8', errors='replace') as f:
            return jsonify({'name': name, 'content': f.read()})
    except HTTPException:
        raise
    except Exception:
        debug_exception("get_skill")
        return jsonify({'error': 'Failed'}), 500


@app.route('/api/skills/<name>', methods=['PUT'])
def save_skill(name):
    """Overwrite an EXISTING skill .md with edited content from the preview's
    Edit mode. Atomic write (temp + replace) so a crash can't truncate the
    skill; the .tmp never matches list_skills' *.md glob."""
    from flask import request
    try:
        p = _safe_skill_path(name)
        if not p:
            return jsonify({'error': 'Not found'}), 404
        data = request.get_json(silent=True) or {}
        content = data.get('content')
        if not isinstance(content, str):
            return jsonify({'error': 'Bad content'}), 400
        tmp = p.parent / (p.name + '.tmp')
        with open(tmp, 'w', encoding='utf-8') as f:
            f.write(content)
        os.replace(tmp, p)
        return jsonify({'status': 'saved'})
    except HTTPException:
        raise
    except Exception:
        debug_exception("save_skill")
        return jsonify({'error': 'Failed to save'}), 500


@app.route('/api/skills/<name>', methods=['DELETE'])
def delete_skill(name):
    """Delete a skill .md (idempotent) and scrub any skills.json entries that
    pointed at it, so the agent's site/app→skill index never dangles."""
    try:
        p = _safe_skill_path(name)
        if p:
            p.unlink()
        try:
            idx = _skills_dir() / 'skills.json'
            if idx.is_file():
                with open(idx, 'r', encoding='utf-8') as f:
                    data = json.load(f)
                changed = False
                for mapping in data.values():
                    if isinstance(mapping, dict):
                        for key in [k for k, v in mapping.items() if v == name]:
                            del mapping[key]
                            changed = True
                if changed:
                    # Atomic rewrite: never leave skills.json truncated if we
                    # die mid-dump (the agent falls back to empty mappings on a
                    # broken index, silently disabling all skill injection).
                    tmp = idx.with_suffix('.json.tmp')
                    with open(tmp, 'w', encoding='utf-8') as f:
                        json.dump(data, f, indent=2)
                    os.replace(tmp, idx)
        except Exception:
            debug_exception("delete_skill_index")
        return jsonify({'status': 'deleted'})
    except HTTPException:
        raise
    except Exception:
        debug_exception("delete_skill")
        return jsonify({'error': 'Failed to delete'}), 500


# =============================================================================
# Flask routes — chat history
# =============================================================================
@app.route('/api/chats', methods=['GET'])
def list_chats():
    """List saved chat sessions (newest-first) for the left-bar history list.
    The extension's chats are not the app's: its panel's History lists them
    (_ext_chats)."""
    try:
        return jsonify([c for c in conversation.list_sessions() if c.get("agent_mode") != _EXT_MODE])
    except Exception:
        debug_exception("list_chats")
        return jsonify([])


@app.route('/api/chats/<chat_id>', methods=['GET'])
def get_chat(chat_id):
    """Reopen payload: name + last done message + context_tokens/context_cap (the
    memory bar's last context size and its fixed 300k budget) for the chat.

    Each exchange also carries `task_html`/`done_html` — the Markdown rendered
    by ui/markdown.py, same as the live run-end path — so a reopened chat
    reads identically to the notes that were on screen when the run finished.
    The raw `task`/`done_message` stay in the payload for any consumer that
    wants plain text. A recorded run's exchange carries its `video_url`."""
    try:
        data = conversation.get_session(chat_id)
        if not data:
            return jsonify({'error': 'Not found'}), 404
        _render_exchange_html(data.get('exchanges'))
        _exchange_videos(data.get('exchanges'))
        data['last_done_message_html'] = md_render(data.get('last_done_message', ''))
        return jsonify(data)
    except Exception:
        debug_exception("get_chat")
        return jsonify({'error': 'Failed'}), 500


@app.route('/api/chats/<chat_id>', methods=['DELETE'])
def delete_chat(chat_id):
    """Delete a saved chat session (folder + index entry). Idempotent."""
    try:
        conversation.delete_session(chat_id)
        return jsonify({'status': 'deleted'})
    except Exception:
        debug_exception("delete_chat")
        return jsonify({'error': 'Failed to delete'}), 500


def _read_main_system_prompt(agent_mode=None):
    """Best-effort read of the system prompt of the agent that owns a chat, so
    a downloaded conversation log shows the same SYSTEM PROMPT block as a
    autocua.py run: the coder's for a Coder chat, else the computer-use
    agent's for this system (AutoCua/computer/<platform>). Only for chats
    saved without their exact log."""
    try:
        if agent_mode == "coder":
            p = Path(__file__).resolve().parent.parent / "coder" / "main" / "system_prompt.md"
        else:
            p = Path(__file__).resolve().parent.parent / "computer" / PLATFORM_PKG / "system_prompt.md"
        with open(p, "r", encoding="utf-8") as f:
            return f.read()
    except Exception:
        return ""


@app.route('/api/chats/<chat_id>/download', methods=['POST'])
def download_chat(chat_id):
    """Debug: write a session's saved memory as a human-readable conversation log
    (.txt) to the user's Downloads folder and return the saved path."""
    try:
        mode = (conversation.get_session(chat_id) or {}).get("agent_mode")
        path = conversation.export_to_downloads(chat_id, system_prompt=_read_main_system_prompt(mode))
        if not path:
            return jsonify({'error': 'Nothing saved for this chat yet'}), 404
        return jsonify({'status': 'saved', 'path': path})
    except Exception:
        debug_exception("download_chat")
        return jsonify({'error': 'Failed to export'}), 500


# Set once the server is listening; _app_port is then the port it got.
_server_up = threading.Event()


def start_server():
    """Serve the app on AutoCua's own port (APP_PORT), loopback only on every
    OS: the Telegram bot long-polls Telegram outbound, and nothing on another
    device needs to reach it. If another program holds the port, this run is
    served on a free one instead and nothing is killed: _use_port tells the
    window where, and the banners inherit it."""
    import socket
    from werkzeug.serving import make_server
    host = '127.0.0.1'
    # Bound here and handed to werkzeug, which would exit the whole process
    # on a taken port instead of raising.
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    if IS_WINDOWS:
        # Held exclusively: Windows otherwise lets another program's
        # SO_REUSEADDR socket bind the same port while we are serving on it.
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
    else:
        # Rebind at once after a restart. Nothing else can bind this address
        # while we listen on it.
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        sock.bind((host, APP_PORT))
    except OSError:
        sock.bind((host, 0))
        print(f"[port] {APP_PORT} is held by another program; AutoCua is on "
              f"{sock.getsockname()[1]} this run", flush=True)
    sock.listen(128)
    port = sock.getsockname()[1]
    server = make_server(host, port, app, threaded=True, fd=sock.fileno())
    _use_port(port)
    _server_up.set()
    server.serve_forever()


# =============================================================================
# Order-sensitive bootstrap (runs at import time — keep the original ordering)
# =============================================================================

# -----------------------------------------------------------------------------
# Banner subprocess stdio reconnection (MUST run before the std-fixup below)
# -----------------------------------------------------------------------------
# When AutoCua.exe is re-exec'd as a banner subprocess via --banner-mode, the
# parent's subprocess.Popen wires fd 0/1 to the pipes it drives the wizard with.
# But the Windows GUI-subsystem binary sets sys.stdin/stdout to None even though
# the OS-level fds are valid pipe handles inherited from the parent. Wrap those
# fds here BEFORE the `if sys.stdout is None` block replaces stdin/stdout with
# /dev/null and severs the JSON-stdio protocol with the parent.
if "--banner-mode" in sys.argv:
    try:
        sys.stdin = os.fdopen(0, "r", encoding="utf-8", errors="replace")
    except Exception:
        pass
    try:
        # buffering=1 → line-buffered, so each JSON line reaches the parent at once.
        sys.stdout = os.fdopen(1, "w", encoding="utf-8", errors="replace", buffering=1)
    except Exception:
        pass
    if sys.stderr is None:
        try:
            sys.stderr = os.fdopen(2, "w", encoding="utf-8", errors="replace", buffering=1)
        except Exception:
            try:
                sys.stderr = open(os.devnull, "w", encoding="utf-8")
            except Exception:
                pass

# -----------------------------------------------------------------------------
# Fix for bundled app (MUST be before any print statements). This module is
# only imported for UI mode (autocua.py with UI = True), so there is no terminal
# run to skip; only --banner-mode is skipped, the subprocess already wired its
# stdio above.
# -----------------------------------------------------------------------------
if "--banner-mode" not in sys.argv:
    # The streams themselves are reconfigured, never wrapped again: a second
    # wrapper over the same buffer dies with the first one. Nothing but
    # sys.__stdout__ held the old wrapper, so when any module later rebinds
    # sys.stdout, the wrapper is collected and its finaliser closes the buffer
    # both share, and from then on every print in the app raises "I/O
    # operation on closed file" (a run from Telegram did, 2026-10-30).
    if sys.stdout is None:
        sys.stdout = open(os.devnull, 'w', encoding='utf-8')
    else:
        try:
            sys.stdout.reconfigure(encoding='utf-8', errors='replace')
        except (AttributeError, ValueError):
            pass

    if sys.stderr is None:
        sys.stderr = open(os.devnull, 'w', encoding='utf-8')
    else:
        try:
            sys.stderr.reconfigure(encoding='utf-8', errors='replace')
        except (AttributeError, ValueError):
            pass

# -----------------------------------------------------------------------------
# Embedded resource loader (Nuitka) — patch open() before any runtime file read.
# -----------------------------------------------------------------------------
if IS_COMPILED:
    setup_embedded_resources()

# =============================================================================
# Native window styling + centering (the "critical bit")
# =============================================================================

# Pure white, used to colour the native title bar (pywebview) on macOS,
# Windows and Linux; the Chromium shell draws its own bar in it
# (AutoCua/desktop/main.js BACKGROUND). KEEP IN SYNC with the app/splash
# background in ui/ (style.css `body` + `.splash-overlay` + `.settings-overlay`,
# left_bar.css, skills.css, setup.css and intro_animation.tsx) so the bar and
# content read as one unified surface. Six-digit hex only: the macOS and
# Windows hooks below parse it in pairs ("white" or "#FFF" silently skip the
# tint).
TITLEBAR_COLOR = "#FFFFFF"


def _style_macos_titlebar():
    """Paint the native macOS window titlebar the app's white, not the system grey.

    The bright bar at the top of the window is the native NSWindow titlebar
    (pywebview exposes it as `window.native`). We make it transparent so the
    window's own background color shows through, set to the app colour. macOS-only.
    """
    win = get_window()
    nswindow = getattr(win, 'native', None) if win is not None else None
    if nswindow is None:
        return
    try:
        from AppKit import NSColor, NSAppearance, NSAppearanceNameAqua
        from PyObjCTools import AppHelper
    except Exception:
        debug_exception("titlebar_color_import")
        return

    def apply():
        try:
            h = TITLEBAR_COLOR.lstrip('#')
            r, g, b = (int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4))
            color = NSColor.colorWithSRGBRed_green_blue_alpha_(r, g, b, 1.0)
            nswindow.setBackgroundColor_(color)
            nswindow.setTitlebarAppearsTransparent_(True)
            # Pin the titlebar to Aqua so title text + traffic lights stay dark on
            # the white bar even in Dark Mode.
            nswindow.setAppearance_(
                NSAppearance.appearanceNamed_(NSAppearanceNameAqua)
            )
            # pywebview paints the titlebar's own background view in the system
            # window colour (NSColor.windowBackgroundColor, a grey, not white) at
            # window creation; recolor that exact view (NSTitlebarContainerView).
            try:
                titlebar_view = nswindow.contentView().superview().subviews().lastObject()
                titlebar_view.setBackgroundColor_(color)
            except Exception:
                debug_exception("titlebar_view_color")
        except Exception:
            debug_exception("titlebar_color_apply")

    # `shown` fires on a pywebview worker thread, but AppKit mutations must run on
    # the main thread — marshal the work over.
    AppHelper.callAfter(apply)


def _style_linux_titlebar():
    """Paint the GTK titlebar the same white as macOS / Windows.

    On GNOME the window is decorated by GTK itself — a header bar drawn from
    the desktop theme — so under a dark theme (prefer-dark with Yaru-dark,
    the user's setup) the bar came out black over the white app. A CSS
    provider at application priority outranks the theme: it pins the bar's
    background, the title text and the window-control icons, focused and
    backdrop alike. Mirrors `_style_macos_titlebar`.
    """
    win = get_window()
    if win is None or getattr(win, 'native', None) is None:
        return
    try:
        import gi
        gi.require_version('Gtk', '3.0')
        gi.require_version('Gdk', '3.0')
        from gi.repository import Gtk, Gdk, GLib
    except Exception:
        debug_exception("titlebar_color_import_gtk")
        return

    css = f"""
    headerbar.titlebar, headerbar.titlebar:backdrop {{
        background: {TITLEBAR_COLOR};
        color: #3b3532;
        border-color: #ebebeb;
        box-shadow: none;
        text-shadow: none;
    }}
    headerbar.titlebar button.titlebutton,
    headerbar.titlebar button.titlebutton:backdrop {{
        color: #3b3532;
        -gtk-icon-shadow: none;
    }}
    """

    def apply():
        try:
            provider = Gtk.CssProvider()
            provider.load_from_data(css.encode())
            Gtk.StyleContext.add_provider_for_screen(
                Gdk.Screen.get_default(), provider,
                Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        except Exception:
            debug_exception("titlebar_color_apply_gtk")
        return False   # one-shot

    # `shown` fires off the GTK main loop; style changes belong on it.
    GLib.idle_add(apply)


def _style_windows_titlebar():
    """Paint the native Windows title bar (caption) the same white as macOS.

    Windows 11 (build 22000+) exposes DWM attributes to set the caption background
    and title-text colors; on Windows 10 these are unsupported and the calls
    simply no-op. Mirrors `_style_macos_titlebar`.
    """
    win = get_window()
    native = getattr(win, 'native', None) if win is not None else None
    try:
        hwnd = int(native.Handle.ToInt32()) if native is not None else 0
    except Exception:
        debug_exception("titlebar_color_hwnd")
        return
    if not hwnd:
        return
    try:
        import ctypes
        from ctypes import wintypes

        def _colorref(hex_str):
            h = hex_str.lstrip('#')
            r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
            return (b << 16) | (g << 8) | r  # COLORREF is 0x00BBGGRR

        dwm = ctypes.windll.dwmapi
        dwm.DwmSetWindowAttribute.argtypes = [
            wintypes.HWND, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD
        ]
        DWMWA_USE_IMMERSIVE_DARK_MODE = 20
        DWMWA_CAPTION_COLOR = 35
        DWMWA_TEXT_COLOR = 36

        def _set(attr, value):
            v = wintypes.DWORD(value)
            dwm.DwmSetWindowAttribute(hwnd, attr, ctypes.byref(v), ctypes.sizeof(v))

        # Force light-mode caption (dark glyphs) so they stay readable on the
        # white bar even in Dark Mode, then set the caption + title-text colors.
        _set(DWMWA_USE_IMMERSIVE_DARK_MODE, 0)
        _set(DWMWA_CAPTION_COLOR, _colorref(TITLEBAR_COLOR))
        _set(DWMWA_TEXT_COLOR, _colorref("#2A2A2A"))
    except Exception:
        debug_exception("titlebar_color_apply_win")


def _compute_window_center(win_w, win_h):
    """Return (x, y) to center a (win_w, win_h) window on the main display.
    Falls back to a sensible default if the native APIs are unavailable."""
    try:
        if IS_MAC:
            from AppKit import NSScreen
            frame = NSScreen.mainScreen().frame()
            screen_w = frame.size.width
            screen_h = frame.size.height
            return int((screen_w - win_w) / 2), int((screen_h - win_h) / 2)

        if IS_WINDOWS:
            import ctypes

            class RECT(ctypes.Structure):
                _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                            ("right", ctypes.c_long), ("bottom", ctypes.c_long)]
            work_rect = RECT()
            # SPI_GETWORKAREA = 0x0030 — excludes the taskbar
            ctypes.windll.user32.SystemParametersInfoW(0x0030, 0, ctypes.byref(work_rect), 0)
            area_w = work_rect.right - work_rect.left
            area_h = work_rect.bottom - work_rect.top
            cx = work_rect.left + (area_w - win_w) // 2
            cy = work_rect.top + (area_h - win_h) // 2
            return cx, cy
    except Exception:
        debug_exception("_compute_window_center")

    return 600, 30


def minimize_main_window():
    """Minimise the AutoCua pywebview window. No-op if the window isn't up yet or
    pywebview's minimise call fails. Safe to call from any thread."""
    win = get_window()
    if win is None:
        return
    try:
        win.minimize()
    except Exception:
        debug_exception("minimize_main_window")


# =============================================================================
# The Chromium desktop shell (AutoCua/desktop, an Electron app)
# =============================================================================
# main() opens the app in it, else in the pywebview window. The shell is
# main.js and package.json; the Electron that runs it is the one a checkout's
# `npm install` put in that folder, else the one AutoCua/utils/electron.py
# fetches into a per-user cache once the person says yes to it on a launch (a
# pip install has no npm and needs no Node.js). The shell starts this module
# again as its own process, the backend (`python -m AutoCua.ui.service
# --desktop`, which ends in _serve_desktop_shell), so the window never shares
# a process, a thread or a lock with the agent. The process that launched the
# shell only waits for it to quit.
DESKTOP_SHELL_DIR = _THIS_DIR.parent / "desktop"     # <package>/desktop

# The backend writes to the file this names once it is serving, so the
# launcher can tell a shell that ran from one that died before it came up.
ENV_DESKTOP_STARTED = "AUTOCUA_DESKTOP_STARTED"


def _electron_binary():
    """The Electron executable that `npm install` put in the shell's
    node_modules (the electron package records where in path.txt), else the
    one already fetched into the cache, or None."""
    package = DESKTOP_SHELL_DIR / "node_modules" / "electron"
    try:
        relative = (package / "path.txt").read_text(encoding="utf-8").strip()
    except OSError:
        relative = ""
    if relative and (package / "dist" / relative).is_file():
        return package / "dist" / relative
    return electron.executable()


def _launch_desktop_shell():
    """Run the shell and block until it quits. Returns False, so that the
    pywebview window opens instead: in the compiled app (it does not ship the
    shell), when AUTOCUA_UI=webview asks for that window, when Electron
    cannot be had on this machine, and when the shell died before it came
    up."""
    if IS_COMPILED or os.environ.get("AUTOCUA_UI", "").strip().lower() == "webview":
        return False
    # Not here yet: ask on the terminal whether to fetch it (120-160 MB,
    # once). Nothing is downloaded without a yes.
    exe = _electron_binary() or electron.offer_electron()
    if exe is None:
        print("[ui] Opening the pywebview window.", flush=True)
        _stay_in_webview()
        return False
    # The backend starts in the folder that holds the package (so `-m` loads
    # this copy) and then moves to AUTOCUA_CWD, this process's folder, where
    # the agent keeps its run folders, as it does in the pywebview window.
    # The data folder is pinned now, before the backend could resolve it from
    # the wrong folder (data_root() exports it for every child process).
    data_root()
    env = dict(os.environ, AUTOCUA_PYTHON=sys.executable, AUTOCUA_CWD=os.getcwd())
    # Set for everything VS Code (an Electron app) spawns; inherited, it makes
    # Electron start as plain Node, with no window and no `app`.
    env.pop("ELECTRON_RUN_AS_NODE", None)
    # Linux only: where Chromium's sandbox cannot start (Ubuntu 24.04 and
    # newer, for a downloaded Electron), the window runs without it rather
    # than not at all, by a switch on its command line, which the backend's
    # environment, and what the agent starts from it, never carries.
    switches = electron.sandbox_switches(exe) if IS_LINUX else []
    fd, started = tempfile.mkstemp(prefix="autocua-desktop-", suffix=".started")
    os.close(fd)
    env[ENV_DESKTOP_STARTED] = started
    try:
        try:
            code = subprocess.run([str(exe), *switches, str(DESKTOP_SHELL_DIR)], env=env,
                                  check=False).returncode
            why = (f"killed by signal {-code}" if code < 0          # POSIX
                   else f"exit status {code:#010x}" if code > 0xFFFF  # a Windows crash code
                   else f"exit status {code}")
        except OSError as e:      # not executable, or blocked by a policy
            code, why = None, str(e)
        try:
            came_up = os.path.getsize(started) > 0
        except OSError:
            # A temp cleaner took it during a long session; the backend wrote
            # it at the start of that session.
            came_up = True
    finally:
        try:
            os.unlink(started)
        except OSError:
            pass
    # Exit status 0 with no backend is a second launch that handed over to
    # the window already open (main.js's single-instance lock). Anything else
    # is an Electron that could not run here (a Linux without a library
    # Chromium needs, a policy that blocks it, a crash) or a backend that
    # died before it was serving (main.js exits 1 then).
    if came_up or code == 0:
        return True
    print(f"[ui] The Chromium window did not start ({why}); opening the pywebview "
          "one. AUTOCUA_UI=webview opens that one directly.", flush=True)
    _stay_in_webview()
    return False


def _stay_in_webview():
    """Keep this session in the pywebview window. relaunch_app() re-executes
    with this environment (the macOS setup wizard's restart), and without
    this it would ask the terminal again, or retry a shell that just failed,
    before its window came back."""
    os.environ["AUTOCUA_UI"] = "webview"


# The shell's stdin pipe, read only by _serve_desktop_shell's thread, which
# waits for the shell to close it (_keep_shell_pipe).
_shell_pipe = None


def _keep_shell_pipe():
    """Keep the shell's stdin pipe for _serve_desktop_shell's thread alone and
    make this process's stdin the null device. Run first in --desktop mode,
    before this process starts anything. Every process started from here
    inherits this process's stdin, and on Windows a Python process whose
    stdin is a pipe that another process is blocked reading never gets past
    its start: the coder from Coder mode sat at 0 s of CPU and never
    answered. If the copy fails, the thread reads stdin itself, as before."""
    global _shell_pipe
    if sys.stdin is None:
        return
    try:
        fd = sys.stdin.fileno()
        pipe = os.fdopen(os.dup(fd), "rb", buffering=0)
        null = os.open(os.devnull, os.O_RDONLY)
        os.dup2(null, fd)
    except (OSError, ValueError):
        debug_exception("keep shell pipe")
        _shell_pipe = sys.stdin.buffer
        return
    os.close(null)
    _shell_pipe = pipe
    if os.name == "nt":
        # Children get Windows' own stdin handle, which dup2 moves only in a
        # console Python: under pythonw.exe it would still be the pipe, or the
        # pipe handle dup2 just closed.
        try:
            import ctypes
            import msvcrt
            from ctypes import wintypes
            kernel32 = ctypes.WinDLL("kernel32")
            kernel32.SetStdHandle.argtypes = (wintypes.DWORD, wintypes.HANDLE)
            kernel32.SetStdHandle(-10 & 0xFFFFFFFF, msvcrt.get_osfhandle(fd))  # STD_INPUT_HANDLE
        except Exception:
            debug_exception("stdin handle")


def _serve_desktop_shell(win, start_path):
    """--desktop's main loop, in place of webview.start(). Tells the shell
    (AutoCua/desktop/main.js) where the app is, then lives until the shell
    closes this process's stdin, which it does when it quits, relaunches the
    backend or dies: the window's closing hooks run (recordings, banners,
    browser agents) and the process exits.

    On macOS the main thread runs AppKit for the windows this process still
    draws itself (the agent glow, the remote-connection banners), as an
    accessory app: no Dock icon, never the active app."""
    def until_stdin_closes():
        try:
            while _shell_pipe.read(1):
                pass
        except Exception:
            debug_exception("desktop shell stdin")
        win.events.closing.fire()
        os._exit(0)

    if _shell_pipe is not None:
        threading.Thread(target=until_stdin_closes, daemon=True).start()
    # The shell came up: the launcher (_launch_desktop_shell) no longer falls
    # back to the pywebview window when it exits.
    started = os.environ.pop(ENV_DESKTOP_STARTED, "")
    if started:
        try:
            Path(started).write_text("1", encoding="utf-8")
        except OSError:
            debug_exception("desktop shell started marker")
    # The app's URL without the token: the shell made the token itself
    # (AUTOCUA_API_TOKEN) and adds it to this URL, so stdout never carries it.
    print(f"AUTOCUA_DESKTOP_READY http://127.0.0.1:{_app_port}{start_path}", flush=True)

    if IS_MAC:
        from AppKit import NSApplication
        ns_app = NSApplication.sharedApplication()
        ns_app.setActivationPolicy_(1)      # NSApplicationActivationPolicyAccessory
        ns_app.run()
    else:
        threading.Event().wait()


# Held for the life of the process: macOS ends the activity once this object
# is deallocated.
_app_nap_activity = None


def _opt_out_of_app_nap():
    """Keep macOS from putting the app into App Nap. The agent works in other
    apps, so this window is soon covered, and a napping app and every process
    it started (the agent, its helpers, the phone's) drop to background
    priority: a 1 s phone step took 25 s (754af08, which opted the Chromium
    shell out). Unlike the shell's powerSaveBlocker this does not keep the
    Mac from idle sleep."""
    global _app_nap_activity
    if not IS_MAC or _app_nap_activity is not None:
        return
    try:
        from Foundation import NSProcessInfo, NSActivityUserInitiatedAllowingIdleSystemSleep
        _app_nap_activity = NSProcessInfo.processInfo().beginActivityWithOptions_reason_(
            NSActivityUserInitiatedAllowingIdleSystemSleep,
            "AutoCua works in other apps while its window is covered")
    except Exception:
        debug_exception("app_nap_opt_out")


# =============================================================================
# The AI Browser app (AutoCua/ai_browser): this module with no window
# =============================================================================
def _run_ai_browser():
    """--ai-browser: the AI Browser app the left bar's button makes
    (/api/ai-browser), started from its icon. This process with no window,
    the way a terminal runs it: the person's own Chrome with the AutoCua
    extension, taken as a run takes it (Bridge.take_chrome), and the app's
    line that answers the extension's side panel (_start_idle_bridge), for
    as long as that Chrome is open. No Flask, no Telegram. A click on its
    icon while it runs takes Chrome again (take): a reopen on macOS, a second
    start elsewhere. What it prints goes to its log
    (ai_browser.log beside launch.py). `--profile DIR`: Chrome on that user
    data folder in place of the person's own (tests)."""
    from AutoCua.ai_browser import (bring_chrome_forward, chrome_running, hold_instance,
                                    log_file, show_error)
    profile = None
    if "--profile" in sys.argv[:-1]:
        profile = sys.argv[sys.argv.index("--profile") + 1]
    taking = threading.Lock()

    def take():
        # A click on the icon while an AI Browser runs: Chrome in front at once
        # when open, then with the extension, as the start takes it and the app's
        # Browser mode at each run (Bridge.take_chrome): one open without it (from
        # the Dock, say) quit and started again with its tabs, started when closed
        # (both come forward). It used to only bring forward whatever Chrome ran:
        # a Chrome opened from the Dock in the seconds after the AI Browser's
        # closed kept it alive with no extension, and a click in those seconds
        # found no Chrome (measured 2026-12-12 and 14). Not while the panel's task
        # runs: its Chrome has the extension. One at a time; until_chrome_closes
        # waits for it.
        if not taking.acquire(blocking=False):
            return
        try:
            if chrome_running(profile):
                bring_chrome_forward(profile)
            if not _ext_running():
                from AutoCua.browser.agent import Bridge
                Bridge().take_chrome(profile)
        except Exception as e:
            print(f"AI Browser: Chrome could not open with the extension: {e}", flush=True)
            show_error("AI Browser", f"Chrome could not open with the AutoCua extension.\n\n{e}")
        finally:
            taking.release()

    if not hold_instance():
        # Another one runs (a second start). With its Chrome closed it ends within
        # seconds (until_chrome_closes): this one starts in its place.
        for _ in range(60):
            if chrome_running(profile):
                take()
                return
            time.sleep(0.5)
            if hold_instance():
                break
        else:
            return
    _ai_browser_log(log_file())
    _opt_out_of_app_nap()
    try:
        from AutoCua.browser.agent import Bridge
        bridge = Bridge()
        # The line only after Bridge(): both stage the extension, and two stagings at
        # once in one process share their temp folder (stage_bridge.rs names it by pid),
        # so after an extension edit one of them failed. Staged now, the line's is a no-op.
        threading.Thread(target=_start_idle_bridge, daemon=True).start()
        bridge.take_chrome(profile)
        # Its line and the run lock go with it: the panel's chats come in.
        del bridge
    except Exception as e:
        print(f"AI Browser: Chrome could not open with the extension: {e}", flush=True)
        show_error("AI Browser", f"Chrome could not open with the AutoCua extension.\n\n{e}")
        _stop_idle_bridge()
        return
    print("AI Browser: Chrome is open with the AutoCua extension.", flush=True)

    def until_chrome_closes():
        # Gone at three looks in a row, 2 s apart: a run that quits Chrome and
        # starts it again (take_chrome) has not closed it, nor has a click taking
        # it (take). Then the extension's task stops (its chat is saved) and the
        # line goes; a click from then on is for the next start.
        gone = 0
        while True:
            time.sleep(2)
            gone = 0 if taking.locked() or chrome_running(profile) else gone + 1
            if gone >= 3 and taking.acquire(blocking=False):
                break
        print("AI Browser: Chrome closed.", flush=True)
        _extension_stop({"session_id": _ext_current})
        task = _ext_thread
        if task is not None:
            task.join(10)
        _stop_idle_bridge()
        os._exit(0)

    if not IS_MAC:
        until_chrome_closes()
        return
    threading.Thread(target=until_chrome_closes, daemon=True).start()
    from AppKit import NSApplication, NSObject

    class AIBrowserReopen(NSObject):
        # A click on the Dock icon while this runs (take, off the main thread).
        def applicationShouldHandleReopen_hasVisibleWindows_(self, ns_app, visible):
            threading.Thread(target=take, daemon=True).start()
            return False

    ns_app = NSApplication.sharedApplication()
    ns_app.setActivationPolicy_(1)      # NSApplicationActivationPolicyAccessory
    reopen = AIBrowserReopen.alloc().init()     # the app holds its delegate weakly
    ns_app.setDelegate_(reopen)
    ns_app.run()


def _ai_browser_log(path):
    """What the AI Browser prints, into its log, a terminal's place: its
    streams' files are pointed at the log (its Rust's prints with them on
    macOS and Linux), never wrapped again (the stream setup at the top), and
    written line by line, as the process ends with os._exit."""
    try:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    except OSError:
        return
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.flush()
            os.dup2(fd, stream.fileno())
            stream.reconfigure(line_buffering=True)
        except (AttributeError, OSError, ValueError):
            pass
    os.close(fd)


# =============================================================================
# main()
# =============================================================================
def main():
    # --banner-mode is handled first: this re-exec'd child must not boot a
    # second webview / Flask / Telegram bot.
    if "--banner-mode" in sys.argv and IS_WINDOWS:
        # In dev the banner spawns via `python -m …banner`, but the Nuitka binary
        # has no `-m`, so StatusBanner.show() re-execs AutoCua.exe with this flag.
        sys.argv.remove("--banner-mode")
        try:
            from AutoCua.windows.remote_connection.banner import _run_subprocess_banner
            _run_subprocess_banner()
        except Exception:
            debug_exception("Banner mode")
        return

    # The AI Browser app, started from its icon: no window, nothing below.
    if "--ai-browser" in sys.argv:
        _run_ai_browser()
        return

    # The side panel's task, started by the app (_ext_session_child): no
    # window, nothing below. Ended at once when done: its line to Chrome and
    # the run lock go with the process.
    if "--panel-task" in sys.argv:
        try:
            _run_panel_task()
        except Exception:
            debug_exception("panel task")
        finally:
            try:
                sys.stdout.flush()
            except Exception:
                pass
            os._exit(0)

    # Before the desktop shell or the window: the Rust agents' builds, Xvfb
    # and adb, in the terminal, where they print and can ask (_prepare_native).
    if not IS_SECONDARY_PROCESS and not IS_DESKTOP_SHELL:
        _prepare_native()

    # The Chromium desktop shell when it is installed: it starts this module
    # again as its backend (--desktop), which runs everything below. Before
    # the Telegram bot, so there is never a second one polling from here.
    if not IS_SECONDARY_PROCESS and not IS_DESKTOP_SHELL and _launch_desktop_shell():
        return
    if IS_DESKTOP_SHELL:
        # Before anything is started: the shell's stdin pipe goes to the
        # thread that waits for it to close, the rest get the null device.
        _keep_shell_pipe()
        # Work from where the app was launched (_launch_desktop_shell): the
        # agent clears and writes its run folders (conversation/, debug/, ...)
        # relative to it, and after a pip install the folder the shell starts
        # this process in is site-packages.
        launched_from = os.environ.get("AUTOCUA_CWD", "")
        if launched_from and os.path.isdir(launched_from):
            os.chdir(launched_from)

    # Wire the Telegram remote-control bot. Windows mounts a Flask blueprint plus a
    # polling bot; macOS and Linux register the blueprint and start the polling
    # bot. Only the real GUI process runs it, not the banner child.
    if not IS_SECONDARY_PROCESS:
        if IS_WINDOWS:
            try:
                from AutoCua.windows.remote_connection.telegram.view import telegram_bp, start_bot
                app.register_blueprint(telegram_bp)
                start_bot()
            except Exception:
                debug_exception("telegram_blueprint_init")
        elif IS_MAC:
            try:
                from AutoCua.mac.remote_connection.telegram.view import telegram_bp
                from AutoCua.mac.remote_connection.telegram.service import start_bot as start_telegram_bot
                app.register_blueprint(telegram_bp)
                start_telegram_bot()
            except Exception as _tg_e:
                import traceback as _tg_tb
                print(f"[telegram] IMPORT/INIT FAILED: {_tg_e!r}", file=sys.stderr, flush=True)
                _tg_tb.print_exc(file=sys.stderr)
                debug_exception("telegram_bot_init")
        elif IS_LINUX:
            try:
                from AutoCua.linux.remote_connection.telegram.view import telegram_bp
                from AutoCua.linux.remote_connection.telegram.service import start_bot as start_telegram_bot
                app.register_blueprint(telegram_bp)
                start_telegram_bot()
            except Exception as _tg_e:
                import traceback as _tg_tb
                print(f"[telegram] IMPORT/INIT FAILED: {_tg_e!r}", file=sys.stderr, flush=True)
                _tg_tb.print_exc(file=sys.stderr)
                debug_exception("telegram_bot_init")

    # macOS: never nap, in the pywebview window's process and in the Chromium
    # shell's backend alike (the shell's own process opts out in main.js).
    _opt_out_of_app_nap()

    # Startup sequence (no-ops where not applicable).
    clean_scratchpad()
    set_frontend_flag()
    # Clear orphaned macOS TCC "ghost" entries from a previous build (once per
    # build identity; no-op on Windows / dev).
    repair_stale_tcc_entries()
    # The app's line to the extension, for its chat panel and its Scan button
    # (the browser agent it imports was built before any window, _prepare_native).
    threading.Thread(target=_start_idle_bridge, daemon=True).start()
    # macOS permissions are now driven one-by-one by the setup wizard (served at
    # /setup and gated via the initial window URL below), which also auto-repairs
    # stale ghost entries per-permission. The old bulk request_macos_permissions()
    # shotgun is intentionally NOT called here anymore.

    # Start Flask in a daemon thread, then wait until it's actually ready.
    t = threading.Thread(target=start_server)
    t.daemon = True
    t.start()

    import urllib.request
    _server_up.wait(10)
    for _ in range(40):  # up to ~10 seconds
        try:
            urllib.request.urlopen(f'http://127.0.0.1:{_app_port}', timeout=0.5)
            break
        except Exception:
            time.sleep(0.25)

    # Create the webview window. 1140 = ~900 content + the 240px left bar (see
    # --left-bar-w in ui/css/style.css). Don't pass x/y: pywebview's Edge
    # backend double-scales them on HiDPI; omitting position uses CenterScreen.
    win_w, win_h = 1140, 700
    # Gate the main app behind the permission setup wizard: if any required macOS
    # permission is missing, open /setup instead of / (the wizard navigates to /
    # once everything is granted). No-op on Windows / when all are granted.
    start_path = '/setup' if (IS_MAC and not all_permissions_granted()) else '/'
    if IS_DESKTOP_SHELL:
        # The window is the desktop shell's; this stands in for it here. The
        # telegram services reach the window as webview.windows[0].
        win = DesktopWindow()
        webview.windows.append(win)
    else:
        win = webview.create_window(
            'AutoCua',
            _start_url(start_path),
            width=win_w,
            height=win_h,
            # What the webview paints BEFORE the page loads: the app colour, so
            # nothing flashes before the splash paints. Pinned to TITLEBAR_COLOR
            # so it follows the app colour if that ever changes.
            background_color=TITLEBAR_COLOR,
        )
    set_window(win)

    # Dismiss any floating helper banner the INSTANT the user closes the app.
    # Return None (NOT False — False would cancel the close). Windows-only.
    if IS_WINDOWS:
        try:
            import atexit
            from AutoCua.windows.remote_connection.banner import close_all_banners

            def _on_app_closing():
                close_all_banners()

            win.events.closing += _on_app_closing
            atexit.register(close_all_banners)  # backstop for teardown paths that skip `closing`
        except Exception:
            debug_exception("banner_close_hook")
    elif IS_LINUX:
        # The Linux banner is its own process (see linux/remote_connection/
        # banner.py); close every one the moment the app window closes.
        try:
            import atexit
            from AutoCua.linux.remote_connection.banner import close_all_banners

            def _on_app_closing():
                close_all_banners()

            win.events.closing += _on_app_closing
            atexit.register(close_all_banners)
        except Exception:
            debug_exception("banner_close_hook_linux")
    elif IS_MAC:
        # Finish a recording that is still live when the app closes. Cmd+Q
        # quits through NSApplication terminate:, which calls C exit() and
        # skips atexit, so the closing event is the one hook that always runs.
        try:
            win.events.closing += run_recorder.finalize_all
        except Exception:
            debug_exception("recording_close_hook")

    # A question still waiting when the app closes: saved as waiting, so the
    # chat asks it again on the next start. First, while its browser is there.
    try:
        win.events.closing += _pause_question_on_quit
    except Exception:
        debug_exception("question_close_hook")

    # A browser agent still at work when the app closes: it acts on websites
    # and calls the model, so it must not go on with nobody left to report to.
    # The same for an ios_agent run on the phone (macOS), which also closes the
    # phone window and lets the phone go, and for an android_agent run.
    # On the closing event because not every quit runs atexit (Cmd+Q on macOS).
    # Looked up at closing time: a module is only loaded once it has been used.
    # Returns None, so the close is never cancelled.
    try:
        def _stop_browser_agents():
            for module in ("AutoCua.universal_tool.browser_agent.service",
                           f"AutoCua.{PLATFORM_PKG}.controller.tool.ios_agent",
                           "AutoCua.universal_tool.android_agent.service"):
                launcher = sys.modules.get(module)
                if launcher is not None:
                    launcher.stop_all()

        win.events.closing += _stop_browser_agents
    except Exception:
        debug_exception("browser_agent_close_hook")

    # The app's own line to the extension (_start_idle_bridge) goes with the window.
    try:
        win.events.closing += _stop_idle_bridge
    except Exception:
        debug_exception("idle_bridge_close_hook")

    # The app's own iPhone session too (the iOS pick in the chat box; the hook
    # above only lets computer-use phone links go). Quitting leaves through
    # os._exit (the desktop shell, right after this event) or C exit() (Cmd+Q),
    # which both skip atexit, so _kill_coder_trees_on_exit never released it
    # there: the WDA runner and its cable forward ran on with no app left.
    # A no-op when no session is live.
    try:
        win.events.closing += _release_iphone
    except Exception:
        debug_exception("iphone_close_hook")
    # The Android phone's helper too (its atexit is skipped the same way).
    try:
        win.events.closing += _release_android
    except Exception:
        debug_exception("android_close_hook")
    # Windows' Agent screen too. Its apps end with the app anyway (a job), but a
    # folder window open there has to be closed, not ended: ended, its folder
    # stays "opening" in Windows' own list of folder windows and no longer opens
    # on the user's own desktop, until Explorer starts again (close_folders in
    # agent_screen/windows/Win_CUA.rs). Looked up at closing time: nothing is
    # loaded, and nothing done, when no Agent screen was started.
    # Linux's too: the app leaves through os._exit, which skips the atexit that
    # takes the screen's folder away (agent_screen/linux/service.py), so its key
    # and Xvfb's log stayed in the user's runtime folder (seen 2026-12-20).
    if IS_WINDOWS or IS_LINUX:
        try:
            def _stop_agent_screen():
                screen = sys.modules.get("AutoCua.agent_screen.windows.service" if IS_WINDOWS
                                         else "AutoCua.agent_screen.linux.service")
                if screen is not None:
                    try:
                        screen.stop()
                    except Exception:
                        debug_exception("agent_screen_stop")

            win.events.closing += _stop_agent_screen
        except Exception:
            debug_exception("agent_screen_close_hook")

    # Recolor the native titlebar once the native window/handle exists (`shown`).
    if IS_MAC:
        try:
            win.events.shown += _style_macos_titlebar
        except Exception:
            debug_exception("titlebar_color_hook")
    elif IS_WINDOWS:
        try:
            win.events.shown += _style_windows_titlebar
        except Exception:
            debug_exception("titlebar_color_hook_win")
    elif IS_LINUX:
        try:
            win.events.shown += _style_linux_titlebar
        except Exception:
            debug_exception("titlebar_color_hook_linux")

    # macOS needs pynput keyboard pre-initialized on the main thread (Carbon
    # APIs require the main dispatch queue).
    if IS_MAC:
        try:
            from AutoCua.mac.controller.hotkey.service import _get_keyboard
            _get_keyboard()
        except Exception:
            pass

    if IS_DESKTOP_SHELL:
        _serve_desktop_shell(win, start_path)
        return

    webview.start()

    # If the setup wizard (Restart-to-finish) or the "Reset everything" action
    # asked for a relaunch, do it now that the GUI loop has fully exited — main
    # thread, with the app's port released — so cached TCC preflights re-evaluate.
    if _relaunch_requested:
        relaunch_app()


if __name__ == '__main__':          # python -m AutoCua.ui.service [--desktop] (relaunch_app; the desktop shell)
    try:
        main()
    except Exception:
        debug_exception("main entry point")
        raise
