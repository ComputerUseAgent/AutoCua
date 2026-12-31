"""Agent screen on Windows: the second desktop the computer-use agent works on
when the chat box's picker says Agent screen (ui/chat_input/strip_picker.js).

This file only makes the Agent screen and keeps it. The second desktop is kept by
the app itself: Win_CUA.rs beside this file is a part of the app's Rust module
(AutoCua.agent_native.agent_screen). This file starts it once, starts a program
on it (`launch`), runs the shell tool's commands on it (`run`), lists the apps it
started that have a window there (`opened`), and
gives its pictures (`shot`, and `film` for the app's big
live view, with the agent's mouse drawn into it). No program is built or started for it: until 2026-11-27 one was,
Win_CUA.exe in the temp folder, and an antivirus took it for a threat. The
desktop is made on the first Agent screen run and lives as long as this app:
when the app ends, Windows ends every app on the second desktop with it. Stop
stops the agent, not the Agent screen.

What a tool does on the second desktop is not here. The tools of the Windows
controller hold that, under their check for the Agent screen (windows/controller:
service.py and hotkey/service.py), and the scan is the Windows
scanner's (AgentScreenScanner in windows/tree/element.py). They work there from a
thread of their own that joins the second desktop.
"""
import atexit
import contextlib
import ctypes
import io
import json
import logging
import math
import os
import re
import threading
import time
from ctypes import wintypes
from pathlib import Path
from xml.etree import ElementTree

import psutil
import win32api
from PIL import Image, ImageChops, ImageFilter

try:
    # The extension is already loaded and fresh: the app built and imported it
    # at its start (computer/__init__.py).
    from ...agent_native import agent_screen as _desktop
except (ImportError, AttributeError) as _error:
    # The extension is loaded but was built before this code: it has no
    # agent_screen part, or an older one. An app that was open during an update
    # keeps the one it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: its "
        "'agent_screen' part (the Agent screen) is missing or older. "
        "Close every AutoCua window and start again.") from _error


# The film: the second desktop for the app's big live view (ui/service.py,
# /api/agent_screen/live), as the Mac's Agent screen gives it. Its pictures go out on a
# request of their own, as JPEG, as big as the view can show, between these
# two edges. No picture is taken for it while nobody watches. With a watcher,
# one is taken _FILM_PACE seconds after the one before, and it goes out only
# when it shows something new. The agent's mouse in it glows in a slow pulse,
# so something new goes out at least _GLOW_STEPS / _GLOW_CYCLE times a second
# (a watcher who left is only noticed when something is sent).
_FILM_EDGE = (640, 2560)
_FILM_QUALITY = 72
_FILM_PACE = 0.1

# The agent's mouse. Windows has one real pointer and it stays with you, on
# your desktop, so this one is only drawn, into the film's pictures: never into
# the model's picture (shot) and never into the scan, which reads windows. It
# is the arrow your own pointer turns into during a run (utils/agent_glow.py),
# which is the browser agent's, and it is on show from the start, in the
# middle of the screen. A click sends it to its point: it travels there in
# _MOUSE_TRAVEL seconds on the browser agent's curve (`.AutoCua-cursor` in
# browser/connector/glow/glow.css, cubic-bezier(0.22, 0.61, 0.36, 1): fast
# away, slow to land), then it presses: it shrinks toward its tip in the steps
# your own pointer takes when you press a button (agent_glow.CLICK_STEPS). The
# click goes out _MOUSE_PRESS seconds after the press began, while the arrow
# is down, and the arrow comes up again after it. So a click on the Agent screen
# waits half a second, whether anybody watches the film or not; Full control
# clicks at once. While it moves the film makes a picture every _MOUSE_PACE
# seconds, evenly (60 a second; one takes 2 to 9 ms), and the camera takes no
# picture of the desktop meanwhile, so nothing holds them up.
_MOUSE_TRAVEL = 0.35
_MOUSE_PRESS = 0.15
_MOUSE_EASE = (0.22, 0.61, 0.36, 1.0)
_MOUSE_PACE = 1.0 / 60.0

# Around the arrow in the film: a soft violet glow round its whole shape that
# pulses lightly, the line kept sharp and the inside dark. Drawn smaller than
# your screen, the arrow alone (the browser agent's, hollow, with only a dark
# shadow) looks muted; the glow and the dark inside let it stand out on any app.
_GLOW_RGB = (167, 139, 250)
_GLOW_RADIUS = 0.14      # the blur, as a part of the arrow picture's side
_GLOW_STRENGTH = 1.7     # how dense the light is next to the arrow (1: as the blur leaves it)
_GLOW_LOW = 0.6          # the pulse: the light at its lowest, against its highest
_GLOW_CYCLE = 2.0        # seconds of one pulse, from low to high and back
_GLOW_STEPS = 24         # pictures of one pulse
_INSIDE_RGBA = (14, 11, 26, 165)   # the arrow's inside: dark, a little see-through


logger = logging.getLogger(__name__)

# The second desktop's own wallpaper, so that nobody takes it for their own desktop (wallpaper in Win_CUA.rs).
_WALLPAPER = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir, os.pardir,
                                           "logo", "agent_screen_wallpaper.jpg"))


class AgentScreenError(RuntimeError):
    """Agent screen could not do what was asked; the words say why."""


def _ask(function, *args):
    """One call to the second desktop (agent_screen in Win_CUA.rs), its failure in Agent screen's own error."""
    try:
        return function(*args)
    except RuntimeError as e:
        raise AgentScreenError(str(e)) from None


# The second desktop's name (DESKTOP in Win_CUA.rs), and what lists its windows for `opened`.
_DESKTOP = "AutoCuaAgent"
_user32 = ctypes.WinDLL("user32", use_last_error=True)
_user32.OpenDesktopW.restype = wintypes.HANDLE
_user32.OpenDesktopW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
_EACH_WINDOW = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
_user32.EnumDesktopWindows.argtypes = [wintypes.HANDLE, _EACH_WINDOW, wintypes.LPARAM]
_user32.CloseDesktop.argtypes = [wintypes.HANDLE]
_user32.IsWindowVisible.argtypes = [wintypes.HWND]
_user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
_kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
_kernel32.OpenProcess.restype = wintypes.HANDLE
_kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
_kernel32.GetApplicationUserModelId.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.UINT), wintypes.LPWSTR]
_kernel32.CloseHandle.argtypes = [wintypes.HANDLE]


def _windows_there(apps=False):
    """The windows on show on the second desktop, minimized ones too: {window: its process's id}. Asked by
    the desktop's handle, so from any thread: none has to join it. The app's own windows there are none: the
    wallpaper, and push_screen's button. With `apps`, only an app's own windows: titled and not small, and
    not the desktop or a taskbar."""
    desk = _user32.OpenDesktopW(_DESKTOP, 0, False, 0x0041)    # DESKTOP_READOBJECTS | DESKTOP_ENUMERATE
    if not desk:
        return {}
    found = {}

    def each(hwnd, _):
        if _user32.IsWindowVisible(hwnd):
            pid = wintypes.DWORD()
            _user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value != os.getpid():
                if apps:
                    kind, box = ctypes.create_unicode_buffer(64), wintypes.RECT()
                    _user32.GetClassNameW(hwnd, kind, 64)
                    _user32.GetWindowRect(hwnd, ctypes.byref(box))
                    big = box.right - box.left >= 100 and box.bottom - box.top >= 100
                    if (_user32.GetWindowTextLengthW(hwnd) <= 0 or not (big or _user32.IsIconic(hwnd))
                            or kind.value in ("Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd")):
                        return True
                found[hwnd] = pid.value
        return True

    try:
        _user32.EnumDesktopWindows(desk, _EACH_WINDOW(each), 0)
    finally:
        _user32.CloseDesktop(desk)
    return found


def _window_owners():
    """The process ids of the windows on show on the second desktop, minimized ones too (_windows_there)."""
    return set(_windows_there().values())


# The second desktop's own Explorer (its wallpaper, started with it): not an app the agent opened.
_EXPLORER = os.path.normcase(os.path.join(os.environ.get("SystemRoot", r"C:\Windows"), "explorer.exe"))


def _described(pid, program):
    """An app's name as Windows shows it: a Store app's name in the Start menu ("Paint": its program file has
    no description), else its program's description ("Character Map"), else its file name."""
    process = _kernel32.OpenProcess(0x1000, False, pid)        # PROCESS_QUERY_LIMITED_INFORMATION
    if process:
        size = wintypes.UINT(256)
        app_id = ctypes.create_unicode_buffer(size.value)
        stored = _kernel32.GetApplicationUserModelId(process, ctypes.byref(size), app_id) == 0
        _kernel32.CloseHandle(process)
        if stored:
            import pythoncom                 # here, not at the top: only the list's own thread uses COM for it
            from win32com.shell import shell, shellcon
            try:
                pythoncom.CoInitialize()     # the app's web server asks from threads of its own
            except pythoncom.com_error:
                pass                         # COM is up on this thread already, the other way
            try:
                item = shell.SHCreateItemFromParsingName(f"shell:AppsFolder\\{app_id.value}", None,
                                                         shell.IID_IShellItem)
                return item.GetDisplayName(shellcon.SIGDN_NORMALDISPLAY)
            except pythoncom.com_error:
                pass
    try:
        language, page = win32api.GetFileVersionInfo(program, "\\VarFileInfo\\Translation")[0]
        name = win32api.GetFileVersionInfo(program, f"\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription")
        if name and name.strip():
            return name.strip()
    except Exception:
        pass
    return os.path.splitext(os.path.basename(program))[0]


# ---- Store apps that Windows opens only on the user's own desktop (Calculator, the Store, Settings)
# Such an app's window is one of Windows' own frame program (ApplicationFrameHost), which runs on the user's
# desktop: started from the second desktop, the app still opens on theirs (measured, twelve ways of starting
# it). So it is "parked": it stays on the user's desktop, but far off the left edge of every screen, where
# nobody sees it, and the Agent screen shows its picture and works in it as in an app of its own. It is
# parked as a shell command opens it (_StoreAppStarts, below), the scan reads it, the click and the typing
# act in it: each in its tool's own file; what they share is here. The user sees its button on the taskbar,
# and nothing else of it.
#
# The agent works in it through UI Automation and messages only: the user's mouse and keyboard are not used.
# It has the user's keyboard for under a second as it opens (Windows gives a new app the keyboard, and
# Calculator does not come up without it), and gives it back by itself (parked_hand_back). A press in it
# leaves the keyboard alone after that; the tools refuse what would take it (a right click's menu), and the
# one click that takes it for a moment, into a text box that takes no text as a whole, gives it back the
# same way. For the time the user is to do something in it themselves, it is on their own screen
# (parked_lend, push_screen).
PARKED_AT = -30000                   # the left edge of a parked window's drawn frame: no screen reaches that far
# A parked window's marks (parked_add): "do not make me the active one", "an app's window", "drawn as a layer".
_PARKED_MARKS = 0x08000000 | 0x00040000 | 0x00080000
_FRAME_CLASS, _CORE_CLASS = "ApplicationFrameWindow", "Windows.UI.Core.CoreWindow"
_gdi32, _dwmapi = ctypes.WinDLL("gdi32"), ctypes.WinDLL("dwmapi")
for _dll, _name, _gives, _takes in (
        (_user32, "FindWindowExW", wintypes.HWND, (wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR)),
        (_user32, "GetForegroundWindow", wintypes.HWND, ()),
        (_user32, "IsWindow", wintypes.BOOL, (wintypes.HWND,)),
        (_user32, "IsIconic", wintypes.BOOL, (wintypes.HWND,)),
        (_user32, "IsZoomed", wintypes.BOOL, (wintypes.HWND,)),
        (_user32, "GetWindowRect", wintypes.BOOL, (wintypes.HWND, ctypes.POINTER(wintypes.RECT))),
        (_user32, "GetWindowTextW", ctypes.c_int, (wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)),
        (_user32, "GetWindowTextLengthW", ctypes.c_int, (wintypes.HWND,)),
        (_user32, "GetClassNameW", ctypes.c_int, (wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)),
        (_user32, "SetWindowPos", wintypes.BOOL, (wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int,
                                                  ctypes.c_int, ctypes.c_int, wintypes.UINT)),
        (_user32, "ShowWindow", wintypes.BOOL, (wintypes.HWND, ctypes.c_int)),
        (_user32, "GetWindowLongPtrW", ctypes.c_ssize_t, (wintypes.HWND, ctypes.c_int)),
        (_user32, "SetWindowLongPtrW", ctypes.c_ssize_t, (wintypes.HWND, ctypes.c_int, ctypes.c_ssize_t)),
        (_user32, "SetLayeredWindowAttributes", wintypes.BOOL, (wintypes.HWND, wintypes.DWORD, ctypes.c_ubyte,
                                                                wintypes.DWORD)),
        (_user32, "PostMessageW", wintypes.BOOL, (wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM)),
        (_user32, "GetWindowPlacement", wintypes.BOOL, (wintypes.HWND, ctypes.c_void_p)),
        (_user32, "SetWindowPlacement", wintypes.BOOL, (wintypes.HWND, ctypes.c_void_p)),
        (_user32, "GetWindowDC", wintypes.HANDLE, (wintypes.HWND,)),
        (_user32, "ReleaseDC", ctypes.c_int, (wintypes.HWND, wintypes.HANDLE)),
        (_user32, "PrintWindow", wintypes.BOOL, (wintypes.HWND, wintypes.HANDLE, wintypes.UINT)),
        (_user32, "SetThreadDpiAwarenessContext", wintypes.HANDLE, (wintypes.HANDLE,)),
        (_gdi32, "CreateCompatibleDC", wintypes.HANDLE, (wintypes.HANDLE,)),
        (_gdi32, "CreateCompatibleBitmap", wintypes.HANDLE, (wintypes.HANDLE, ctypes.c_int, ctypes.c_int)),
        (_gdi32, "SelectObject", wintypes.HANDLE, (wintypes.HANDLE, wintypes.HANDLE)),
        (_gdi32, "DeleteObject", wintypes.BOOL, (wintypes.HANDLE,)),
        (_gdi32, "DeleteDC", wintypes.BOOL, (wintypes.HANDLE,)),
        (_gdi32, "GetDIBits", ctypes.c_int, (wintypes.HANDLE, wintypes.HANDLE, wintypes.UINT, wintypes.UINT,
                                             ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT)),
        (_dwmapi, "DwmGetWindowAttribute", ctypes.c_long, (wintypes.HWND, wintypes.DWORD, ctypes.c_void_p,
                                                           wintypes.DWORD)),
):
    _function = getattr(_dll, _name)
    _function.restype, _function.argtypes = _gives, list(_takes)


class _Placement(ctypes.Structure):
    """WINDOWPLACEMENT: how a window is shown, and its place while it is neither minimized nor maximized."""
    _fields_ = [("length", wintypes.UINT), ("flags", wintypes.UINT), ("showCmd", wintypes.UINT),
                ("ptMinPosition", wintypes.POINT), ("ptMaxPosition", wintypes.POINT),
                ("rcNormalPosition", wintypes.RECT)]


_parked = []                         # the parked apps, as they came: {"hwnd", "title", "home", "cursor", "style", "row", "lent"}
_parked_front = None                 # the one the Agent screen shows in front, by its window; None: the desktop's own windows
_parked_under = set()                # the app windows on the second desktop when that one came in front
_parked_lock = threading.RLock()     # the three above change together
_parked_hands = threading.RLock()    # one at a time minimizes a parked window or shows it again
_parked_handed = {}                  # window: when it last gave the keyboard back
_parked_keeper = None                # the thread that looks after them (_keep_parked), while there are any
_parked_before = None                # the window the user was last in (parked_note): the keyboard goes back to it
_parked_once = set()                 # every window that was a parked app's at some time (parked_left)


@contextlib.contextmanager
def _real_pixels():
    """For the time of a `with`, this thread counts in real pixels, as the scan does: to a thread that has not
    said so, Windows gives a window's place in the pixels of a screen at 100%."""
    before = _user32.SetThreadDpiAwarenessContext(-4)
    try:
        yield
    finally:
        if before:
            _user32.SetThreadDpiAwarenessContext(before)


def store_frames():
    """The windows of Windows' frame program on this thread's desktop: each a Store app's, or a spare one it
    keeps for the next app. Asked from a thread on the user's desktop, where they all are."""
    found, hwnd = [], None
    while True:
        hwnd = _user32.FindWindowExW(None, hwnd, _FRAME_CLASS, None)
        if not hwnd:
            return found
        found.append(hwnd)


def store_core(hwnd):
    """The Store app's own window inside a frame, or None: a spare frame has none, and a new app's comes last."""
    return _user32.FindWindowExW(hwnd, None, _CORE_CLASS, None)


def store_title(hwnd):
    title = ctypes.create_unicode_buffer(256)
    _user32.GetWindowTextW(hwnd, title, 256)
    return title.value


def store_hidden(hwnd):
    """Whether Windows keeps a window hidden (cloaked): a spare frame, the frame of an app that runs on with
    its window closed, an app that is still coming up, or one on another of the user's virtual desktops."""
    cloaked = wintypes.DWORD()
    return _dwmapi.DwmGetWindowAttribute(hwnd, 14, ctypes.byref(cloaked), 4) == 0 and bool(cloaked.value)


def store_app_id(hwnd):
    """The AppID (its package family, "!", its id there) of the Store app in a frame, once the app's own
    window is inside it. None before that, and for one that may not be read."""
    core = store_core(hwnd)
    return _app_id_of(core) if core else None


def store_open():
    """The Store apps of this kind that are open on the user's desktop: {AppID in small letters: its frames}.
    A minimized one is open too. Its own window is then outside its frame, a window of the desktop itself
    with the frame's title, while the frame is minimized and not hidden (measured with Settings); on
    another of the user's virtual desktops Windows keeps it hidden, and it is still minimized. An app that
    only runs on with its window closed has a hidden frame that is not minimized (measured with the Xbox
    app): it is not open."""
    frames, found = store_frames(), {}
    for hwnd in frames:
        app_id = store_app_id(hwnd)
        if app_id:
            found.setdefault(app_id.lower(), []).append(hwnd)
    core = None
    while True:
        core = _user32.FindWindowExW(None, core, _CORE_CLASS, None)
        if not core:
            return found
        app_id, title = _app_id_of(core), store_title(core)
        if app_id and title:
            for hwnd in frames:
                if (not store_core(hwnd) and store_title(hwnd) == title
                        and (_user32.IsIconic(hwnd) or not store_hidden(hwnd))):
                    found.setdefault(app_id.lower(), []).append(hwnd)


def _app_id_of(core):
    """The AppID of the Store app a window is the own window of, or None."""
    pid = wintypes.DWORD()
    _user32.GetWindowThreadProcessId(core, ctypes.byref(pid))
    process = _kernel32.OpenProcess(0x1000, False, pid.value)      # PROCESS_QUERY_LIMITED_INFORMATION
    if not process:
        return None
    try:
        size = wintypes.UINT(256)
        app_id = ctypes.create_unicode_buffer(size.value)
        if _kernel32.GetApplicationUserModelId(process, ctypes.byref(size), app_id) == 0:
            return app_id.value
    finally:
        _kernel32.CloseHandle(process)
    return None


def store_place(hwnd):
    """A window's place as Windows keeps it for the next time it is shown (WINDOWPLACEMENT), or None."""
    place = _Placement()
    place.length = ctypes.sizeof(place)
    return place if _user32.GetWindowPlacement(hwnd, ctypes.byref(place)) else None


def _frame_boxes(hwnd):
    """A window's box, and the part of it that is drawn: without the resize borders nobody sees. In real
    pixels, on a thread that counts in them."""
    box, drawn = wintypes.RECT(), wintypes.RECT()
    _user32.GetWindowRect(hwnd, ctypes.byref(box))
    if _dwmapi.DwmGetWindowAttribute(hwnd, 9, ctypes.byref(drawn), ctypes.sizeof(drawn)) != 0:
        drawn = box
    return box, drawn


def _park(hwnd, lent=False):
    """A parked window in its place: its drawn frame starts at PARKED_AT and is as large as the Agent screen's
    picture, so its own picture fills that one. Each parked app has a row of its own there, one under the
    other: where two lie on one another, UI Automation gives, at a point, the element of the one Windows
    has on top there, which need not be the one the Agent screen shows. Moved only when it is not there.
    With `lent` (parked_lend), its place on the user's own screen instead: where the Agent screen's picture
    is, in the same size, so the app looks to them as it looks to the agent."""
    one = _one
    if one is None:
        return
    app = parked_app(hwnd)
    down = 0 if lent else (app["row"] if app else 0) * (one.screen["height"] + 200)
    box, drawn = _frame_boxes(hwnd)
    left, top = drawn.left - box.left, drawn.top - box.top             # the borders nobody sees
    wide = (box.right - box.left) - (drawn.right - drawn.left)
    high = (box.bottom - box.top) - (drawn.bottom - drawn.top)
    want = ((one.screen["x0"] if lent else PARKED_AT) - left, one.screen["y0"] + down - top,
            one.screen["width"] + wide, one.screen["height"] + high)
    if (box.left, box.top, box.right - box.left, box.bottom - box.top) != want:
        _user32.SetWindowPos(hwnd, None, *want, 0x0014)                # SWP_NOZORDER | SWP_NOACTIVATE


def _parked_steady(hwnd):
    """A parked window as it has to be before it is measured or drawn: not in the moment it is minimized to
    give the keyboard back, shown again if its taskbar button minimized it, a plain window (a maximized one
    goes back onto the user's screen by itself: measured), and in its place. One that is lent to the user
    (parked_lend) is left as they have it."""
    with _parked_hands:
        app = parked_app(hwnd)
        if app is not None and app["lent"]:
            return
        if _user32.IsIconic(hwnd) or _user32.IsZoomed(hwnd):
            _user32.ShowWindow(hwnd, 4)             # shown as a plain window, not made the active one
        _park(hwnd)


def _parked_gone(hwnd):
    """Whether a parked app has closed. Its window may still be there: Windows keeps the frame of an app
    that closed, hidden and with no app window inside, for the next app that opens (measured with the Xbox
    app; Calculator's frame was gone). A parked app that is alive never looked like that, minimized and
    shown again many times (measured: 3.6 million looks each at Calculator and the Store)."""
    return (not _user32.IsWindow(hwnd)
            or (store_hidden(hwnd) and not store_core(hwnd) and not _user32.IsIconic(hwnd)))


def parked_app(hwnd):
    """A parked app by its window: its entry in the list, or None when it is none, or has closed. "cursor" in
    it is where a click or an input last put the cursor, as a point of its own window; None for nowhere."""
    with _parked_lock:
        return next((app for app in _parked if app["hwnd"] == hwnd and not _parked_gone(hwnd)), None)


def parked_left(hwnd):
    """Whether a window was a parked app's and is none now: that app has closed, though Windows may keep its
    window (the scan's list of the apps worked in drops it by this)."""
    return hwnd in _parked_once and not parked_is(hwnd)


def parked_is(hwnd):
    return bool(hwnd) and parked_app(hwnd) is not None


def parked_all():
    """The windows of the parked apps that are open, in the order they came: each is one to change to (the
    scan's list for <switch_app>), also one the scan never read: of two that one command opened, the scan
    is of the one in front."""
    with _parked_lock:
        return [app["hwnd"] for app in _parked if not _parked_gone(app["hwnd"])]


def parked_front():
    """The parked app the Agent screen shows in front, by its window; None when it shows the second desktop's
    own windows. A parked app that has closed is forgotten here (the user closed it at its taskbar button,
    or it closed itself), and the window Windows may keep of it loses its marks (parked_add): the next
    app Windows opens in that window is the user's. One stops being in front when an app window has opened
    on the second desktop since it came there: the newest app is in front, as on any screen."""
    global _parked_front
    with _parked_lock:
        for app in [app for app in _parked if _parked_gone(app["hwnd"])]:
            _parked.remove(app)
            _parked_handed.pop(app["hwnd"], None)
            if _user32.IsWindow(app["hwnd"]):
                _user32.SetWindowLongPtrW(app["hwnd"], -20, app["style"])
        if _parked_front is not None and (not any(app["hwnd"] == _parked_front for app in _parked)
                                          or set(_windows_there(apps=True)) - _parked_under):
            _parked_front = None
        return _parked_front


def parked_show(hwnd):
    """Put a parked app in front on the Agent screen; with None, the second desktop's own windows."""
    global _parked_front, _parked_under
    with _parked_lock:
        _parked_front = hwnd
        _parked_under = set(_windows_there(apps=True)) if hwnd else set()


def _parked_mark(hwnd, style):
    """A parked window's marks, over the style it came with (parked_add). The third lets a window be made
    see-through, and this one is: Windows itself puts a parked window back onto the user's screen at times,
    until it is moved off again (_parked_off). See-through, nothing of it is drawn there (measured: put on
    the screen on top of every window, not one pixel of the screen changed), while its own picture, the
    scan and the presses are as before (measured). Where Windows refuses it, the window is parked without."""
    _user32.SetWindowLongPtrW(hwnd, -20, style | _PARKED_MARKS)
    # 2: the whole window at one strength, here 0. Not for one that came as a layer (no frame did, measured):
    # its strength would stay 0 once it has its own style again.
    if style & 0x00080000 or not _user32.SetLayeredWindowAttributes(hwnd, 0, 0, 2):
        _user32.SetWindowLongPtrW(hwnd, -20, style | 0x08000000 | 0x00040000)


def parked_add(hwnd, home):
    """A Store app has come up parked (_StoreAppStarts): from here on
    it is one of the Agent screen's apps, and in front there. It gets its marks (_parked_mark), taken off
    again when it closes. "Do not make me the active one": a press through UI Automation then leaves the
    user's keyboard where it is (measured). And "an app's window", which it is anyway: with the first mark
    alone, Windows shows a minimized window as a small bar at the bottom left of the user's screen
    (measured), and this one can be minimized to give the keyboard back. And see-through. `home`: its place
    on the user's own screen (store_place), for the day it is left to the user (parked_close); None when
    Windows gave none."""
    global _parked_keeper
    style = _user32.GetWindowLongPtrW(hwnd, -20)
    with _parked_lock:
        old = next((app for app in _parked if app["hwnd"] == hwnd), None)
        if old is not None:                         # Windows opened this app in the window of one that closed
            _parked.remove(old)
            style = old["style"]
        rows = {app["row"] for app in _parked}
        _parked.append({"hwnd": hwnd, "title": store_title(hwnd), "home": home, "cursor": None, "style": style,
                        "row": min(set(range(8)) - rows, default=0), "lent": False})
        _parked_once.add(hwnd)
    with _real_pixels():
        _parked_mark(hwnd, style)
        _parked_steady(hwnd)
    with _parked_lock:
        parked_show(hwnd)
        if _parked_keeper is None or not _parked_keeper.is_alive():
            _parked_keeper = threading.Thread(target=_keep_parked, name="autocua-parked", daemon=True)
            _parked_keeper.start()


def parked_note():
    """Notes the window the user is in, for parked_hand_back: the one in front, unless that is a parked app
    (one lent to them is on their screen, and still none of their own windows), or one that is just coming
    up parked. A Store app that is coming up has the keyboard before Windows shows it, at its place on the
    user's screen for a moment (measured): a window Windows keeps hidden is not noted."""
    global _parked_before
    with _real_pixels():
        front, box = _user32.GetForegroundWindow(), wintypes.RECT()
        if (front and not store_hidden(front) and not parked_is(front)
                and _user32.GetWindowRect(front, ctypes.byref(box)) and box.left > PARKED_AT + 5000):
            _parked_before = front


def _ask_in_front(hwnd):
    """A window is asked to take the user's keyboard, through UI Automation (SetFocus), on a thread of its
    own: its app may be busy."""
    def ask():
        import comtypes
        import comtypes.client
        api = comtypes.client.GetModule("UIAutomationCore.dll")
        comtypes.CoInitialize()                     # this thread is new: it has no COM yet
        try:
            comtypes.CoCreateInstance(api.CUIAutomation._reg_clsid_, interface=api.IUIAutomation,
                                      clsctx=comtypes.CLSCTX_INPROC_SERVER).ElementFromHandle(hwnd).SetFocus()
        except comtypes.COMError:
            pass                                    # it may not be asked (an app run as administrator), or has gone
        finally:
            comtypes.CoUninitialize()

    threading.Thread(target=ask, name="autocua-parked-front", daemon=True).start()


def _parked_give(before, hwnd):
    """The window the user was in takes the keyboard from a parked one: it is asked to, through UI Automation
    (SetFocus). Windows honours that from a process that is not in front, which it does not for the plain
    calls (measured: 8 ms, at the first try in 5 starts of 5, and the focus inside the user's window was
    where it had been). Asked on a thread of its own: the user's app may be busy. Gives whether the parked
    window lost the keyboard."""
    if (not before or before == hwnd or not _user32.IsWindow(before) or _user32.IsIconic(before)
            or store_hidden(before)):
        return False
    _ask_in_front(before)
    end = time.monotonic() + 0.5
    while _user32.GetForegroundWindow() == hwnd and time.monotonic() < end:
        time.sleep(0.002)
    return _user32.GetForegroundWindow() != hwnd


def parked_hand_back(hwnd):
    """A parked window that has the user's keyboard gives it back to the window they were in: that window is
    asked to take it (_parked_give). When it cannot be asked, the parked one is minimized instead, and
    Windows puts the user's window in front by itself; then it is shown again where it was, without being
    made the active one. That second way is the slower one, and during a start the app took the keyboard
    again after it in most runs (measured with the Store). Its waits were measured too: shown again before
    the user's window is in front, or right as it is, the parked one takes the keyboard again. Not tried
    more often than every 0.7 s: tried again within a moment, the app loses what it was doing (215 tries in
    5 s left Calculator half drawn). Gives whether the keyboard is not the parked window's."""
    with _parked_hands:
        if _user32.GetForegroundWindow() != hwnd:
            return True
        if time.monotonic() - _parked_handed.get(hwnd, 0.0) < 0.7:
            return False
        if not _parked_give(_parked_before, hwnd):
            _user32.ShowWindow(hwnd, 6)             # minimized
            end = time.monotonic() + 0.5
            while _user32.GetForegroundWindow() in (None, hwnd) and time.monotonic() < end:
                time.sleep(0.005)
            time.sleep(0.15)
            _user32.ShowWindow(hwnd, 4)             # shown, not made the active one
            time.sleep(0.05)
        _parked_handed[hwnd] = time.monotonic()
        return _user32.GetForegroundWindow() != hwnd


def _parked_off():
    """Moves off again each parked window that Windows has put back onto a screen. It does that when the
    screens change, and for an app that makes itself a small window above all others (measured with
    Calculator's "Keep on top": at the screen's corner in full size for a tenth of a second, then small at
    its top right). It is not drawn there (_parked_mark), but a click at that spot would go to it
    (measured). Only moved, as a window that is coming up is (_StoreAppStarts._follow): its exact place and
    size are the keeper's (_parked_steady). Not a minimized one, and not one lent to the user."""
    with _parked_hands:                             # not in the moment one is lent (parked_lend)
        with _parked_lock:
            apps = [app["hwnd"] for app in _parked if not app["lent"]]
        box = wintypes.RECT()
        for hwnd in apps:
            if (not _user32.IsIconic(hwnd) and _user32.GetWindowRect(hwnd, ctypes.byref(box))
                    and box.left > PARKED_AT + 5000):
                _user32.SetWindowPos(hwnd, None, PARKED_AT, box.top, 0, 0, 0x0015)     # no size, no order, not made the active one


def _keep_parked():
    """Looks after the parked apps, four times a second, while there are any: one that has the user's keyboard
    gives it back (Windows gives it one at its taskbar button), a minimized one is shown again (the same
    button minimizes it), and one that is not at its place is parked again. In between, a hundred times a
    second, one that Windows put back onto a screen is moved off (_parked_off). It notes the window the
    user is in, too: the keyboard goes back to that one."""
    global _parked_keeper
    _user32.SetThreadDpiAwarenessContext(-4)
    while True:
        end = time.monotonic() + 0.25
        while time.monotonic() < end:
            time.sleep(0.01)
            _parked_off()
        parked_note()
        with _parked_lock:
            parked_front()                          # forgets the ones that have closed
            if not _parked:
                _parked_handed.clear()
                _parked_keeper = None
                return
            apps = [app["hwnd"] for app in _parked if not app["lent"]]     # a lent one is the user's for now
        for hwnd in apps:
            try:
                if _user32.GetForegroundWindow() == hwnd:
                    # Asked for the keyboard in its first tenth of a second in front, an app takes it again,
                    # and is then asked only 0.7 s later (measured: 70 ms, then 751 ms, at a link to the Store).
                    time.sleep(0.1)
                if not parked_hand_back(hwnd):
                    continue                        # it still has the keyboard: tried again on the next round
                _parked_steady(hwnd)
            except Exception as e:
                logger.debug("Agent screen: a parked app could not be looked after: %r", e)


def parked_shift(hwnd):
    """What to add to a point of a parked window to get the point of the Agent screen its picture shows it
    at: (x, y)."""
    one = _one
    with _parked_hands, _real_pixels():             # nobody minimizes it between the two
        _parked_steady(hwnd)
        _, drawn = _frame_boxes(hwnd)
    return ((one.screen["x0"] if one else 0) - drawn.left, (one.screen["y0"] if one else 0) - drawn.top)


def _parked_pixels(hwnd):
    """A parked window's picture, as Windows draws one for a window that is on no screen (PrintWindow): its
    pixels (BGRX), the size they come in, and the part of them that is the drawn frame. None when it cannot
    be drawn."""
    with _parked_hands, _real_pixels():             # nobody minimizes it while it is drawn
        _parked_steady(hwnd)
        box, drawn = _frame_boxes(hwnd)
        width, height = box.right - box.left, box.bottom - box.top
        window_dc = _user32.GetWindowDC(hwnd) if width > 0 and height > 0 else None
        if not window_dc:
            return None
        dc = _gdi32.CreateCompatibleDC(window_dc)
        bitmap = _gdi32.CreateCompatibleBitmap(window_dc, width, height)
        try:
            before = _gdi32.SelectObject(dc, bitmap)
            drew = _user32.PrintWindow(hwnd, dc, 2)            # 2: what the graphics card draws too
            _gdi32.SelectObject(dc, before)
            header = (ctypes.c_uint32 * 10)(40, width, -height & 0xFFFFFFFF, 1 | 32 << 16)
            pixels = ctypes.create_string_buffer(width * height * 4)
            read = _gdi32.GetDIBits(dc, bitmap, 0, height, pixels, ctypes.byref(header), 0)
        finally:
            _gdi32.DeleteObject(bitmap)
            _gdi32.DeleteDC(dc)
            _user32.ReleaseDC(hwnd, window_dc)
    if not drew or not read:
        return None
    return pixels.raw, (width, height), (drawn.left - box.left, drawn.top - box.top,
                                         drawn.right - box.left, drawn.bottom - box.top)


def parked_close(hwnd, until=None):
    """Close a parked app, as its own Close button does. It is hidden first. Closed on show where it is parked,
    Windows saves that place for it, and it opens for the user the next time maximized, or at the left edge
    of the screen in the Agent screen's size (measured). The place of a window that closes hidden is not
    saved (measured: the saved one stayed as it was), so the user finds the app where they last had it. It
    is not minimized instead: the Store does not close while it is minimized (measured). An app that has not
    closed two seconds later asks something first (unsaved work, say): that one is left minimized on the
    user's taskbar, at its own place on their screen. `until`: the moment the two seconds end for a caller
    that closes several (stop); each still gets half a second."""
    global _parked_front
    with _parked_lock:
        app = next((app for app in _parked if app["hwnd"] == hwnd), None)
        if app is not None:
            _parked.remove(app)
        if _parked_front == hwnd:
            _parked_front = None
    if not _user32.IsWindow(hwnd):
        return
    with _parked_hands:
        _user32.ShowWindow(hwnd, 0)                 # hidden
        if app is not None:
            _user32.SetWindowLongPtrW(hwnd, -20, app["style"])         # its marks off (parked_add)
        _user32.PostMessageW(hwnd, 0x0010, 0, 0)    # WM_CLOSE
    end = time.monotonic() + 2.0
    if until is not None:
        end = max(min(end, until), time.monotonic() + 0.5)
    while _user32.IsWindow(hwnd) and not store_hidden(hwnd):           # Windows hides the frame of an app that closes
        if time.monotonic() >= end:
            # 7: minimized, and not made the active one. As flags, 2: maximized once it is shown again, which
            # one with no place of its own is too: its place now is the parked one.
            home = app["home"] if app is not None else None
            place = home or store_place(hwnd)
            if place is not None:
                place.flags, place.showCmd = (2 if home is None or home.showCmd == 3 else 0), 7
                with _real_pixels():
                    _user32.SetWindowPlacement(hwnd, ctypes.byref(place))
            break
        time.sleep(0.02)


def _close_left_parked():
    """Close the Store apps an earlier run left parked: a run that was ended hard could not close them, and
    nobody sees them, where they are or anywhere else: they are see-through (_parked_mark). One is known by
    its marks, wherever it is now, or by its place. A minimized one only loses its marks, and stays on the
    user's taskbar: the Store does not close while it is minimized, and shown again to be closed, Windows
    saved the parked place for its next start (both measured). So does a window with the marks and no app
    in it, one Windows kept of an app that closed: the next app Windows opens in it is the user's. Asked
    from a thread on the user's desktop."""
    with _real_pixels():
        for hwnd in store_frames():
            style, box = _user32.GetWindowLongPtrW(hwnd, -20), wintypes.RECT()
            there = (store_core(hwnd) and not _user32.IsIconic(hwnd)
                     and _user32.GetWindowRect(hwnd, ctypes.byref(box)) and abs(box.left - PARKED_AT) <= 100)
            if parked_is(hwnd) or not (there or style & _PARKED_MARKS == _PARKED_MARKS):
                continue
            app = store_core(hwnd) and not _user32.IsIconic(hwnd)
            if app:
                _user32.ShowWindow(hwnd, 0)                 # hidden, as parked_close closes one
            _user32.SetWindowLongPtrW(hwnd, -20, style & ~_PARKED_MARKS)
            if app:
                _user32.PostMessageW(hwnd, 0x0010, 0, 0)    # WM_CLOSE


def parked_lend(hwnd):
    """A parked app goes onto the user's own screen, in front, for the time they do something in it
    themselves (push_screen, windows/controller/service.py): the Agent screen is a desktop it is not on, so
    they could not reach it there. Its marks come off (with "do not make me the active one", a click of
    theirs would not give it their keyboard, and see-through they would not see it), it is put where the
    Agent screen's picture is on their main screen, and asked to take the keyboard. From then on it is
    theirs to move, minimize and type in: the keeper and the pictures leave it as it is. Gives whether it
    is with them."""
    with _parked_hands:
        app = parked_app(hwnd)
        if app is None:
            return False
        app["lent"] = True
        with _real_pixels():
            _user32.SetWindowLongPtrW(hwnd, -20, app["style"])
            if _user32.IsIconic(hwnd) or _user32.IsZoomed(hwnd):
                _user32.ShowWindow(hwnd, 4)         # shown as a plain window
            _park(hwnd, lent=True)
            # On top of the user's windows. Asked to the top as a plain window, it stayed under the window
            # the user was in, though it had their keyboard (measured): Windows lets no program in the
            # background do that. So it is put above every window for a moment, and made a plain one again,
            # which leaves it above the plain ones. 0x0013: no move, no size, not made the active one.
            _user32.SetWindowPos(hwnd, wintypes.HWND(-1), 0, 0, 0, 0, 0x0013)
            _user32.SetWindowPos(hwnd, wintypes.HWND(-2), 0, 0, 0, 0, 0x0013)
    _ask_in_front(hwnd)
    return True


def parked_take_back(hwnd):
    """A lent app (parked_lend) goes back to its place off the user's screen, with its marks, and is in
    front on the Agent screen again. The marks go on first: one the user minimized is shown again on the
    way, and see-through, that is not seen on their screen. The user's keyboard, which it has when they
    worked in it last, goes back to the window they were in before (parked_hand_back). Nothing to do for
    one that has closed meanwhile, or was not lent."""
    with _parked_hands:
        app = parked_app(hwnd)
        if app is None or not app["lent"]:
            return
        app["lent"] = False
        with _real_pixels():
            _parked_mark(hwnd, app["style"])
            _parked_steady(hwnd)
        parked_show(hwnd)
        _parked_handed.pop(hwnd, None)              # asked at once, whenever it last gave the keyboard back
        parked_hand_back(hwnd)


# ---- Store apps: a shell command that starts one (AgentScreen.run)
# A Store app's AppID in a command: its package family, "!", its id there (Microsoft.Paint_8wekyb3d8bbwe!App).
# Windows starts an app named so on the user's own screen, wherever it is asked from (measured with Paint);
# a desktop program's program file starts it here.
_STORE_APP = re.compile(r"shell:AppsFolder\\([\w.-]+_[a-z0-9]{13})!([\w.-]+)", re.IGNORECASE)
# A link in a command, by its kind: the word before its colon (calculator:, ms-windows-store://home). No
# drive (C:\), no PowerShell variable ($env:Path) and no static call ([Math]::Max) is one.
_STORE_LINK = re.compile(r"(?<![\w$:\\.-])([a-z][a-z0-9+.-]+):(?![:\\])")


def _store_manifest(family, app):
    """A Store app in its package's manifest: (its entry there, the package's folder). None when there
    is no such app."""
    kernel32 = ctypes.WinDLL("kernel32")
    count, length = ctypes.c_uint32(0), ctypes.c_uint32(0)
    kernel32.GetPackagesByPackageFamily(family, ctypes.byref(count), None, ctypes.byref(length), None)
    if not count.value:
        return None
    names = (ctypes.c_wchar_p * count.value)()
    text = ctypes.create_unicode_buffer(length.value)
    if kernel32.GetPackagesByPackageFamily(family, ctypes.byref(count), names, ctypes.byref(length), text):
        return None
    for full_name in names:
        size = ctypes.c_uint32(0)
        kernel32.GetPackagePathByFullName(full_name, ctypes.byref(size), None)
        folder = ctypes.create_unicode_buffer(size.value)
        if kernel32.GetPackagePathByFullName(full_name, ctypes.byref(size), folder):
            continue
        try:
            root = ElementTree.parse(Path(folder.value) / "AppxManifest.xml").getroot()
        except (OSError, ElementTree.ParseError):
            continue
        for entry in root.iter():
            if entry.tag.endswith("}Application") and (entry.get("Id") or "").lower() == app.lower():
                return entry, folder.value
    return None


def _store_program(family, app):
    """The program file of a Store app, from its package's manifest. None when it has none: an app that is
    not a desktop program (Calculator), which Windows opens only on the user's own desktop."""
    found = _store_manifest(family, app)
    if found is None:
        return None
    entry, folder = found
    desktop = entry.get("EntryPoint") == "Windows.FullTrustApplication" or any(
        key.endswith("}RuntimeBehavior") and value in ("packagedClassicApp", "win32App")
        for key, value in entry.attrib.items())
    program = entry.get("Executable")
    return str(Path(folder) / program) if desktop and program else None


def _store_one_copy(family, app):
    """Whether a Store app allows one copy of itself only: its manifest does not say it allows more
    (Calculator's does)."""
    found = _store_manifest(family, app)
    return found is not None and not any(key.endswith("SupportsMultipleInstances") and value == "true"
                                         for key, value in found[0].attrib.items())


def _store_named(command):
    """The Store apps a command names that Windows opens only on the user's own desktop: {AppID in small
    letters: (package family, id there)}. One written out after shell:AppsFolder\\, and the app that
    opens a link in the command (calculator:, ms-windows-store:, ms-settings:), as Windows itself
    answers for that kind of link. An app that is a desktop program is none: its program file opens it on
    the Agent screen (_store_program)."""
    app_ids = [f"{family}!{app}" for family, app in _STORE_APP.findall(command)]
    ask = ctypes.WinDLL("shlwapi").AssocQueryStringW
    ask.restype = ctypes.c_long
    ask.argtypes = (ctypes.c_uint32, ctypes.c_uint32, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_wchar_p,
                    ctypes.POINTER(ctypes.c_uint32))
    for link in set(_STORE_LINK.findall(command.lower())):
        size, app_id = ctypes.c_uint32(260), ctypes.create_unicode_buffer(260)
        if ask(0, 21, link, None, app_id, ctypes.byref(size)) == 0 and "!" in app_id.value:   # 21: the AppID
            app_ids.append(app_id.value)
    named = {}
    for app_id in app_ids:
        family, app = app_id.split("!", 1)
        if _store_manifest(family, app) is not None and _store_program(family, app) is None:
            named[app_id.lower()] = (family, app)
    return named


def _store_open_already(named):
    """A command that names a Store app which allows one copy of itself and is open: a new start, or a
    link, goes to that copy. Open on the user's own screen, it would come up there, in front of what
    they are doing: the command is not run, and the reply (the first thing given here) says so, with
    what to do. Open on the Agent screen (parked), it is put in front there and the command runs: the
    copy takes it where it is (measured with a link to a page of the Store: the page opened there, and
    the app was never on the user's screen). Gives (the reply or None, the titles of the ones on the
    Agent screen)."""
    here = []
    if not named:
        return None, here
    open_now = store_open()                 # AppID in small letters: its windows
    for app_id, (family, app) in named.items():
        windows = open_now.get(app_id)
        if not windows or not _store_one_copy(family, app):
            continue
        ours = next((hwnd for hwnd in windows if parked_is(hwnd)), None)
        title = store_title(ours or windows[0])
        if not ours:
            return {"success": False, "error": f"Not run: {title} is open on the user's own screen, and it allows one copy of "
                                               "itself: started from the Agent screen, it would come up there, in front of "
                                               "what the user is doing. Ask the user with ask_user: either they close it "
                                               "there, so that you can open it here, or they do this step in it themselves, "
                                               "on their own screen."}, here
        parked_show(ours)
        here.append(title)
    return None, here


class _StoreAppStarts:
    """A Store app of the kind Windows opens only on the user's own desktop (Calculator, the Store, Settings),
    started by a shell command on the Agent screen (AgentScreen.run): watched for while the command runs, and
    kept off the user's screen from the first moment its window is there (parked: the why is written above).

    Windows shows such an app in a window of its own frame program, often a spare one it kept. So a window
    counts as newly opened by what it holds (a title, or the app's own window inside) where it held none
    before the command, not by being a new window; a blank spare one is left alone. From its first title the
    window is under a second from being shown, and Windows moves it to its place on the user's screen on the
    way: until it is shown it is looked at without a pause, and moved off again each time.

    Whose app it is shows only once the app's own window is inside, by its AppID. One this command did not
    open (the user opened an app of their own in the same moment) goes back at once to where Windows had put
    it. Once the command's app is shown it gives the user's keyboard back (parked_hand_back: Calculator does
    not come up without having had it), and is then one of the Agent screen's apps (parked_add). Every
    window that comes up is looked after so, each by itself (_follow)."""

    EVERY = 0.002       # seconds between two looks, while no window is coming and once one is shown
    FIRST = 3.0         # after the command, a window that is to come has its title by then
    LOADS = 20.0        # and one that has it is given this long to come up
    # Once shown with its own window inside, the app is still coming in front for a moment. Asked for the
    # keyboard at once, it took it again in 4 runs of 6 and gave it back only 0.7 s later; a tenth of a second
    # later, never in 9 (measured). The Store's own window can come in after it is shown: asked 56 ms after
    # that, it took the keyboard again for two seconds (measured). One with no window inside after
    # SHOWN_BARE seconds gives the keyboard back all the same.
    SETTLES = 0.1
    SHOWN_BARE = 2.0
    # Words of a command that name no app.
    COMMON = frozenset(("microsoft", "windows", "start", "process", "shell", "appsfolder", "windowstyle",
                        "maximized", "explorer", "powershell", "invoke", "item", "filepath", "argumentlist"))
    _last = None        # the one of the command before: two never look at the same windows

    def __init__(self, command, named, here=()):
        """`named`: the Store apps of this kind the command names (_store_named). `here`: the
        titles of those that are open on the Agent screen already, and take the command where they are."""
        self.command, self.named = command, named
        # an app of the apps folder is started, and which one is not written out (its AppID is in a variable)
        self.any = "shell:appsfolder" in command.lower() and not _STORE_APP.search(command)
        self.titles = list(here)    # the apps the command opened here, or went to here, by their titles
        self.failed = None          # or, in words, why one that began to come did not
        self._coming = {}           # the windows that came up, each with the thread that follows it (_follow)
        self._ended, self._closed = threading.Event(), threading.Event()
        # The command before, while it was still looking for a window that comes late (calc is back at once,
        # and Calculator's window comes after it): one that comes up now may be that command's, and is asked
        # of it too (_its), for as long as it would have looked itself.
        self._before, self._before_till = None, 0.0
        last, _StoreAppStarts._last = _StoreAppStarts._last, self
        if last is not None:
            if last._thread.is_alive():
                self._before, self._before_till = last, time.monotonic() + self.FIRST
            if time.monotonic() >= last._before_till:
                last._before = None                 # the one before that has had its time
            last._closed.set()
            last._thread.join(self.LOADS)
        # What each frame is before the command: (it has a title, it is an open app). An open app has its own
        # window inside, or is minimized (then that window is outside, and the frame is not hidden): the user's,
        # or one of the Agent screen's own. It is never taken for the command's.
        self._was = {hwnd: (bool(store_title(hwnd)), bool(store_core(hwnd)) or not store_hidden(hwnd))
                     for hwnd in store_frames()}
        if self._before is not None:
            # A window that was blank for the command before, and that it did not follow: one that began to
            # come between the two commands is still to come, though it has its title by now.
            self._was.update((hwnd, was) for hwnd, was in last._was.items()
                             if hwnd in self._was and was == (False, False) and hwnd not in last._coming)
        parked_note()        # the window the user is in now: the app that comes gives the keyboard back to it
        self._thread = threading.Thread(target=self._watch, name="autocua-store-app", daemon=True)
        self._thread.start()

    def _its(self, app_id, title):
        """Whether the Store app in a window that came is this command's, and not one the user opened on
        their own screen in the same moment: the command names it (by its AppID, or by a link that opens
        it), or starts an app of the apps folder without writing out which, or holds a word that a word of
        the app's name begins with (calc for Calculator: Windows' old calc.exe only starts the Store app).
        A word that is only somewhere inside the name is none: "soft" is in the name of every app of
        Microsoft's."""
        if app_id and app_id.lower() in self.named:
            return True
        if self.any or (self.named and not app_id):
            return True
        words = set(re.findall(r"[a-z]{4,}", self.command.lower())) - self.COMMON
        parts = set()               # the words of its name: of its package's, and of its title
        for part in re.findall(r"[a-z]+", ((app_id or "").split("_")[0] + " " + title).lower()):
            parts.add(re.sub(r"^(microsoft|windows)(?=.)", "", part))       # WindowsCalculator is Calculator
        if any(part.startswith(word) for word in words for part in parts - self.COMMON):
            return True
        before = self._before       # or the command before's, which was still looking when this one came
        return before is not None and time.monotonic() < self._before_till and before._its(app_id, title)

    def _watch(self):
        try:
            self._look()
        except Exception as e:
            logger.warning("Agent screen: a Store app's start was not watched to its end: %r", e)

    def _look(self):
        """Looks for the windows that come up, till FIRST seconds after the command, and has each one
        followed on a thread of its own (_follow): a command may open two apps, and while one of them gives
        the keyboard back, the other is still kept off the screen. The window the user is in is noted here
        too: they may go to another one while the command runs, and the keyboard is to go back to the one
        they are in."""
        user32 = _user32
        user32.SetThreadDpiAwarenessContext(-4)                  # this thread counts in real pixels
        again, ended, noted = set(), None, 0.0
        while True:
            now = time.monotonic()
            if ended is None and self._ended.is_set():
                ended = now
            coming = {hwnd for hwnd, thread in list(self._coming.items()) if thread.is_alive()}
            front = user32.GetForegroundWindow()
            if front not in coming and now - noted >= 0.05:
                noted = now
                parked_note()
            for hwnd in store_frames():
                if hwnd in coming:
                    continue
                titled, held = self._was.get(hwnd, (False, False))
                if held:
                    # An app that was open before the command. One of the Agent screen's own that the
                    # command went to (it allows one copy: a new start, or a link, goes to the copy that is
                    # open) has come in front by that.
                    if (front == hwnd and hwnd not in again and parked_is(hwnd)
                            and self._its(store_app_id(hwnd), store_title(hwnd))):
                        again.add(hwnd)
                        parked_show(hwnd)
                        self._name(store_title(hwnd))
                elif store_core(hwnd) or (store_title(hwnd) and not titled):
                    self._coming[hwnd] = threading.Thread(target=self._followed, args=(hwnd,),
                                                          name="autocua-store-app", daemon=True)
                    self._coming[hwnd].start()
                    coming.add(hwnd)
            if not coming and (self._closed.is_set() or (ended is not None and now - ended > self.FIRST)):
                return
            time.sleep(self.EVERY)

    def _name(self, title):
        if title and title not in self.titles:
            self.titles.append(title)

    def _followed(self, hwnd):
        try:
            self._follow(hwnd)
        except Exception as e:
            logger.warning("Agent screen: a Store app's start was not watched to its end: %r", e)

    def _follow(self, coming):
        """One window that is coming up, from its first title: kept off the user's screen till it is one of
        the Agent screen's apps (parked_add), or goes back to the user (it is not this command's), or is
        closed again (it did not come up)."""
        user32 = _user32
        user32.SetThreadDpiAwarenessContext(-4)                  # this thread counts in real pixels
        moved = 0x0015                                           # SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
        expected = bool(self.named or self.any)
        home = place = steady = up = inside = None
        its, began = False, time.monotonic()
        while True:
            now = time.monotonic()
            if not user32.IsWindow(coming):
                return                                           # it closed again as it opened
            if user32.IsZoomed(coming) and not user32.IsIconic(coming):
                # Windows opens it maximized. Maximized, it went back onto the user's screen, with their
                # keyboard, each time it was shown again after giving the keyboard back (measured with the
                # Store). So it is made a plain window as soon as it is maximized, which is while it is still
                # hidden, and is one for as long as it is parked. Windows keeps "maximized" for its next start
                # all the same: what it saved for the app is not changed by this visit (parked_close).
                home = home or store_place(coming)
                if home is not None:
                    home.showCmd = 3
                user32.ShowWindow(coming, 4)                     # a plain window, not made the active one
            box = wintypes.RECT()
            user32.GetWindowRect(coming, ctypes.byref(box))
            if box.left > PARKED_AT + 5000 and not user32.IsIconic(coming):
                # Windows has put it at its place on the user's screen, not shown yet: the place is noted
                # (for the day it closes, or to give it back), and off it goes again.
                if home is None and box.right - box.left >= 300:
                    home = store_place(coming)
                place = (box.left, box.top)
                user32.SetWindowPos(coming, None, PARKED_AT, box.top, 0, 0, moved)
            if not its and store_core(coming):
                if not self._its(store_app_id(coming), store_title(coming)):
                    # Not this command's: the user opened it. Back where Windows had put it, and not looked at again.
                    self._give_back(coming, home, place)
                    self._was[coming] = (True, True)
                    return
                its = True
            shown = not store_hidden(coming)
            if shown and up is None:
                up = now
            if shown and inside is None and store_core(coming):
                inside = now
            if shown and (its or expected) and (now - (inside or now) >= self.SETTLES or now - up >= self.SHOWN_BARE):
                # It is up: the user's keyboard goes back to the window they were in. A command that names
                # no Store app waits for the app's own window first: the app may be the user's.
                if not parked_hand_back(coming):
                    steady = None                                # it still has it: tried again, at most every 0.7 s
                elif its:
                    steady = steady or now
                    if now - steady >= 0.3:
                        break
            stopped = _one is None                               # the Agent screen has ended (stop): nothing more is parked
            if stopped or now - began > self.LOADS:
                self._was[coming] = (True, True)                 # whatever becomes of it, it is not followed again
                if its and shown and not stopped:
                    break                                        # up, but it keeps taking the keyboard: the Agent screen's keeper goes on
                if its or expected:
                    if not stopped:
                        self.failed = (f"{store_title(coming) or 'The app'} did not come up on the Agent screen "
                                       f"in {self.LOADS:.0f} seconds, and was closed again. Run the command once more.")
                    user32.ShowWindow(coming, 0)                 # hidden, as parked_close closes one
                    user32.PostMessageW(coming, 0x0010, 0, 0)    # WM_CLOSE
                else:
                    self._give_back(coming, home, place)
                return
            # Until it is shown, no pause (the other threads get their turn): shown on the user's screen for
            # the 2 ms of a pause, it can be in a picture the screen draws. One that takes long is not waited
            # for that way.
            time.sleep(self.EVERY if up is not None or now - began > 5.0 else 0)
        self._was[coming] = (True, True)                         # an open app from here on: one of the Agent screen's
        parked_add(coming, home)
        title = store_title(coming)
        self._name(title)
        logger.info("Agent screen: %s is kept off the user's screen, and shown here", title)

    def _give_back(self, hwnd, home, place):
        """A window that is not this command's goes back to where Windows had put it for the user: maximized
        again if it was (it was made a plain window here), else at its place."""
        user32 = _user32
        if home is not None and home.showCmd == 3:
            user32.SetWindowPlacement(hwnd, ctypes.byref(home))
        elif place:
            user32.SetWindowPos(hwnd, None, place[0], place[1], 0, 0, 0x0015)

    def came(self):
        """After the command: the titles of the Store apps it opened on the Agent screen, or went to there,
        in the order they came. A command that names such apps is waited for until as many are up as it
        names and none is still coming; any other is held up only while a window is coming. The windows
        are looked for a little longer all the same (FIRST), for an app that comes late."""
        self._ended.set()
        want = len(self.named) or int(self.any)
        end = time.monotonic() + self.FIRST + self.LOADS + 5.0
        while self._thread.is_alive() and time.monotonic() < end:
            coming = any(thread.is_alive() for thread in list(self._coming.values()))
            if not coming and (len(self.titles) >= want or self.failed):
                break
            self._thread.join(0.02)
        return list(self.titles)


def _eased(part):
    """How far along its way (0 to 1) the mouse is after a part (0 to 1) of
    _MOUSE_TRAVEL: CSS's cubic-bezier() with _MOUSE_EASE, worked out as glow.js
    does it (`cubicBezier`)."""
    if not part > 0.0:
        return 0.0
    if part >= 1.0:
        return 1.0
    x1, y1, x2, y2 = _MOUSE_EASE

    def at(a, b, t):
        return ((1.0 + 3.0 * a - 3.0 * b) * t + 3.0 * b - 6.0 * a) * t * t + 3.0 * a * t

    low, high = 0.0, 1.0
    for _ in range(20):
        middle = (low + high) / 2.0
        if at(x1, x2, middle) < part:
            low = middle
        else:
            high = middle
    return at(y1, y2, (low + high) / 2.0)


def _pressed(since, down):
    """The arrow's size (1 at rest, smaller while pressed) `since` seconds
    after it began to go down (`down` False: to come up again), and whether
    it is still on its way: the steps your own pointer takes when you press a
    button (agent_glow.CLICK_STEPS, the first at once, each next one
    CLICK_STEP_MS later)."""
    from ...utils import agent_glow
    steps = agent_glow.CLICK_STEPS
    top = len(steps) - 1
    gone = min(top, 1 + int(since * 1000.0 / agent_glow.CLICK_STEP_MS))
    return steps[gone if down else top - gone], gone < top


def _glow(now):
    """The share of its full light the arrow's glow has at the moment `now`
    (time.monotonic): its slow pulse, in _GLOW_STEPS steps. And when its next
    step comes."""
    step = _GLOW_CYCLE / _GLOW_STEPS
    count = int(now / step)
    high = 0.5 - 0.5 * math.cos(2.0 * math.pi * (count % _GLOW_STEPS) / _GLOW_STEPS)
    return _GLOW_LOW + (1.0 - _GLOW_LOW) * high, (count + 1) * step


_ARROWS = {}


def _arrow(scale, zoom=1.0):
    """The agent's mouse for a picture `scale` times as big as the screen, as
    two pictures of one size: its glow at full light (how dense the light is
    at each pixel) and the arrow on its dark inside (see-through around it);
    and where its tip is in them. The arrow is a still picture of the one
    utils/agent_glow.py draws, in the size your own pointer has during a run;
    `zoom` below 1 is the arrow pressed, shrunk toward its tip, which stays on
    the same pixel."""
    from ...utils import agent_glow
    side = max(8, round(agent_glow.cursor_size() * scale))
    if (side, zoom) not in _ARROWS:
        # The arrow's whole shape (its line and what it holds), pressed as render_frame presses it.
        canvas = side * 4
        shape = agent_glow.stroke_mask(side, 4, filled=True)
        if zoom < 1.0:
            small = shape.resize((max(1, round(canvas * zoom)),) * 2, Image.Resampling.BOX)
            shape = Image.new("L", (canvas, canvas), 0)
            shape.paste(small, tuple(round(agent_glow.TIP[n] * canvas / agent_glow.VIEWBOX * (1.0 - zoom))
                                     for n in (0, 1)))
        shape = shape.resize((side, side), Image.Resampling.BOX)
        radius = max(1.5, side * _GLOW_RADIUS)
        pad = int(radius * 3) + 1
        whole = Image.new("L", (side + 2 * pad,) * 2, 0)
        whole.paste(shape, (pad, pad))
        # The glow: that shape blurred, with no light where the arrow itself is.
        light = whole.filter(ImageFilter.GaussianBlur(radius)).point(lambda a: min(255, int(a * _GLOW_STRENGTH)))
        light = ImageChops.multiply(light, whole.point(lambda a: 255 - a))
        # The arrow: its inside dark, its line on top.
        body = Image.new("RGBA", whole.size, _INSIDE_RGBA[:3] + (0,))
        body.putalpha(whole.point(lambda a: a * _INSIDE_RGBA[3] // 255))
        body.alpha_composite(agent_glow.render_frame(side, 0.0, zoom=zoom), (pad, pad))
        tip = agent_glow.hotspot_for(side)
        _ARROWS[side, zoom] = (light, body, (tip[0] + pad, tip[1] + pad))
    return _ARROWS[side, zoom]


def _fit(picture, edge):
    """The picture, no wider or higher than `edge` pixels."""
    shrink = edge / max(picture.size)
    if shrink >= 1.0:
        return picture
    return picture.resize((max(1, int(picture.width * shrink)), max(1, int(picture.height * shrink))),
                          Image.Resampling.BILINEAR)


class AgentScreen:
    """The second desktop: its start, the programs on it, its pictures, and the
    agent's mouse in its film. Made on first use, and asked one thing at a
    time."""

    def __init__(self):
        self.screen = _ask(_desktop.start)   # where its picture sits on the screen: x0, y0, width, height
        try:
            _desktop.wallpaper(_WALLPAPER)
        except Exception as e:               # the Agent screen works the same with your own wallpaper
            logger.warning("Agent screen: its own wallpaper is not shown: %s", e)
        try:
            _close_left_parked()
        except Exception as e:
            logger.warning("Agent screen: a Store app an earlier run left parked was not closed: %s", e)
        self._apps = []                      # (name, program file) of every app started here, in the order they came
        self._starts = None                  # the Store apps the shell's last command opens here (run, store_came)
        self._frame = None                   # the film: the newest picture taken for it
        self._came = threading.Condition()   # a picture came, or the mouse was sent somewhere: told to all who watch
        self._watchers = 0                   # how many watch the film now
        self._camera = None                  # the thread that takes the film's pictures, while someone watches
        self._pace = threading.Lock()        # the two above change together
        # The agent's mouse: the point of the screen it is at, or goes to. On show from the start, in the middle.
        self._pointer = (self.screen["x0"] + self.screen["width"] / 2.0,
                         self.screen["y0"] + self.screen["height"] / 2.0)
        self._travel = None                  # while it travels: (the point it set off from, when)
        self._down = None                    # while it presses: when it goes (or went) down
        self._up = None                      # while it comes up again: when it began to

    def alive(self):
        return _desktop.running()

    def shot(self):
        """Its picture, as an RGB image."""
        return self._picture(self._taken())

    def _taken(self):
        """What the screen shows now, as it is taken: the second desktop's pixels; or, while a parked Store
        app is in front here, that app's own (_parked_pixels)."""
        front = parked_front()
        shown = _parked_pixels(front) if front else None
        return shown if shown is not None else _ask(_desktop.shot)

    def _picture(self, taken):
        """The screen's picture from what _taken gave, as an RGB image. A parked app's starts at the top left
        and fills it (_park)."""
        size = (self.screen["width"], self.screen["height"])
        if isinstance(taken, tuple):
            pixels, whole, part = taken
            picture = Image.new("RGB", size)
            picture.paste(Image.frombuffer("RGB", whole, pixels, "raw", "BGRX", 0, 1).crop(part))
            return picture
        return Image.frombytes("RGB", size, taken, "raw", "BGRX")

    def launch(self, command, name=None):
        """Start a command line there: {"pid", "window", "exited"} (device_open in Win_CUA.rs). `name`, the
        app's name, goes in the list of what is open there (opened), with its program file: the command
        line's first part, in quotes when it holds a space."""
        started = json.loads(_ask(_desktop.launch, command))
        if name:
            program = command[1:command.find('"', 1)] if command.startswith('"') else command.split(" ")[0]
            self._apps.append((name, os.path.normcase(program)))
        return started

    def run(self, command, folder):
        """Run a PowerShell command there, in `folder`, as the shell tool runs one on your desktop: a program it
        starts opens on the second desktop, not on your screen, and ends with the Agent screen. The result the
        coder's sandbox gives, which the shell tool reads (run in Win_CUA.rs).

        A Store app is the one kind of app that would still open on the user's screen. A desktop program
        among them, started by its AppID, is not run: the reply gives its program file, which opens it
        here. Any other is kept off their screen from the first moment and shown here (_StoreAppStarts);
        store_came, asked after the command, says what came."""
        self._starts = None
        for family, app in _STORE_APP.findall(command):
            program = _store_program(family, app)
            if program:
                return {"success": False, "error": "Not run: from the Agent screen, a Store app started by its AppID still "
                                                   "opens on the user's own screen. Start its program file instead, which "
                                                   f"opens here: Start-Process '{program}' -WindowStyle Maximized"}
        try:
            named = _store_named(command)
            refused, here = _store_open_already(named)
            if refused:
                return refused
            self._starts = _StoreAppStarts(command, named, here)
        except Exception as e:               # the command runs all the same: such an app then opens on the user's screen
            logger.warning("Agent screen: Store apps are not kept off the user's screen: %r", e)
        try:
            return _ask(_desktop.run, command, folder)
        except BaseException:
            if self._starts is not None:
                self._starts._ended.set()    # nothing more comes: its watching ends
            raise

    def store_came(self, result):
        """After run, with its result: what the Store apps the command opened here add to it, for the shell's
        reply. Their names, and how such an app is worked in, after what the command printed; or, for one
        that began to come and did not come up, why not. The command's apps are waited for here
        (_StoreAppStarts.came)."""
        starts, self._starts = self._starts, None
        if starts is None:
            return result
        came = starts.came()
        if not isinstance(result, dict):
            return result
        if starts.failed:
            result["success"] = False
            result["error"] = starts.failed
        elif came:
            if len(came) == 1:
                note = (f"{came[0]} is open on the Agent screen. It is a Store app: work in it with left_click, "
                        "input and typewrite. Keys are not pressed there, but for Enter in a search box "
                        "and alt+f4, which closes it.")
            else:
                front = parked_front()
                note = (f"{', '.join(came[:-1])} and {came[-1]} are open on the Agent screen, "
                        f"{store_title(front) if front else came[-1]} in front: change between them with switch_app. "
                        "They are Store apps: work in them with left_click, input and typewrite. Keys are not "
                        "pressed there, but for Enter in a search box and alt+f4, which closes the one in front.")
            result["stdout"] = (str(result.get("stdout") or "").rstrip() + "\n").lstrip() + note
        return result

    def opened(self):
        """What is open on the second desktop, for the list beside the app's big live view: the names of the
        apps started on it that have a window there, in the order they were started, each once, as the Mac's
        Agent screen gives them. A window of any process of the app's program file counts, not only of the one
        started: Notepad's starts a second Notepad that takes the window, and ends (measured). An app the
        shell started there (run) is named as Windows names it (_described) once its window is seen; the
        desktop's own Explorer is not listed."""
        shown = {}                           # program file -> a process of it with a window there
        for pid in _window_owners():
            try:
                shown[os.path.normcase(psutil.Process(pid).exe())] = pid
            except psutil.Error:
                pass                         # it has ended, or is not this user's to read
        known = {program for _, program in self._apps}
        for program in sorted(set(shown) - known - {_EXPLORER}):
            self._apps.append((_described(shown[program], program), program))
        names = []
        for name, program in list(self._apps):
            if program in shown and name not in names:
                names.append(name)
        with _parked_lock:                   # the Store apps kept off the user's screen are open here too
            names += [app["title"] for app in _parked if not _parked_gone(app["hwnd"]) and app["title"] not in names]
        return names

    def _watched(self, by):
        """One more (or one fewer) watches the film. The first one starts the
        camera; after the last it ends by itself. A camera that is gone while
        someone still watches (the desktop ended and is up again, or its
        thread met an error) is started again here: every watcher asks with 0
        on each of its rounds."""
        with self._pace:
            self._watchers += by
            if self._watchers > 0 and (self._camera is None or not self._camera.is_alive()):
                self._camera = threading.Thread(target=self._take, daemon=True)
                self._camera.start()

    def _take(self):
        """The camera: while someone watches the film, the next picture of the
        second desktop _FILM_PACE seconds after the one before came (about 4 a
        second with two windows open: a picture takes its time too). One that
        shows what the one before showed is dropped here, so a desktop that
        stands still gives the watchers nothing to make a picture from. The
        camera's own pictures go on meanwhile: they are how it sees that.
        While the desktop is busy with something else (an app is coming up)
        the next picture waits for it."""
        last = None
        while True:
            with self._pace:
                if self._watchers <= 0 or not self.alive():
                    self._camera = None
                    self._frame = None       # a later watcher's first picture is taken then, not now
                    return
            if self._mouse()[2]:
                # The agent's mouse travels or presses: no picture of the desktop meanwhile. Taking one
                # holds Python up for a few milliseconds, and a new one costs the film a resize: the
                # film's pictures of the mouse would come unevenly.
                time.sleep(_MOUSE_PACE)
                continue
            try:
                pixels = self._taken()
            except AgentScreenError:
                pixels = None                # it has stopped, or did not answer: the next one is tried
            if pixels is not None and pixels != last:
                last = pixels
                frame = self._picture(pixels)
                with self._came:
                    self._frame = frame
                    self._came.notify_all()
            time.sleep(_FILM_PACE)

    def film(self, edge):
        """The second desktop as a film, for the app's big live view: its
        pictures as JPEG bytes, the newest right away and then each new one as
        it comes, no wider or higher than `edge` pixels, the agent's mouse
        drawn into them. One that came while another was made is skipped, so
        the film never falls behind. It ends with the second desktop, or when
        the watcher closes it."""
        edge = min(max(int(edge), _FILM_EDGE[0]), _FILM_EDGE[1])
        try:
            self._watched(+1)                # in the try: the count is given back whatever comes of it
            seen = small = None
            drawn = None                     # the mouse in the last picture made: (its point, its size, its glow)
            due = 0.0                        # when the next picture is to be made
            while self.alive():
                self._watched(0)             # the camera is gone while the desktop is up: a new one
                if self._mouse()[2]:
                    # It travels or presses: a picture every _MOUSE_PACE seconds, evenly. time.sleep keeps
                    # that to the millisecond; a wait on the condition goes by Windows' 15.6 ms ticks.
                    time.sleep(max(0.0, due - time.monotonic()))
                else:
                    with self._came:         # the glow's next step, or a new picture or the mouse sent off first
                        self._came.wait(max(0.0, due - time.monotonic()))
                with self._came:
                    frame = self._frame
                    at, zoom, moves = self._mouse()
                glow, due = _glow(time.monotonic())
                if moves:
                    due = time.monotonic() + _MOUSE_PACE
                if frame is None or (frame is seen and drawn == (at, zoom, glow)):
                    continue                 # nothing new to show
                sent = None
                try:
                    if frame is not seen:
                        seen, small = frame, None    # tried once, whatever comes of it
                        small = _fit(frame, edge)
                    if small is not None:
                        picture = small.copy()
                        try:
                            self._draw_mouse(picture, at, zoom, glow, small.width / frame.width)
                        except Exception:
                            pass             # a mouse that cannot be drawn must not cost the film
                        out = io.BytesIO()
                        # Colour at full size: at half, JPEG's usual way, the mouse's thin line goes grey.
                        picture.save(out, format="JPEG", quality=_FILM_QUALITY, subsampling=0)
                        sent = out.getvalue()
                except Exception:
                    pass                     # a picture that could not be made: the next one is tried
                drawn = (at, zoom, glow)
                if sent is not None:
                    yield sent
        finally:
            self._watched(-1)

    def mouse_to(self, x, y):
        """Send the agent's mouse to a point of the screen (the pixels a scan
        gives) and press it there, for a click: the film shows it travel there
        and go down. Gives the seconds until the click may go out, for the
        click to wait: then the arrow is down. It takes them whether anybody
        watches the film or not. Once the click is done (or did not happen),
        mouse_up() lets the arrow come up again."""
        with self._came:
            at, _, _ = self._mouse()
            now = time.monotonic()
            self._travel = (at, now)
            self._pointer = (float(x), float(y))
            self._down, self._up = now + _MOUSE_TRAVEL, None
            self._came.notify_all()
        return _MOUSE_TRAVEL + _MOUSE_PRESS

    def mouse_drag_to(self, x, y):
        """Send the agent's mouse, pressed by mouse_to(), on to another point
        with the press held, for a drag: the film shows it travel there
        down. Gives the seconds until it is there. mouse_up() lets it come up
        again."""
        with self._came:
            at, _, _ = self._mouse()
            now = time.monotonic()
            self._travel = (at, now)
            self._pointer = (float(x), float(y))
            if self._down is None or self._down > now:
                self._down = now             # not pressed yet: it is down from now, wherever the arrow is
            self._came.notify_all()
        return _MOUSE_TRAVEL

    def mouse_up(self):
        """The click is done, or did not happen: the agent's mouse comes up
        again. If its press had not begun yet, it just does not press."""
        with self._came:
            if self._down is not None:
                now = time.monotonic()
                self._up = now if now >= self._down else None
                self._down = None
                self._came.notify_all()

    def _mouse(self):
        """The agent's mouse at this moment: the point of the screen its tip is
        drawn at (on its way while it travels), its size (1 at rest, smaller
        while pressed) and whether it moves: it travels, goes down or comes
        up, or its press is still to come."""
        with self._came:
            now = time.monotonic()
            at, zoom, moves = self._pointer, 1.0, False
            if self._travel is not None:
                (x, y), since = self._travel
                part = (now - since) / _MOUSE_TRAVEL
                if part < 1.0:
                    done = _eased(part)
                    at, moves = (x + (at[0] - x) * done, y + (at[1] - y) * done), True
                else:
                    self._travel = None          # it has arrived
            if self._down is not None:
                if now < self._down:
                    moves = True                 # its press is still to come
                else:
                    zoom, going = _pressed(now - self._down, True)
                    moves = moves or going
            elif self._up is not None:
                zoom, going = _pressed(now - self._up, False)
                if going:
                    moves = True
                else:
                    self._up = None              # it is up again
            return at, zoom, moves

    def _draw_mouse(self, picture, at, zoom, glow, scale):
        """Draw the agent's mouse into a picture of the second desktop that is
        `scale` times as big as the screen: its tip at the point `at` of the
        screen, `zoom` times its size (below 1 while pressed), its glow at the
        share `glow` of its full light."""
        light, body, tip = _arrow(scale, zoom)
        place = (round((at[0] - self.screen["x0"]) * scale) - tip[0],
                 round((at[1] - self.screen["y0"]) * scale) - tip[1])
        picture.paste(Image.new("RGB", light.size, _GLOW_RGB), place, light.point(lambda a: int(a * glow)))
        picture.paste(body, place, body)


_one = None
_one_lock = threading.Lock()


def agent_screen():
    """This app's Agent screen, started on first use, and again if it ended."""
    global _one
    with _one_lock:
        if _one is None or not _one.alive():
            _one = AgentScreen()
        return _one


def running():
    """This app's Agent screen while it has one that is up, else None. Asking never
    makes one: for those who only watch (the app's big live view)."""
    one = _one
    return one if one is not None and one.alive() else None


def stop():
    """End every app on the second desktop and let it go. Folder windows there are
    closed first, as their Close button does (close_folders in Win_CUA.rs): one
    that is ended with the app instead stays in Windows' own list of folder
    windows as "opening", and that folder then does not open on your own desktop
    until Explorer starts again. So the app calls this as it closes
    (ui/service.py), and Python does at its exit. The Store apps kept off your
    screen are the Agent screen's too, and are closed with it (parked_close):
    all of them within two seconds, since the app is given five to close."""
    global _one
    with _one_lock:
        _one = None
        try:
            until = time.monotonic() + 2.0
            for app in list(_parked):
                parked_close(app["hwnd"], until)
        finally:
            _desktop.stop()


atexit.register(stop)
