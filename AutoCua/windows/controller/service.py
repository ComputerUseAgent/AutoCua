import contextlib
import ctypes
import logging
import os
import random
import subprocess
import sys
import threading
import time
import warnings
from ctypes import wintypes
warnings.filterwarnings("ignore", category=SyntaxWarning, module="pywinauto")
import win32api
import win32con
import pyautogui
from interception import Interception, MouseStroke
from PIL import ImageGrab
import numpy as np
from .tool.kernel_input import release_all_inputs as kernel_release

# Interception mouse constants for UIPI-protected windows
# Note: Interception driver uses different constants than win32api
INTERCEPTION_MOUSE_LEFT_BUTTON_DOWN = 0x001
INTERCEPTION_MOUSE_LEFT_BUTTON_UP = 0x002
INTERCEPTION_MOUSE_RIGHT_BUTTON_DOWN = 0x004
INTERCEPTION_MOUSE_RIGHT_BUTTON_UP = 0x008
INTERCEPTION_MOUSE_MOVE_RELATIVE = 0x000
INTERCEPTION_MOUSE_MOVE_ABSOLUTE = 0x001
INTERCEPTION_MOUSE_VIRTUAL_DESKTOP = 0x002

# Apps where pyautogui is blocked (UIPI-protected) — routed to kernel typewrite
KERNEL_INPUT_APPS = ["Windows Security"]

# Configure pyautogui for instant movement
pyautogui.MINIMUM_DURATION = 0
pyautogui.MINIMUM_SLEEP = 0
pyautogui.PAUSE = 0
pyautogui.FAILSAFE = False

# Configure logger
logger = logging.getLogger(__name__)

# ---------------------------------------------------------------------------
# Clipboard — the insertion path for every `input` value (see _paste_text)
# ---------------------------------------------------------------------------
# Driven through ctypes rather than pyperclip, which only ever reads and writes
# CF_UNICODETEXT. Putting the clipboard back after a paste therefore dropped
# everything else the user had copied — an image, a file copied in Explorer,
# rich text — and every value the agent pasted, passwords included, landed in
# clipboard history (Win+V) and in the cloud clipboard.
_user32 = ctypes.WinDLL("user32", use_last_error=True)
_kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

# restype matters on 64-bit: without it ctypes truncates handles to int
_user32.CreateWindowExW.restype = ctypes.c_void_p
_user32.CreateWindowExW.argtypes = [
    ctypes.c_uint32, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_uint32,
    ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
    ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
_user32.DestroyWindow.argtypes = [ctypes.c_void_p]
_user32.OpenClipboard.argtypes = [ctypes.c_void_p]
_user32.EnumClipboardFormats.argtypes = [ctypes.c_uint]
_user32.EnumClipboardFormats.restype = ctypes.c_uint
_user32.GetClipboardData.argtypes = [ctypes.c_uint]
_user32.GetClipboardData.restype = ctypes.c_void_p
_user32.SetClipboardData.argtypes = [ctypes.c_uint, ctypes.c_void_p]
_user32.SetClipboardData.restype = ctypes.c_void_p
_user32.RegisterClipboardFormatW.argtypes = [ctypes.c_wchar_p]
_user32.RegisterClipboardFormatW.restype = ctypes.c_uint
_user32.GetClipboardSequenceNumber.restype = ctypes.c_uint32
_kernel32.GlobalAlloc.argtypes = [ctypes.c_uint, ctypes.c_size_t]
_kernel32.GlobalAlloc.restype = ctypes.c_void_p
_kernel32.GlobalLock.argtypes = [ctypes.c_void_p]
_kernel32.GlobalLock.restype = ctypes.c_void_p
_kernel32.GlobalUnlock.argtypes = [ctypes.c_void_p]
_kernel32.GlobalSize.argtypes = [ctypes.c_void_p]
_kernel32.GlobalSize.restype = ctypes.c_size_t
_kernel32.GlobalFree.argtypes = [ctypes.c_void_p]
_kernel32.GlobalFree.restype = ctypes.c_void_p

_GMEM_MOVEABLE = 0x0002

# Formats whose clipboard entry is a GDI or private handle rather than bytes.
# The handle dies with the EmptyClipboard below, so copying it out and setting
# it back would hand the next reader a dangling handle; they are skipped. What
# users actually copy survives anyway: an image is also published as CF_DIB (8)
# or CF_DIBV5 (17) and Windows synthesises CF_BITMAP back from it, and files
# copied in Explorer are CF_HDROP (15). Both are plain memory.
_HANDLE_FORMATS = {2, 3, 9, 14, 0x0080, 0x0082, 0x0083, 0x008E}

# Written next to the pasted value. Any data in the first keeps the whole entry
# out of clipboard history, out of the cloud clipboard and out of third-party
# managers that honour it; the two DWORDs say the same to Windows itself. What
# the agent pastes, a password included, never reaches Win+V.
_NO_HISTORY_FORMATS = ("ExcludeClipboardContentFromMonitorProcessing",
                       "CanIncludeInClipboardHistory",
                       "CanUploadToCloudClipboard")


class _ClipboardUnavailable(Exception):
    """The value could not be put on the clipboard, so nothing was pasted."""


@contextlib.contextmanager
def _own_clipboard(timeout=0.5):
    """Hold the clipboard open for the block, with a window of ours as its owner.

    OpenClipboard fails outright while another process holds it (an editor
    copying, a clipboard manager reading), so it is retried for `timeout`.
    The hidden window is not decoration: after EmptyClipboard an owner of NULL
    makes every SetClipboardData that follows fail.
    """
    hwnd = _user32.CreateWindowExW(0, "STATIC", None, 0, 0, 0, 0, 0,
                                   None, None, None, None)
    try:
        deadline = time.monotonic() + timeout
        while not _user32.OpenClipboard(hwnd):
            if time.monotonic() >= deadline:
                raise _ClipboardUnavailable("another program is holding the clipboard open")
            time.sleep(0.02)
        try:
            yield
        finally:
            _user32.CloseClipboard()
    finally:
        if hwnd:
            _user32.DestroyWindow(hwnd)


def _read_clipboard_format(fmt):
    """One format's bytes, or None when it holds no plain memory."""
    handle = _user32.GetClipboardData(fmt)
    if not handle:
        return None
    size = _kernel32.GlobalSize(handle)
    if not size:
        return None
    ptr = _kernel32.GlobalLock(handle)
    if not ptr:
        return None
    try:
        return ctypes.string_at(ptr, size)
    finally:
        _kernel32.GlobalUnlock(handle)


def _write_clipboard_format(fmt, data):
    """Put one format on the already open, already emptied clipboard."""
    handle = _kernel32.GlobalAlloc(_GMEM_MOVEABLE, len(data))
    if not handle:
        raise _ClipboardUnavailable("no memory for the clipboard")
    ptr = _kernel32.GlobalLock(handle)
    if not ptr:
        _kernel32.GlobalFree(handle)
        raise _ClipboardUnavailable("the clipboard memory could not be locked")
    ctypes.memmove(ptr, data, len(data))
    _kernel32.GlobalUnlock(handle)
    if not _user32.SetClipboardData(fmt, handle):
        _kernel32.GlobalFree(handle)      # still ours while SetClipboardData failed
        raise _ClipboardUnavailable(f"the clipboard refused format {fmt}")


def _save_clipboard():
    """Every format currently on the clipboard, as raw bytes (it must be open)."""
    saved, fmt = [], 0
    while True:
        fmt = _user32.EnumClipboardFormats(fmt)
        if not fmt:
            break
        if fmt in _HANDLE_FORMATS or 0x0200 <= fmt <= 0x03FF:
            continue
        try:
            data = _read_clipboard_format(fmt)
        except Exception:
            data = None
        if data:
            saved.append((fmt, data))
    return saved


def _restore_clipboard(saved):
    """Best-effort: put every saved format back, in the order it came off."""
    try:
        with _own_clipboard():
            _user32.EmptyClipboard()
            for fmt, data in saved or ():
                try:
                    _write_clipboard_format(fmt, data)
                except Exception:
                    pass
    except Exception:
        pass


def _field_text(element, most):
    """The text a field shows now, by UI Automation, with every line end as
    "\\n": its value, or for a document its text (as many characters as a text
    of `most` can take there). None when it gives none, as a password field:
    then nothing can be seen arriving in it."""
    try:
        try:
            text = element.iface_value.CurrentValue
        except Exception:
            text = element.iface_text.DocumentRange.GetText(most * 2 + 16)
    except Exception:
        return None
    return (text or "").replace("\r\n", "\n").replace("\r", "\n")


# ---------------------------------------------------------------------------
# Agent screen: the left click on the agent's own desktop (see _click_on_agent_screen)
# ---------------------------------------------------------------------------
# No real mouse reaches that desktop: real input only reaches the desktop you
# see. So the click is given straight to the app, the way that kind of app
# takes one. Each way was measured on a hidden desktop before it was written:
#   - a classic control, a web page, an Electron app: the mouse messages a real
#     click ends up as, POSTED to the window at the point;
#   - the title bar's buttons and a classic menu bar: by their meaning (close,
#     maximize, open this menu). The messages of a real press there leave the
#     app waiting for a mouse button that never comes up: it then read nothing
#     more until it was ended;
#   - an item of an open classic menu: the same mouse messages, which a menu
#     reads as a place on the screen;
#   - a WinUI app (Paint, the bars of Notepad): pressed through UI Automation.
#     Its content takes no mouse messages at all, posted or sent.
# Points are the real pixels of the screen, as the scan gives them. For an old
# app that Windows draws larger, Windows itself changes the point of a message
# on its way there (measured), so nothing is converted here.
_dwmapi = ctypes.WinDLL("dwmapi")
_AGENT_SCREEN_DESKTOP = "AutoCuaAgent"    # the second desktop's name (DESKTOP in agent_screen/windows/Win_CUA.rs)

_WM_CANCELMODE, _WM_MOUSEACTIVATE, _WM_NCHITTEST, _WM_NCLBUTTONDBLCLK = 0x001F, 0x0021, 0x0084, 0x00A3
_WM_KEYDOWN, _WM_KEYUP, _WM_SYSCOMMAND, _MN_GETHMENU, _WM_GETTITLEBARINFOEX = 0x0100, 0x0101, 0x0112, 0x01E1, 0x033F
_WM_MOUSEMOVE, _WM_LBUTTONDOWN, _WM_LBUTTONUP, _WM_LBUTTONDBLCLK = 0x0200, 0x0201, 0x0202, 0x0203
_WM_RBUTTONDOWN, _WM_RBUTTONUP, _WM_CONTEXTMENU = 0x0204, 0x0205, 0x007B
_WM_CLOSE, _WM_CHAR, _WM_SYSKEYDOWN, _WM_SYSKEYUP = 0x0010, 0x0102, 0x0104, 0x0105
_SC_MINIMIZE, _SC_MAXIMIZE, _SC_CLOSE, _SC_KEYMENU, _SC_RESTORE = 0xF020, 0xF030, 0xF060, 0xF100, 0xF120
# The parts of a window, as its own answer to "what of you is at this point?" (WM_NCHITTEST) names them.
_SEE_THROUGH, _CLIENT, _CAPTION, _SYSTEM_MENU, _MENU_BAR, _H_SCROLL, _V_SCROLL = -1, 1, 2, 3, 5, 6, 7
_MINIMIZE, _MAXIMIZE, _CLOSE, _HELP = 8, 9, 20, 21
_EX_TOPMOST, _EX_TRANSPARENT, _EX_LAYERED, _EX_NOACTIVATE = 0x8, 0x20, 0x80000, 0x08000000
_MENU_CLASS = "#32768"          # the class of the window an open classic menu is
_IN_MENU = 0x4                  # set in a thread's state while one of its menus is open


class _GuiThreadInfo(ctypes.Structure):
    """GUITHREADINFO: where a thread's windows have the focus, the mouse or an open menu."""
    _fields_ = [("cbSize", wintypes.DWORD), ("flags", wintypes.DWORD), ("hwndActive", wintypes.HWND),
                ("hwndFocus", wintypes.HWND), ("hwndCapture", wintypes.HWND), ("hwndMenuOwner", wintypes.HWND),
                ("hwndMoveSize", wintypes.HWND), ("hwndCaret", wintypes.HWND), ("rcCaret", wintypes.RECT)]


class _TitleBarInfo(ctypes.Structure):
    """TITLEBARINFOEX: the state and the place of a title bar, a spare, and its Minimize, Maximize, Help and
    Close buttons."""
    _fields_ = [("cbSize", wintypes.DWORD), ("rcTitleBar", wintypes.RECT), ("rgstate", wintypes.DWORD * 6),
                ("rgrect", wintypes.RECT * 6)]


class _ComboInfo(ctypes.Structure):
    """COMBOBOXINFO: the parts of a combo box. hwndList is its drop-down list."""
    _fields_ = [("cbSize", wintypes.DWORD), ("rcItem", wintypes.RECT), ("rcButton", wintypes.RECT),
                ("stateButton", wintypes.DWORD), ("hwndCombo", wintypes.HWND), ("hwndItem", wintypes.HWND),
                ("hwndList", wintypes.HWND)]


_HWND, _HANDLE, _BOOL, _UINT, _INT = wintypes.HWND, ctypes.c_void_p, wintypes.BOOL, wintypes.UINT, ctypes.c_int
for _name, _gives, _takes in (
        ("OpenDesktopW", _HANDLE, (wintypes.LPCWSTR, wintypes.DWORD, _BOOL, wintypes.DWORD)),
        ("SetThreadDesktop", _BOOL, (_HANDLE,)),
        ("CloseDesktop", _BOOL, (_HANDLE,)),
        ("SetThreadDpiAwarenessContext", _HANDLE, (_HANDLE,)),
        ("GetTopWindow", _HWND, (_HWND,)),
        ("GetWindow", _HWND, (_HWND, _UINT)),
        ("GetAncestor", _HWND, (_HWND, _UINT)),
        ("SetActiveWindow", _HWND, (_HWND,)),
        ("IsWindow", _BOOL, (_HWND,)),
        ("IsWindowVisible", _BOOL, (_HWND,)),
        ("IsWindowEnabled", _BOOL, (_HWND,)),
        ("IsIconic", _BOOL, (_HWND,)),
        ("IsZoomed", _BOOL, (_HWND,)),
        ("GetWindowRect", _BOOL, (_HWND, ctypes.POINTER(wintypes.RECT))),
        ("GetClientRect", _BOOL, (_HWND, ctypes.POINTER(wintypes.RECT))),
        ("ScreenToClient", _BOOL, (_HWND, ctypes.POINTER(wintypes.POINT))),
        ("GetClassNameW", _INT, (_HWND, wintypes.LPWSTR, _INT)),
        ("GetWindowTextW", _INT, (_HWND, wintypes.LPWSTR, _INT)),
        ("GetWindowLongPtrW", ctypes.c_ssize_t, (_HWND, _INT)),
        ("SetWindowLongPtrW", ctypes.c_ssize_t, (_HWND, _INT, ctypes.c_ssize_t)),
        ("GetClassLongPtrW", ctypes.c_size_t, (_HWND, _INT)),
        ("GetLayeredWindowAttributes", _BOOL, (_HWND, _HANDLE, ctypes.POINTER(ctypes.c_ubyte),
                                               ctypes.POINTER(wintypes.DWORD))),
        ("SendMessageTimeoutW", ctypes.c_ssize_t, (_HWND, _UINT, wintypes.WPARAM, wintypes.LPARAM, _UINT, _UINT,
                                                   ctypes.POINTER(ctypes.c_size_t))),
        ("PostMessageW", _BOOL, (_HWND, _UINT, wintypes.WPARAM, wintypes.LPARAM)),
        ("GetWindowThreadProcessId", wintypes.DWORD, (_HWND, ctypes.POINTER(wintypes.DWORD))),
        ("GetGUIThreadInfo", _BOOL, (wintypes.DWORD, ctypes.POINTER(_GuiThreadInfo))),
        ("AttachThreadInput", _BOOL, (wintypes.DWORD, wintypes.DWORD, _BOOL)),
        ("SetWindowPos", _BOOL, (_HWND, _HWND, _INT, _INT, _INT, _INT, _UINT)),
        ("GetMenu", _HANDLE, (_HWND,)),
        ("GetSubMenu", _HANDLE, (_HANDLE, _INT)),
        ("GetMenuState", _UINT, (_HANDLE, _UINT, _UINT)),
        ("MenuItemFromPoint", _INT, (_HWND, _HANDLE, wintypes.POINT)),
        ("GetComboBoxInfo", _BOOL, (_HWND, ctypes.POINTER(_ComboInfo))),
        ("MapVirtualKeyW", _UINT, (_UINT, _UINT)),
        ("FindWindowExW", _HWND, (_HWND, _HWND, wintypes.LPCWSTR, wintypes.LPCWSTR)),
        ("VkKeyScanW", ctypes.c_short, (wintypes.WCHAR,)),
        ("GetKeyboardState", _BOOL, (ctypes.c_void_p,)),
        ("SetKeyboardState", _BOOL, (ctypes.c_void_p,)),
):
    _function = getattr(_user32, _name)
    _function.restype, _function.argtypes = _gives, list(_takes)
_dwmapi.DwmGetWindowAttribute.argtypes = [_HWND, wintypes.DWORD, _HANDLE, wintypes.DWORD]
_kernel32.GetCurrentThreadId.restype = wintypes.DWORD


class _NotDone(Exception):
    """What a tool was asked to do on the second desktop was not done (a click, typed text, a key). The words
    say why, for the model."""


def _on_second_desktop(work, limit=30, parked=False):
    """Run work() on a thread of its own that has joined the agent's desktop, and give back what it gives. A
    window takes messages only from a thread of its own desktop, and the app's own threads are on yours.
    The tools of the Agent screen do their work there this way: the clicks and typed text (this file), the keys
    (hotkey/service.py) and the scan (AgentScreenScanner in windows/tree/element.py). With `parked`, the
    thread stays on the user's desktop: a Store app kept off the user's screen has its window there (the
    parked apps of agent_screen/windows/service.py), and is worked in from there, in the same way."""
    desk = None if parked else _user32.OpenDesktopW(_AGENT_SCREEN_DESKTOP, 0, False, 0x10000000)
    if not desk and not parked:
        raise _NotDone("the second desktop is not there")
    out = {}

    def run():
        try:
            _user32.SetThreadDpiAwarenessContext(ctypes.c_void_p(-4))    # counts in real pixels, as the scan does
            if desk and not _user32.SetThreadDesktop(desk):
                raise _NotDone("the second desktop could not be joined: " + ctypes.FormatError(ctypes.get_last_error()))
            out["value"] = work()
        except BaseException as e:
            out["error"] = e

    thread = threading.Thread(target=run, name="autocua-sb", daemon=True)
    thread.start()
    thread.join(limit)
    if thread.is_alive():
        thread.gave_up = True                       # what it has not clicked yet, it must not click later
        raise _NotDone("the app there did not answer in time")           # the thread keeps the desktop's handle
    # Windows closes the handle only once the thread is really gone, which is a moment after join() on
    # a Python before 3.13: so it is tried again for that moment.
    if desk:
        _agent_screen_wait(0.2, lambda: _user32.CloseDesktop(desk))
    if "error" in out:
        raise out["error"]
    return out.get("value")


def _agent_screen_ask(hwnd, message, wparam=0, lparam=0, wait=1000):
    """A question SENT to a window, and its answer. None when it gives none in time: its app is busy, or the
    window has gone."""
    answer = ctypes.c_size_t()
    if not _user32.SendMessageTimeoutW(hwnd, message, wparam, lparam, 0x0002, wait, ctypes.byref(answer)):
        return None
    return ctypes.c_ssize_t(answer.value).value


def _agent_screen_still_wanted():
    """An error when the tool has stopped waiting for this click, because the app held it up for too long
    (_on_second_desktop). The model was told the click was not made, so it must not be made late."""
    if getattr(threading.current_thread(), "gave_up", False):
        raise _NotDone("this click was given up")


def _agent_screen_post(hwnd, message, wparam=0, lparam=0):
    """One message POSTED to a window: it waits in the app's line with the rest, and the call is back at
    once. A click is never SENT: a sent "button up" came back only 1.5 s later on a button that opens a
    dialog (measured)."""
    if message not in (_WM_LBUTTONUP, _WM_RBUTTONUP, _WM_KEYUP):    # a press that went always gets its "up"
        _agent_screen_still_wanted()
    if not _user32.PostMessageW(hwnd, message, wparam, lparam):
        raise _NotDone("Windows did not let the click through to the app: " + ctypes.FormatError(ctypes.get_last_error()))


def _agent_screen_wait(seconds, met):
    """Wait until met() says yes, looking every few milliseconds. False when it has not in time."""
    end = time.monotonic() + seconds
    while not met():
        if time.monotonic() >= end:
            return False
        time.sleep(0.005)
    return True


def _agent_screen_word(x, y):
    """A point as the one number a mouse message carries it in."""
    return ((y & 0xFFFF) << 16) | (x & 0xFFFF)


def _agent_screen_text(read, hwnd):
    text = ctypes.create_unicode_buffer(256)
    read(hwnd, text, 256)
    return text.value


def _agent_screen_class(hwnd):
    return _agent_screen_text(_user32.GetClassNameW, hwnd)


def _agent_screen_title(hwnd):
    """A window's title, in quotes, for an answer."""
    return "'" + _agent_screen_text(_user32.GetWindowTextW, hwnd) + "'"


def _agent_screen_name(hwnd):
    """What a control is called in an answer: its own text, or its kind when it has none."""
    text = _agent_screen_text(_user32.GetWindowTextW, hwnd).replace("&", "").strip()
    return f"'{text}'" if text else f"the '{_agent_screen_class(hwnd)}' there"


def _agent_screen_style(hwnd):
    return _user32.GetWindowLongPtrW(hwnd, -20)     # its extended style


def _agent_screen_thread(hwnd):
    return _user32.GetWindowThreadProcessId(hwnd, None)


def _agent_screen_holds(hwnd, x, y, inside=False):
    """Whether a window holds a point of the screen: in its whole box, or only in its own inside (its client
    area)."""
    box, at = wintypes.RECT(), wintypes.POINT(x, y)
    if inside:
        if not (_user32.ScreenToClient(hwnd, ctypes.byref(at)) and _user32.GetClientRect(hwnd, ctypes.byref(box))):
            return False
    elif not _user32.GetWindowRect(hwnd, ctypes.byref(box)):
        return False
    return box.left <= at.x < box.right and box.top <= at.y < box.bottom


def _agent_screen_click_through(hwnd):
    """A window a click goes straight through, to what lies under it: Chromium lays one over its whole page."""
    style = _agent_screen_style(hwnd)
    return bool(style & _EX_LAYERED and style & _EX_TRANSPARENT)


def _agent_screen_windows():
    """The top-level windows of this thread's desktop that are on show, the one in front first, as the
    Agent screen's picture counts them (is_shown in agent_screen/windows/Win_CUA.rs): visible, not minimized, not
    hidden by Windows itself, not fully clear, of some size, and no empty taskbar. The Windows 11 taskbar
    draws with XAML, which runs on the main desktop only: on the second its window is there, but black."""
    found, hwnd = [], _user32.GetTopWindow(None)
    for _ in range(5000):
        if not hwnd:
            break
        cloaked, alpha, flags, box = wintypes.DWORD(), ctypes.c_ubyte(), wintypes.DWORD(), wintypes.RECT()
        hidden = _dwmapi.DwmGetWindowAttribute(hwnd, 14, ctypes.byref(cloaked), 4) == 0 and cloaked.value
        clear = (_agent_screen_style(hwnd) & _EX_LAYERED
                 and _user32.GetLayeredWindowAttributes(hwnd, None, ctypes.byref(alpha), ctypes.byref(flags))
                 and flags.value & 2 and alpha.value == 0)
        empty = (_agent_screen_class(hwnd) in ("Shell_TrayWnd", "Shell_SecondaryTrayWnd") and not _user32.FindWindowExW(
            hwnd, None, "Windows.UI.Composition.DesktopWindowContentBridge", None))
        sized = _user32.GetWindowRect(hwnd, ctypes.byref(box)) and box.right > box.left and box.bottom > box.top
        if (_user32.IsWindowVisible(hwnd) and not _user32.IsIconic(hwnd) and not hidden and not clear
                and not empty and sized):
            found.append(hwnd)
        hwnd = _user32.GetWindow(hwnd, 2)           # the next one down
    return found


def _agent_screen_answers(hwnd):
    """Whether a window's app answers. One that is busy for a moment is waited for, up to 3 seconds: an app
    just opened by the call before is often still loading. A click posted to a hung app is not lost: it
    acted 30 s later, when the app woke (measured). So a hung app gets no click."""
    end = time.monotonic() + 3.0
    while _agent_screen_ask(hwnd, 0, wait=200) is None:       # message 0 asks for nothing
        if not _user32.IsWindow(hwnd) or time.monotonic() >= end:
            return False
        time.sleep(0.05)
    return True


def _agent_screen_frame(hwnd):
    """A window's frame as it is drawn, without the resize borders nobody sees: [left, top, right, bottom]."""
    box = wintypes.RECT()
    if _dwmapi.DwmGetWindowAttribute(hwnd, 9, ctypes.byref(box), ctypes.sizeof(box)) != 0:
        _user32.GetWindowRect(hwnd, ctypes.byref(box))
    return [box.left, box.top, box.right, box.bottom]


def _agent_screen_is_app_window(hwnd):
    """An app's own window: titled and at least 100 by 100, and not the desktop or a taskbar. Explorer's own
    windows come up on a new desktop too: those are not."""
    left, top, right, bottom = _agent_screen_frame(hwnd)
    return bool(_agent_screen_text(_user32.GetWindowTextW, hwnd).strip() and right - left >= 100 and bottom - top >= 100
                and _agent_screen_class(hwnd) not in ("Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"))


def _agent_screen_key_target():
    """Where typed text and keys go: the app window in front on the second desktop, and in it the window
    that has the keyboard focus (the text area with the cursor), or the app's window when it names none.
    Gives (the app's window, the window to send to)."""
    top = next((hwnd for hwnd in _agent_screen_windows() if _agent_screen_is_app_window(hwnd)), None)
    if top is None:
        raise _NotDone("no app is open on the Agent screen to type in: open one first")
    if not _agent_screen_answers(top):
        raise _NotDone(f"{_agent_screen_title(top)} does not answer")
    info = _agent_screen_gui(_agent_screen_thread(top))
    return top, (info.hwndFocus if info is not None and info.hwndFocus else top)


def _agent_screen_read_out(hwnd, gap, turns):
    """Time for an app to read what was POSTED to it: its thread comes round to its messages `turns` times,
    `gap` seconds apart. A busy app is waited for, up to 3 seconds. False when it had not had its turns by
    then: what was posted may still be unread. A window that has gone has read it (a key that closes it)."""
    end, had = time.monotonic() + 3.0, 0
    while had < turns:
        if not _user32.IsWindow(hwnd):
            return True
        if time.monotonic() >= end:
            return False
        time.sleep(gap)
        if _agent_screen_ask(hwnd, 0, wait=200) is not None:
            had += 1
    return True


def _agent_screen_key_word(key, extended=False, alt=False, up=False):
    """The last word of a key message: one press, the key's place on the keyboard, and the marks for an
    extended key (the arrows, Home, Delete and so on), for Alt held, and for the key going up."""
    word = 1 | (_user32.MapVirtualKeyW(key, 0) & 0xFF) << 16
    return word | (1 << 24 if extended else 0) | (1 << 29 if alt else 0) | (3 << 30 if up else 0)


def _agent_screen_type(text):
    """typewrite on the second desktop: `text` typed into the app in front, where its cursor is. Gives the
    app's title. How each part goes was measured on 2026-11-27 (Notepad, a classic edit box, a classic form):
      - A letter is the character message a keyboard's typing ends up as, SENT: the app has taken it before
        the next goes. Posted all at once (the first way), the tool was back while the app still read the
        text: 300 characters and a "ctrl+s" in the same turn came out scrambled and unsaved in Notepad.
      - A line end or a Tab is the key's own press, POSTED, so the app makes of it what it makes of a real
        press: a new line, the next field of a form, its OK button. Then the app gets a moment to read it,
        and the rest goes where the cursor is by then. Sent like a letter, a classic form did not move to
        its next field; posted with no wait, the line end landed after the letters that follow it.
      - A control character is dropped: a keyboard makes one only from Ctrl and a letter, and an edit box
        reads it as that shortcut (0x16 is Ctrl+V: it would paste the user's clipboard there)."""
    top, focus = _agent_screen_key_target()
    units = [unit for unit in memoryview(text.replace("\r\n", "\n").replace("\n", "\r").encode("utf-16-le")).cast("H")
             if (unit >= 0x20 and unit != 0x7F) or unit in (0x0D, 0x09)]
    for at, unit in enumerate(units):
        a_key = unit in (0x0D, 0x09)
        if a_key:
            pressed = _user32.PostMessageW(focus, _WM_KEYDOWN, unit, _agent_screen_key_word(unit))
            _user32.PostMessageW(focus, _WM_KEYUP, unit, _agent_screen_key_word(unit, up=True))
            taken = bool(pressed) and _agent_screen_read_out(focus, 0.01, 3)   # not read in time: the letters after it would come first
        else:
            taken = _agent_screen_ask(focus, _WM_CHAR, unit, 1, wait=3000) is not None
        typed = at + taken
        if taken and typed == len(units):
            break
        if taken and a_key:
            try:
                top, focus = _agent_screen_key_target()       # the press may have moved the cursor, or closed its window
            except _NotDone as e:
                raise _NotDone(f"{e}: {typed} of {len(units)} characters were typed") from None
        elif not taken or not _user32.IsWindow(focus):
            why = ("the place it was typed in has closed" if not _user32.IsWindow(focus)
                   else "the app stopped taking the text")
            raise _NotDone(f"{why}: {typed} of {len(units)} characters were typed")
    return _agent_screen_title(top)


def _agent_screen_is_winui(hwnd):
    """A window of WinUI content: what is drawn in it takes no mouse messages, and it is drawn over the plain
    windows beside it."""
    kind = _agent_screen_class(hwnd)
    return kind.startswith("Microsoft.UI.Content.") or kind == "Windows.UI.Composition.DesktopWindowContentBridge"


def _agent_screen_window_at(hwnd, x, y, greyed, depth=0):
    """The window inside `hwnd` that takes a click at a point, and the part of it there, found the way
    Windows finds it for a real click: the windows inside come first, the one on top first; one that is
    greyed out is passed by (and noted in `greyed`), and so is one that says "not me, what is under me" (a
    group box does, for the boxes it frames). None when `hwnd` itself says that.

    A plainer walk took the group box for every control inside one (24 of 47 places on Remote Desktop
    Connection, measured), and a click on a group box does nothing."""
    if depth < 64 and _agent_screen_holds(hwnd, x, y, inside=True):      # a window shows the windows inside it only in its own inside
        children, child = [], _user32.GetWindow(hwnd, 5)       # its first child: the one on top
        for _ in range(5000):
            if not child:
                break
            children.append(child)
            child = _user32.GetWindow(child, 2)
        # WinUI content is drawn over the plain windows beside it, whatever their order: Notepad's find bar is
        # a WinUI window that comes after its text area's window, and is shown over it (measured). So the
        # WinUI ones come first.
        for child in sorted(children, key=lambda child: not _agent_screen_is_winui(child)):
            if _user32.IsWindowVisible(child) and _agent_screen_holds(child, x, y) and not _agent_screen_click_through(child):
                if not _user32.IsWindowEnabled(child):
                    greyed.append(child)
                else:
                    found = _agent_screen_window_at(child, x, y, greyed, depth + 1)
                    if found:
                        return found
    part = _agent_screen_ask(hwnd, _WM_NCHITTEST, 0, _agent_screen_word(x, y))
    if part is None:
        raise _NotDone(f"{_agent_screen_name(hwnd)} does not answer")
    part = ctypes.c_int(part).value
    return None if part == _SEE_THROUGH else (hwnd, part)


def _agent_screen_is_inside(inner, outer):
    """Whether window `inner` lies inside window `outer`, at any depth."""
    hwnd = inner
    for _ in range(64):
        hwnd = _user32.GetAncestor(hwnd, 1)         # its parent
        if not hwnd or hwnd == outer:
            break
    return hwnd == outer


def _agent_screen_gui(thread):
    """Where a thread's windows have the focus, the mouse or an open menu. None for a thread with no windows."""
    info = _GuiThreadInfo(cbSize=ctypes.sizeof(_GuiThreadInfo))
    return info if thread and _user32.GetGUIThreadInfo(thread, ctypes.byref(info)) else None


def _agent_screen_in_menu(thread):
    info = _agent_screen_gui(thread)
    return bool(info is not None and info.flags & _IN_MENU)


def _agent_screen_menu_open():
    """Whether a classic menu is open on the second desktop."""
    return any(_agent_screen_class(hwnd) == _MENU_CLASS for hwnd in _agent_screen_windows())


def _agent_screen_is_list_of(drop_down, combo):
    """Whether `drop_down` is the drop-down list of the combo box `combo`."""
    info = _ComboInfo(cbSize=ctypes.sizeof(_ComboInfo))
    return bool(_user32.GetComboBoxInfo(combo, ctypes.byref(info))) and info.hwndList == drop_down


def _agent_screen_close_pop_ups(target):
    """Close what a click beside it closes: every open classic menu, and an open drop-down list. It must be
    done before the click.
      - An app with a menu open reads the point of ANY mouse message as a place on the screen: a click meant
        for a button ran the menu item that lay at those numbers (measured).
      - An open drop-down list holds the mouse of its app: a real click anywhere goes to the list first, and
        it closes. Here the click goes straight to its window, so the list is told what Windows tells it when
        its app loses the mouse (it closed in 2 ms, measured). Left open, its app ignored "maximize" and its
        own menu bar (measured). The list stays for a click in it, and for one on its own combo box, which
        closes it itself.
    Gives the window the click's mouse messages go to: `target`, or the window that holds the mouse for it
    (see below)."""
    takes = target
    for thread in sorted({_agent_screen_thread(hwnd) for hwnd in _agent_screen_windows()} | {_agent_screen_thread(target)}):
        info = _agent_screen_gui(thread)
        if info is None:
            continue
        held = info.hwndCapture
        if info.flags & _IN_MENU:
            owner = info.hwndMenuOwner or info.hwndActive
            _agent_screen_ask(owner, _WM_CANCELMODE)          # answered in about 1 ms, and the menu is gone (measured)
            if not _agent_screen_wait(0.5, lambda: not _agent_screen_in_menu(thread)):
                raise _NotDone(f"a menu is open in {_agent_screen_title(owner)} and did not close: nothing was clicked")
        elif held and held != target and not _agent_screen_is_inside(target, held) and not _agent_screen_is_list_of(held, target):
            if thread == _agent_screen_thread(target) and _agent_screen_style(_user32.GetAncestor(target, 2)) & _EX_NOACTIVATE:
                # The click is in a pop-up of an app that holds the mouse in another of its windows: a WPF
                # app does while a list or a menu of it is open. It reads the click in that window, where
                # Windows gives it a real one. Posted to the list's own window, the item was picked and
                # the list stayed open; told "you lost the mouse" first, the list closed with nothing
                # picked (both measured on PowerShell ISE).
                takes = held
            else:
                _agent_screen_ask(held, _WM_CANCELMODE)
                _agent_screen_wait(0.3, lambda: getattr(_agent_screen_gui(thread), "hwndCapture", None) != held)
    return takes


def _agent_screen_bring_forward(top):
    """What a click does to the window it lands in, before the app reads it: that window becomes the one its
    app works in, and it comes in front of the others, with the window that owns it.

    On a desktop nobody sees, Windows has no window "in front" to hand that to, and the usual calls change
    nothing there (SetForegroundWindow, BringWindowToTop, SetWindowPos to the top: all measured). What does
    work: the window is made "always on top" and plain again, which leaves it in front of the plain windows.
    The app is not waited for (a hung one held the same call without that flag for 22 s, measured). The
    next picture shows the window on top, and typed text goes to it: typewrite and hotkey take the app
    window in front."""
    if _agent_screen_style(top) & _EX_NOACTIVATE:
        return                                      # a drop-down list, a tool tip: a click brings none of those forward
    # An app with several windows works in one of them at a time.
    me, theirs = _kernel32.GetCurrentThreadId(), _agent_screen_thread(top)
    info = _agent_screen_gui(theirs)
    if info is not None and info.hwndActive != top and _user32.AttachThreadInput(me, theirs, True):
        _user32.SetActiveWindow(top)                # this waits for the app, with no limit of its own
        _user32.AttachThreadInput(me, theirs, False)
        _agent_screen_still_wanted()

    def plain(hwnd):
        return not _agent_screen_style(hwnd) & _EX_TOPMOST

    if not plain(top) or next((hwnd for hwnd in _agent_screen_windows() if plain(hwnd)), None) == top:
        return                                      # it is in front already
    owner = _user32.GetAncestor(top, 3)             # the window that owns it, at the root
    keep = 0x0001 | 0x0002 | 0x0010 | 0x4000        # its size, its place, not active, do not wait for its app
    for hwnd in (owner, top):
        if hwnd and plain(hwnd) and (hwnd == top or owner != top):
            _user32.SetWindowPos(hwnd, ctypes.c_void_p(-1), 0, 0, 0, 0, keep)       # always on top
            _user32.SetWindowPos(hwnd, ctypes.c_void_p(-2), 0, 0, 0, 0, keep)       # plain again


def _agent_screen_post_click(target, x, y, clicks, right=False, hold=None):
    """The mouse messages of one, two or three left clicks at a point, POSTED to the window that takes
    them, all at once: the pointer comes there, and for each click the button goes down and up. The second
    press of a double click is the "double click" message for a window that asks for those, as Windows
    makes it from a real one: two plain clicks never became a double click on a classic control, and a
    "double click" alone is a single click to Chromium (both measured).
    A right click is the right button down and up. On its "up" the app (or Windows for it) asks the window
    for its menu, as after a real one. With `hold`, a list (ground_drag), the left button goes down and
    stays down, and the list gets the window that took the press: the drag's moves and its "up" go there
    (_agent_screen_drag)."""
    at = wintypes.POINT(x, y)
    _user32.ScreenToClient(target, ctypes.byref(at))            # counted from the corner of the window's inside
    word = _agent_screen_word(at.x, at.y)
    doubles = _user32.GetClassLongPtrW(target, -26) & 0x0008    # its class asks for "double click" messages
    _agent_screen_post(target, _WM_MOUSEMOVE, 0, word)
    if hold is not None:
        _agent_screen_post(target, _WM_LBUTTONDOWN, 1, word)
        hold.append(target)
        return
    if right:
        _agent_screen_post(target, _WM_RBUTTONDOWN, 2, word)  # 2: the right button is down
        _agent_screen_post(target, _WM_RBUTTONUP, 0, word)
        return
    for click in range(1, clicks + 1):
        _agent_screen_post(target, _WM_LBUTTONDBLCLK if click == 2 and doubles else _WM_LBUTTONDOWN, 1, word)
        _agent_screen_post(target, _WM_LBUTTONUP, 0, word)    # always with its "up": a press alone leaves the button held down


def _agent_screen_title_bar(hwnd):
    """A window's title bar as Windows draws it: the state and the place of its buttons, in the real pixels
    of the screen (for an old app that Windows draws larger too, measured). None for a window that tells
    none."""
    info = _TitleBarInfo(cbSize=ctypes.sizeof(_TitleBarInfo))
    if _agent_screen_ask(hwnd, _WM_GETTITLEBARINFOEX, 0, ctypes.addressof(info)) is None:
        return None
    return info if info.rcTitleBar.right > info.rcTitleBar.left else None


def _agent_screen_title_bar_part(top, x, y, said):
    """The part of a window's title bar at a point, by where its buttons are DRAWN. On a desktop nobody
    sees, the window's own answer puts the three buttons at other places than the picture and the scan show
    them: narrower and further right (measured: the middle of the drawn Maximize was "the title bar", and
    the middle of a maximized window's Restore was "Minimize"). An app that draws a title bar of its own
    inside its window (a browser, a WinUI app) is taken at its word."""
    if said not in (_CAPTION, _MINIMIZE, _MAXIMIZE, _CLOSE, _HELP) or _agent_screen_holds(top, x, y, inside=True):
        return said
    bar = _agent_screen_title_bar(top)
    if bar is None:
        return said
    for button, part in ((2, _MINIMIZE), (3, _MAXIMIZE), (4, _HELP), (5, _CLOSE)):
        place = bar.rgrect[button]
        if not bar.rgstate[button] & 0x8000 and place.left <= x < place.right and place.top <= y < place.bottom:
            return part                             # 0x8000: the bar has no such button
    return _CAPTION


def _agent_screen_button_usable(hwnd, which, name):
    """An error when a title bar button is greyed out. The window itself still says "my Maximize button" at
    a greyed one's place, and the order to maximize is followed where a click is not (Character Map,
    measured)."""
    bar = _agent_screen_title_bar(hwnd)
    if bar is not None and bar.rgstate[which] & 0x1:
        raise _NotDone(f"the {name} button of {_agent_screen_title(hwnd)} is greyed out: it cannot be clicked now")


def _agent_screen_post_key(hwnd, key, extended=False):
    """One key pressed and let go, POSTED to a window: an open menu reads it."""
    word = 1 | (_user32.MapVirtualKeyW(key, 0) & 0xFF) << 16 | (1 << 24 if extended else 0)
    _agent_screen_post(hwnd, _WM_KEYDOWN, key, word)
    _agent_screen_post(hwnd, _WM_KEYUP, key, word | 0xC0000000)


def _agent_screen_open_bar_item(top, x, y):
    """A click on an item of a classic menu bar: its menu is opened by its place in the bar. The window is
    told "the menu key was pressed", which lights the bar's first item; Right goes on to the item, and Down
    opens it (Enter runs one that has no menu under it). A posted press on the bar itself opens nothing
    (measured), and so does the order "the mouse opens the menu"."""
    title, bar = _agent_screen_title(top), _user32.GetMenu(top)
    index = _user32.MenuItemFromPoint(top, bar, wintypes.POINT(x, y)) if bar else -1
    if index < 0:
        raise _NotDone(f"there is no menu at that place of {title}'s menu bar")
    state = _user32.GetMenuState(bar, index, 0x0400)            # by its place in the bar
    if state != 0xFFFFFFFF and state & 0x3:
        raise _NotDone(f"that menu of {title} is greyed out: it cannot be clicked now")
    thread = _agent_screen_thread(top)
    _agent_screen_post(top, _WM_SYSCOMMAND, _SC_KEYMENU, 0)   # posted: sent, it comes back only when the menu has closed (measured)
    if not _agent_screen_wait(1.0, lambda: _agent_screen_in_menu(thread)):
        raise _NotDone(f"the menu bar of {title} did not take the click")
    for _ in range(index):
        _agent_screen_post_key(top, 0x27, True)               # Right
    if not _user32.GetSubMenu(bar, index):
        _agent_screen_post_key(top, 0x0D)                     # Enter: the item itself is the command
        return "chose the menu bar's item"
    _agent_screen_post_key(top, 0x28, True)                   # Down
    if not _agent_screen_wait(1.0, _agent_screen_menu_open):
        raise _NotDone(f"the menu of {title} did not open")
    return "opened the menu"


def _agent_screen_click_menu_item(menu, x, y):
    """A click on an item of an open classic menu: the button down and up, POSTED to the menu's window with
    the point as a place on the SCREEN. A menu reads it that way: with the point counted from the menu's own
    corner it closed and ran nothing (measured). The menu does the rest itself: it runs the item, or opens
    the menu under it. A greyed-out item is told in words: a click on one leaves the menu open and does
    nothing."""
    items = _agent_screen_ask(menu, _MN_GETHMENU)
    if items is None:                               # its app is busy: a click posted now would act when it wakes
        raise _NotDone("the menu does not answer: nothing was clicked")
    if items:
        # With the menu's own window named, the point is read right for an old app that Windows draws
        # larger too. Without it, a click on such a menu's first item was taken for its third (measured).
        index = _user32.MenuItemFromPoint(menu, items, wintypes.POINT(x, y))
        state = _user32.GetMenuState(items, index, 0x0400) if index >= 0 else 0xFFFFFFFF
        if state != 0xFFFFFFFF and state & 0x3:
            raise _NotDone("that menu item is greyed out: it cannot be clicked now")
    _agent_screen_post(menu, _WM_LBUTTONDOWN, 1, _agent_screen_word(x, y))
    _agent_screen_post(menu, _WM_LBUTTONUP, 0, _agent_screen_word(x, y))
    return "clicked the menu item"


def _agent_screen_press_at(top, x, y, right=False, within=None, twice=False, focus=True):
    """A click on WinUI content: the element at the point is pressed through UI Automation, or the first one
    around it that can be (the point is often on the picture inside a button, or on the words inside a menu
    item: neither can be pressed itself). What a click does to it is done by its meaning: it is pressed,
    switched, selected, opened or closed, or the cursor is put in it. With `twice` (a double click on an
    item of Explorer's navigation pane), an item that is selected is opened or closed too.

    Before it presses anything, UI Automation waits for the app's window to come in front, which never
    happens on a desktop nobody sees: every press took 2.0 s (measured, 20 of 20 on Paint and Notepad).
    With the window marked "do not make me the active one" for the time of the press, it took 3 to 19 ms.
    Only that one mark is set, and taken off again.
    A right click asks the element for its menu (UI Automation's ShowContextMenu): the app shows the menu a
    right click there shows.
    Without `focus` (a Store app kept off the user's screen: putting the cursor somewhere takes the user's
    keyboard for a moment there), the cursor is put for real only in a text box, where typing needs it."""
    import comtypes
    import comtypes.client
    api = comtypes.client.GetModule("UIAutomationCore.dll")

    def pattern(element, number, kind):
        found = element.GetCurrentPattern(number)
        return found.QueryInterface(kind) if found else None

    def press(element):
        if right:
            element.QueryInterface(api.IUIAutomationElement3).ShowContextMenu()
            return "opened its menu"
        invoke = pattern(element, 10000, api.IUIAutomationInvokePattern)
        if invoke:
            invoke.Invoke()
            return "pressed"
        toggle = pattern(element, 10015, api.IUIAutomationTogglePattern)
        if toggle:
            toggle.Toggle()
            return "switched"
        item = pattern(element, 10010, api.IUIAutomationSelectionItemPattern)
        if item:
            item.Select()
            part = pattern(element, 10005, api.IUIAutomationExpandCollapsePattern) if twice else None
            state = part.CurrentExpandCollapseState if part else 3
            if state == 0:
                part.Expand()
                return "selected and opened"
            if state in (1, 2):
                part.Collapse()
                return "selected and closed"
            return "selected"
        part = pattern(element, 10005, api.IUIAutomationExpandCollapsePattern)
        state = part.CurrentExpandCollapseState if part else 3          # 3: nothing under it to open
        if state == 0:
            part.Expand()
            return "opened"
        if state in (1, 2):
            part.Collapse()
            return "closed"
        if element.CurrentIsKeyboardFocusable:
            if focus or element.CurrentControlType in (50004, 50030):       # an Edit, a Document
                element.SetFocus()
            return "put the cursor there"
        return None

    def work():
        uia = comtypes.CoCreateInstance(api.CUIAutomation._reg_clsid_, interface=api.IUIAutomation,
                                        clsctx=comtypes.CLSCTX_INPROC_SERVER)
        element, walker = uia.ElementFromPoint(api.tagPOINT(x, y)), uia.ControlViewWalker
        native = element.CurrentNativeWindowHandle if element else None
        if within and native and native != within and not _agent_screen_is_inside(native, within):
            # UI Automation looks by the order of the windows, not by what is drawn over what: at a point of
            # Notepad's find box it gave the text area under it (measured). The element is then looked for in
            # the WinUI window the click is in (`within`): the last one there that holds the point, the
            # innermost.
            cache = uia.CreateCacheRequest()
            for read_too in (30001, 30022):         # box, off screen
                cache.AddProperty(read_too)
            found = uia.ElementFromHandle(within).FindAllBuildCache(4, uia.CreateTrueCondition(), cache)
            for i in range(found.Length if found else 0):
                inner = found.GetElement(i)
                box = inner.CachedBoundingRectangle
                if not inner.CachedIsOffscreen and box.left <= x < box.right and box.top <= y < box.bottom:
                    element = inner
        for _ in range(8):
            if not element or element.CurrentControlType == 50032:      # the app's window itself: nothing there takes a click
                break
            greyed = _NotDone(f"'{element.CurrentName}' is greyed out: it cannot be clicked now")
            if not element.CurrentIsEnabled:
                raise greyed
            style = _agent_screen_style(top)
            quiet = not style & _EX_NOACTIVATE
            if quiet:
                _user32.SetWindowLongPtrW(top, -20, style | _EX_NOACTIVATE)
            try:
                _agent_screen_still_wanted()
                did = press(element)
            except comtypes.COMError as e:
                if e.hresult & 0xFFFFFFFF == 0x80040200:                # UI Automation's "this element is not enabled"
                    raise greyed from None
                raise
            finally:
                if quiet:
                    _user32.SetWindowLongPtrW(top, -20, _agent_screen_style(top) & ~_EX_NOACTIVATE)
            if did:
                return did
            element = walker.GetParentElement(element)
        raise _NotDone("there is nothing to click at that place")

    comtypes.CoInitialize()                         # this thread is new: it has no COM yet
    try:
        return work()
    finally:
        comtypes.CoUninitialize()


def _agent_screen_click_part(top, target, part, x, y, clicks, takes, right=False, hold=None):
    """The click, once the window that takes it and its part there are known. `takes` is the window its
    mouse messages go to (_agent_screen_close_pop_ups). Gives what was done. With `hold` (ground_drag), a
    drag begins there: only in the inside of a window that takes mouse messages."""
    title, on_screen = _agent_screen_title(top), _agent_screen_word(x, y)
    # Explorer's navigation pane (the same in the Open and Save dialogs): see below.
    pane = (_agent_screen_class(target) == "SysTreeView32"
            and _agent_screen_class(_user32.GetAncestor(target, 1)) == "NamespaceTreeControl")
    if hold is not None and (part != _CLIENT or pane or _agent_screen_is_winui(target)):
        raise _NotDone(f"a drag at that place of {title} cannot be made on the Agent screen: only in a window's own "
                       "inside, and not in a WinUI app or Explorer's folder pane")
    if (part in (_CLOSE, _MINIMIZE, _MAXIMIZE) and target != top
            and (_user32.GetWindowLongPtrW(target, -16) & 0x00C00000) != 0x00C00000):
        # A window with no title bar of its own lies over the buttons the app draws, and answers for them
        # (Windows Terminal has one, measured): the button is the app window's.
        target = top
    if right and part in (_CAPTION, _SYSTEM_MENU, _MINIMIZE, _MAXIMIZE, _CLOSE):
        # A right click on the title bar opens the window's own menu at that place: Windows does that when the
        # window is asked for its menu at a point of its title bar, which is what a real one sets off.
        _agent_screen_bring_forward(top)
        _agent_screen_post(top, _WM_CONTEXTMENU, top, on_screen)
        if not _agent_screen_wait(1.0, _agent_screen_menu_open):
            raise _NotDone(f"the window menu of {title} did not open")
        return "opened the window's menu"
    if right and part != _CLIENT:
        raise _NotDone(f"a right click at that place of {title} (its menu bar, a scroll bar or its edge) cannot be "
                       "made on the Agent screen")
    # The title bar's buttons, by their meaning. Never the messages of a press there (see the top of this part).
    if part == _CLOSE:
        _agent_screen_button_usable(target, 5, "Close")
        _agent_screen_post(target, _WM_SYSCOMMAND, _SC_CLOSE)
        return "asked the window to close"
    if part == _MINIMIZE:
        _agent_screen_button_usable(target, 2, "Minimize")
        _agent_screen_post(target, _WM_SYSCOMMAND, _SC_MINIMIZE)
        return "minimized the window"
    if part == _MAXIMIZE:
        _agent_screen_button_usable(target, 3, "Maximize")
        _agent_screen_bring_forward(top)
        zoomed = _user32.IsZoomed(target)
        _agent_screen_post(target, _WM_SYSCOMMAND, _SC_RESTORE if zoomed else _SC_MAXIMIZE)
        return "made the window smaller again" if zoomed else "maximized the window"
    if part == _CAPTION:
        _agent_screen_bring_forward(top)
        if clicks >= 2:
            # This one message is the whole double click: Windows then zooms the window, or brings it back.
            _agent_screen_post(target, _WM_NCLBUTTONDBLCLK, _CAPTION, on_screen)
            return "double click on the title bar"
        return "brought the window to the front"
    if part == _SYSTEM_MENU:
        _agent_screen_bring_forward(top)
        if clicks >= 2:
            _agent_screen_post(target, _WM_NCLBUTTONDBLCLK, _SYSTEM_MENU, on_screen)
            return "double click on the window's icon"
        _agent_screen_post(target, _WM_SYSCOMMAND, _SC_KEYMENU, 0x20)     # the menu key, then Space: the window's own menu
        if not _agent_screen_wait(1.0, _agent_screen_menu_open):
            raise _NotDone(f"the window menu of {title} did not open")
        return "opened the window's menu"
    if part == _MENU_BAR:
        _agent_screen_bring_forward(top)
        return _agent_screen_open_bar_item(target, x, y)
    if part in (_H_SCROLL, _V_SCROLL):
        raise _NotDone(f"that place is a scroll bar of {title}: left_click cannot press it on the Agent screen yet")
    if part == _HELP:
        raise _NotDone(f"the Help button of {title} waits for a second click of the real mouse: it cannot be "
                       "pressed on the Agent screen")
    if part != _CLIENT:
        raise _NotDone(f"there is nothing to click at that place: it is the edge of {title}")
    if pane:
        # Explorer's navigation pane (the same in the Open and Save dialogs): Explorer picks the folder to open
        # by the click's point read as a place on the SCREEN, and a posted click carries the point inside the
        # window, so a folder 193 px higher opened (Downloads opened Gallery, measured); a right click's menu
        # came up 193 px higher, once for another folder. The item at the point is pressed through UI
        # Automation instead: selected, which opens it as a click does; a double click also shows or hides the
        # folders inside it, as the pane's own double click does; a right click asks for its menu (UI
        # Automation selects the item for that, so it opens too).
        _agent_screen_bring_forward(top)
        return _agent_screen_press_at(top, x, y, right, target, twice=clicks > 1)
    if _agent_screen_is_winui(target):
        # WinUI content: what is drawn in it takes no mouse messages.
        if clicks > 1:
            raise _NotDone(f"only a single click can be made in {title} on the Agent screen so far: it is a WinUI app, "
                           "which is pressed, not clicked")
        _agent_screen_bring_forward(top)
        did = _agent_screen_press_at(top, x, y, right, target)
        time.sleep(0.05)                            # the app shows it a few milliseconds after the call is back (measured)
        return did
    # What Windows asks a window before every click: may this make you the active one? An app with several
    # panes also makes the clicked pane its working one at this question.
    answer = _agent_screen_ask(target, _WM_MOUSEACTIVATE, top, _CLIENT | (_WM_RBUTTONDOWN if right else _WM_LBUTTONDOWN) << 16)
    if answer is None:
        raise _NotDone(f"{title} does not answer")
    if answer == 4:                                 # "do not make me active, and drop the click"
        raise _NotDone(f"{title} takes no click at that place")
    if answer != 3:                                 # 3: "do not make me active"
        _agent_screen_bring_forward(top)
    _agent_screen_post_click(takes, x, y, clicks, right, hold)
    if hold is not None:
        return "pressed"
    return "right click" if right else ("clicked", "double click", "triple click")[clicks - 1]


def _agent_screen_click(x, y, clicks=1, right=False, hold=None):
    """One, two or three left clicks at a point of the second desktop, on what is there now. It runs on a
    thread that has joined that desktop (_on_second_desktop). Gives what was done, in a few words. With
    `hold`, a list, the left button is pressed there and held: a drag begins (_agent_screen_drag).

    The window is found as for a real click: the top one at the point, and inside it the window that takes
    it (_agent_screen_window_at). Told in words (_NotDone), with nothing clicked: a window that waits for its dialog
    (a posted click DOES press a control of such a window, and a greyed-out control too, where a real click
    cannot: measured), an app that does not answer, and a greyed-out control."""
    for top in _agent_screen_windows():
        if not _agent_screen_holds(top, x, y) or _agent_screen_click_through(top):
            continue
        if _agent_screen_class(top) == _MENU_CLASS:
            if hold is not None:
                raise _NotDone("that is an open menu: it takes a click on its item, not a drag")
            if right:
                raise _NotDone("that is an open menu: a right click on it does nothing. Use left_click on its item")
            return _agent_screen_click_menu_item(top, x, y)
        if not _user32.IsWindowEnabled(top):
            dialog = _user32.GetWindow(top, 6)      # the pop-up of it that takes the input now
            if dialog and dialog != top:
                raise _NotDone(f"{_agent_screen_title(top)} is waiting for its dialog {_agent_screen_title(dialog)}: answer that first")
            raise _NotDone(f"{_agent_screen_title(top)} takes no clicks now")
        if not _agent_screen_answers(top):
            raise _NotDone(f"{_agent_screen_title(top)} does not answer")
        greyed = []
        found = _agent_screen_window_at(top, x, y, greyed)
        if found is None:
            continue                                # this window lets the click through to what is under it (a tool tip does)
        target, part = found
        if greyed and _agent_screen_is_inside(greyed[0], target):
            raise _NotDone(f"{_agent_screen_name(greyed[0])} is greyed out: it cannot be clicked now")
        if target == top:
            part = _agent_screen_title_bar_part(top, x, y, part)
        takes = _agent_screen_close_pop_ups(target)
        return _agent_screen_click_part(top, target, part, x, y, clicks, takes, right, hold)
    raise _NotDone("there is no window at that place")


_DRAG_MOVES = 20        # the moves of a drag between its press and its "up": about one a picture of the screen


def _agent_screen_drag(x, y, to_x, to_y, along):
    """ground_drag on the second desktop: the left button goes down at one point, moves to another and is
    let go there, by the mouse messages a real drag ends up as, POSTED. The press is made in the window
    found as for a click (_agent_screen_click with `hold`). The moves and the "up" go to the window that
    took the press, wherever they are, as Windows sends a held mouse's to that window. `along(to_x, to_y)`
    sends the agent's mouse in the live view on to the second point and gives the seconds it takes: the
    moves are spread over them, the last one at the point itself. Once the button is down its "up" always
    follows, after a failure too. Gives what was done."""
    held = []
    _agent_screen_click(x, y, hold=held)
    if not held:
        raise _NotDone("the press of the drag was not made")
    target = held[0]

    def word(part):                                 # the point that share of the way, as a mouse message carries it
        at = wintypes.POINT(round(x + (to_x - x) * part), round(y + (to_y - y) * part))
        _user32.ScreenToClient(target, ctypes.byref(at))
        return _agent_screen_word(at.x, at.y)

    last = word(0)
    try:
        seconds = along(to_x, to_y)
        for move in range(1, _DRAG_MOVES + 1):
            time.sleep(seconds / _DRAG_MOVES)
            last = word(move / _DRAG_MOVES)
            _agent_screen_post(target, _WM_MOUSEMOVE, 1, last)      # 1: the left button is down
    finally:
        _user32.PostMessageW(target, _WM_LBUTTONUP, 0, last)        # a press alone leaves the button held down
    return "dragged"


# ---------------------------------------------------------------------------
# Agent screen: the tools in a Store app kept off the user's screen (a "parked" app)
# ---------------------------------------------------------------------------
# What such an app is, and why it is where it is: agent_screen/windows/service.py. Its window is on the user's
# desktop, far off every screen, so these run on a thread of that desktop (_on_second_desktop with `parked`),
# at the window's own place there: a point of the Agent screen's picture is moved back by parked_shift. The app
# is WinUI content all through, and is pressed through UI Automation as Paint is on the agent's desktop
# (_agent_screen_press_at). What it does not take is a key: a real press reaches only the window the user's
# keyboard is in, and a key message posted to it is not read (measured: Enter, Escape, Backspace, Delete and
# F9, in Calculator and in the Store). Typed characters it does take. What would take the user's keyboard is
# not done: the cursor is not put in a text box for real, and a right click's menu is not opened.


def _agent_screen_parked_uia(work):
    """work(uia, api) with UI Automation ready on this thread, which is new; what it gives. An element that
    went away meanwhile is told in words."""
    import comtypes
    import comtypes.client
    api = comtypes.client.GetModule("UIAutomationCore.dll")
    comtypes.CoInitialize()                         # this thread is new: it has no COM yet
    try:
        return work(comtypes.CoCreateInstance(api.CUIAutomation._reg_clsid_, interface=api.IUIAutomation,
                                              clsctx=comtypes.CLSCTX_INPROC_SERVER), api)
    except comtypes.COMError as e:
        raise _NotDone(f"the app did not take it ({e.text or hex(e.hresult & 0xFFFFFFFF)}): look again") from None
    finally:
        comtypes.CoUninitialize()


def _agent_screen_parked_field(uia, api, at, kinds=(50004, 50003, 50030)):
    """The text box at a point of a parked app that takes a text as a whole (UI Automation's ValuePattern, not
    read-only): the element at the point, or one of the three around it. Gives (the element, its pattern), or
    None when there is none there. `kinds`: an Edit, a ComboBox, a Document."""
    element, walker = uia.ElementFromPoint(api.tagPOINT(*at)), uia.ControlViewWalker
    for _ in range(4):
        if not element:
            break
        if element.CurrentControlType in kinds:
            found = element.GetCurrentPattern(10002)
            value = found.QueryInterface(api.IUIAutomationValuePattern) if found else None
            if value is not None and not value.CurrentIsReadOnly:
                return element, value
        element = walker.GetParentElement(element)
    return None


def _agent_screen_parked_text(hwnd, text, at, add=False):
    """Text into a parked app, on a thread of the user's desktop. `at`: where the cursor is, as a point of the
    app's window, or None. A text box there takes the text through UI Automation, as its whole value or, with
    `add`, after what it holds: nothing is pressed, so the user's keyboard stays where it is. With no text box
    there (Calculator has none), each character goes to the app's own window inside the frame as the message
    a keyboard's typing ends up as, which it reads without being in front (measured). A line end and a Tab
    are keys: they are left out. Gives what was done."""
    def work(uia, api):
        field = _agent_screen_parked_field(uia, api, at) if at else None
        if field is None:
            return False
        _agent_screen_still_wanted()
        field[1].SetValue(text if not add else (field[1].CurrentValue or "") + text)
        return True

    if _agent_screen_parked_uia(work):
        return "set its text"
    if at and not add:
        raise _NotDone("that element takes no text as a whole: click it, then type with typewrite")
    core = _user32.FindWindowExW(hwnd, None, "Windows.UI.Core.CoreWindow", None)
    if not core:
        raise _NotDone(f"{_agent_screen_title(hwnd)} takes no typing now")
    for unit in memoryview(text.encode("utf-16-le")).cast("H"):
        if unit >= 0x20 and unit != 0x7F:
            _agent_screen_still_wanted()
            if not _user32.PostMessageW(core, _WM_CHAR, unit, 1):
                raise _NotDone(f"{_agent_screen_title(hwnd)} stopped taking the text")
            time.sleep(0.02)
    return "typed"


def _agent_screen_parked_enter(hwnd, at):
    """The Enter key in a parked app, on a thread of the user's desktop, done by its meaning where that can be
    done: in a search box, the box's own Search button is pressed, a part of the box that UI Automation lists
    in its raw view only (measured in the Store: the search ran). Told in words where it cannot be done."""
    def work(uia, api):
        field = _agent_screen_parked_field(uia, api, at) if at else None
        walker, todo = uia.RawViewWalker, ([(field[0], 0)] if field else [])
        while todo:
            element, depth = todo.pop()
            child = walker.GetFirstChildElement(element)
            while child:
                if child.CurrentControlType == 50000 and child.CurrentAutomationId == "QueryButton":
                    _agent_screen_still_wanted()
                    child.GetCurrentPattern(10000).QueryInterface(api.IUIAutomationInvokePattern).Invoke()
                    return True
                if depth < 2:
                    todo.append((child, depth + 1))
                child = walker.GetNextSiblingElement(child)
        return False

    if not _agent_screen_parked_uia(work):
        raise _NotDone(f"the Enter key cannot be pressed in {_agent_screen_title(hwnd)} on the Agent screen: it is "
                       "a Store app there, which takes clicks and typed text but no key presses. Click the "
                       "button that does it instead (Search, =, OK)")
    return "pressed its Search button"


def _agent_screen_parked_own(uia, api, hwnd, at):
    """Which of a parked frame's own buttons is at a point of it, by UI Automation's id for it: "Close",
    "Minimize", "Maximize" or "Restore"; None for anything else. They are in a small window of the frame's
    own, over the app's content."""
    bar, box = _user32.FindWindowExW(hwnd, None, "ApplicationFrameTitleBarWindow", None), wintypes.RECT()
    if not (bar and _user32.GetWindowRect(bar, ctypes.byref(box))
            and box.left <= at[0] < box.right and box.top <= at[1] < box.bottom):
        return None
    element = uia.ElementFromPoint(api.tagPOINT(*at))
    own = element.CurrentAutomationId if element else None
    return own if own in ("Close", "Minimize", "Maximize", "Restore") else None


def _agent_screen_parked_click(hwnd, x, y, clicks=1, right=False, value=None):
    """left_click and input in a parked app, at a point of the Agent screen's picture. With `value` (input),
    the text box there takes the value as a whole, with no click.

    The frame's own buttons are done by their meaning. Close closes the app the Agent screen's way
    (parked_close: its place on the user's own screen is put back first). Minimize and Maximize are refused:
    pressed, they would put the app on the user's screen.

    Two things a click does on a screen take the user's keyboard here (measured), so they are not done. The
    cursor is not put in a text box for real (UI Automation's SetFocus): the click only notes where it is,
    and typewrite puts the text in by the box's value. The one text box that gets it for real is one that
    takes no text as a whole: typed characters reach it no other way. And a right click is refused: its
    menu comes with the keyboard, and closes as soon as that is given back. Should the app have the
    keyboard after a click all the same, it gives it back at once. With `value`, a line end at its end is
    the Enter key, as in typewrite. Gives what was done, in a few words."""
    from ...agent_screen.windows import service as screen
    app = screen.parked_app(hwnd)
    if app is None:
        raise _NotDone("that app has closed: look again")
    title = _agent_screen_title(hwnd)
    if right:
        raise _NotDone(f"a right click cannot be made in {title} on the Agent screen: it is a Store app there, and "
                       "the menu of a right click closes at once there. Use what the app shows instead (its "
                       "buttons and its own menus), with left_click")
    if clicks > 1:
        raise _NotDone(f"only a single click can be made in {title} on the Agent screen so far: it is a Store app, "
                       "which is pressed, not clicked")
    dx, dy = screen.parked_shift(hwnd)
    at = (x - dx, y - dy)

    def there(uia, api):
        own = _agent_screen_parked_own(uia, api, hwnd, at)
        return own, own is None and _agent_screen_parked_field(uia, api, at, (50004, 50030)) is not None

    def click():
        own, text_box = _agent_screen_parked_uia(there)
        if own or text_box:
            return own, "put the cursor there"
        return None, _agent_screen_press_at(hwnd, at[0], at[1], within=hwnd, focus=False)

    try:
        if value is not None:
            body = value.rstrip("\r\n")
            did = _on_second_desktop(lambda: _agent_screen_parked_text(hwnd, body, at), parked=True)
            app["cursor"] = at
            if body != value:
                try:
                    _on_second_desktop(lambda: _agent_screen_parked_enter(hwnd, at), parked=True)
                except _NotDone as e:
                    raise _NotDone(f"{e}. The text itself was put in: do not put it in again") from None
        else:
            own, did = _on_second_desktop(click, parked=True)
            if own == "Close":
                screen.parked_close(hwnd)
                return "closed the app"
            if own:
                raise _NotDone(f"{title} fills the Agent screen, and stays as it is there: it is not minimized or "
                               "made smaller. To work in another app, use switch_app")
            app["cursor"] = at if did == "put the cursor there" else None
            time.sleep(0.05)                        # the app shows it a few milliseconds after the call is back
    finally:
        screen.parked_hand_back(hwnd)
    return did


def _agent_screen_parked_type(hwnd, text, enter=True):
    """typewrite in a parked app: the text goes where a click or an input last put the cursor (added to that
    text box's value), else to the app as typed characters. A line end at its end is the Enter key, done as
    _agent_screen_parked_enter does it; without `enter` (a piece of a longer text, and not its last) it is
    no key. Gives the app's title."""
    from ...agent_screen.windows import service as screen
    app = screen.parked_app(hwnd)
    if app is None:
        raise _NotDone("that app has closed: look again")
    body = text.rstrip("\r\n") if enter else text
    try:
        if body:
            _on_second_desktop(lambda: _agent_screen_parked_text(hwnd, body, app["cursor"], add=True), parked=True)
        if body != text:
            try:
                _on_second_desktop(lambda: _agent_screen_parked_enter(hwnd, app["cursor"]), parked=True)
            except _NotDone as e:
                raise _NotDone(f"{e}. The text before it was typed: do not type it again" if body else str(e)) from None
    finally:
        screen.parked_hand_back(hwnd)
    return _agent_screen_title(hwnd)


# ---------------------------------------------------------------------------
# Agent screen: push_screen, the user's real screen on the agent's desktop (see _agent_screen_push)
# ---------------------------------------------------------------------------
# The user does one thing on the agent's desktop themselves: their real screen goes there (SwitchDesktop),
# with their own mouse and keyboard, and a button at the bottom middle brings their own screen back.
# Measured on a real screen before it was written: every monitor shows that desktop; after an admin
# prompt, Ctrl+Alt+Del, the lock screen and sleep, Windows comes back to it, not to the user's own; and
# Windows did not come back by itself when the program that switched was ended (watched for 10 s), so a
# guard does that.
# The button's text there: first where the user is, then the way back, and after that a witty line of the
# agent's, in an order of each visit's own, with the way back again after every three of them. A line stays
# _PUSH_LINE_TIME seconds, then the next comes up from below while it leaves upward (_PUSH_SLIDE_TIME seconds,
# over _PUSH_RISE of the button's height, slowly at both ends).
# The witty lines are short, so that the button stays small: it is as wide as its longest line needs.
_PUSH_OPENING, _PUSH_WAY_BACK = "You are inside the Agent screen", "Click when done"
_PUSH_LINE_TIME, _PUSH_SLIDE_TIME, _PUSH_RISE = 4.0, 0.7, 0.55
_PUSH_WIT = (
    "You are the boss", "I serve you, sir", "When will you give it back to me?", "Click me when you are done",
    "One click and I am back at work", "Done? Click me. I'm ready.", "Finished? Give me a click.",
    "I'm the way back. Click me.", "Click me and I take it from here", "Your exit is this button",
    "Tap out here when you are done", "Click = I get my job back", "Hand it back with one click",
    "Miss your own screen? Click.", "This button takes you home", "Click me. I promise to behave.",
    "All done? I'm one click away.", "Press me when the deed is done", "Click and the robot resumes",
    "Your screen is one click away", "Click to return my keyboard", "Click me, I'll take the wheel",
    "Ready when you are. Click.", "Wrap it up, then click me", "Click to release the human",
    "End of your shift? Click here.", "Click here. I've got the rest.", "Give me the nod. Or a click.",
    "A click here ends my break", "Click once. No password needed.", "Click me before I get rusty",
    "Tag me back in. Click here.", "Visiting hours: until you click", "Take your time. I'm on the clock.",
    "Watching and learning, boss", "So that's how humans do it", "I could never click like that",
    "Nice mouse work. Very organic.", "I'm not peeking. Much.", "My turn soon? No pressure.",
    "Waiting patiently. Mostly.", "You type. I take notes.", "Human at work. Do not disturb.",
    "I'll just sit here. Quietly.", "Is it my turn yet?", "Wow. Real fingers. Fancy.",
    "This is your screen now. Enjoy.", "I warmed the screen up for you", "No rush. I don't get tired.",
    "You do the hard part. Classic.", "Me: 0 clicks. You: all of them.", "I had it. Almost. Sort of.",
    "Thanks for the rescue, boss", "Even robots need a hand", "Teamwork: you work, I watch",
    "Promise I won't touch anything", "Your wish is my command line", "Standing by, chief",
    "Be gentle with my desktop", "I'm stretching my circuits", "This part needed a human touch",
    "You're doing great. I think.", "Behold: a human in the loop", "You said Yes. No take-backs.",
    "Coffee break for me, then", "I'll remember this kindness", "Go on, show me how it's done",
    "I was this close. Honest.", "You have the wheel, captain", "At your service, as always",
    "Plot twist: the human helps", "My hero has arrived", "Don't mind me. Just a button.",
    "Living my best button life", "Shh. A master is working.", "Standing ovation, sitting button",
    "No hands. That's why you're here.", "The floor is yours, boss", "I kept your seat warm",
    "Idle hands? I have none.", "You're faster than my scan", "Was that a double click? Bold.",
    "Respect. That was a clean click.", "Boss mode: on", "Under new management: you", "My screen is your screen",
    "Make yourself at home", "You steer. I'll admire.", "No pressure. Okay, a little.", "Loading patience... 100%",
    "I don't sigh. But if I could...", "Screen sharing, the hard way", "Honored to be your button",
    "This button is always on top", "Waiting is my second best skill", "You have the mouse. I have hope.",
    "Tell no one I needed help", "Our little secret, boss", "Welcome to my side of the PC",
    "Your move, grandmaster",
)
# Its look: white (a light grey under the mouse) with a thin grey ring, and grey text with the app's text
# shimmer (ui/thinking_orb/shimmer.css): a dark band crosses the text, left to right, every _PUSH_SHINE_TIME
# seconds. The text's grey and the band's are one value each, for red, green and blue alike.
_PUSH_FILL, _PUSH_FILL_HOT, _PUSH_RING = 0x00FFFFFF, 0x00F5F5F5, 0x00D0D0D0
_PUSH_INK, _PUSH_SHINE, _PUSH_SHINE_TIME = 0x7C, 0x0D, 2.0
# The shade around the button: black, at most _PUSH_SHADE of 255 strong, blurred over _PUSH_SHADE_BLUR pixels
# and _PUSH_SHADE_DROP pixels lower than the button (both for a screen at 100%).
_PUSH_SHADE, _PUSH_SHADE_BLUR, _PUSH_SHADE_DROP = 60, 10.0, 1.0
# The button now: the mouse on it, its font, the screen's scale, this visit's lines in their order, each
# line's size in that font, when it came up; the strips of the visit's glow, and how strong it is now.
_push_look = {"hot": False, "font": None, "scale": 1.0, "lines": (), "sizes": {}, "since": 0.0, "glow": (), "breath": -1}
_gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
_WNDPROC = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, _HWND, _UINT, wintypes.WPARAM, wintypes.LPARAM)


class _WindowClass(ctypes.Structure):
    """WNDCLASSEXW: a kind of window, with the function that takes its messages."""
    _fields_ = [("cbSize", _UINT), ("style", _UINT), ("lpfnWndProc", _WNDPROC), ("cbClsExtra", _INT),
                ("cbWndExtra", _INT), ("hInstance", _HANDLE), ("hIcon", _HANDLE), ("hCursor", _HANDLE),
                ("hbrBackground", _HANDLE), ("lpszMenuName", wintypes.LPCWSTR), ("lpszClassName", wintypes.LPCWSTR),
                ("hIconSm", _HANDLE)]


class _Paint(ctypes.Structure):
    """PAINTSTRUCT: what a window is given to draw itself."""
    _fields_ = [("hdc", _HANDLE), ("fErase", _BOOL), ("rcPaint", wintypes.RECT), ("fRestore", _BOOL),
                ("fIncUpdate", _BOOL), ("rgbReserved", ctypes.c_byte * 32)]


class _TrackMouse(ctypes.Structure):
    """TRACKMOUSEEVENT: a window asks to be told when the mouse leaves it."""
    _fields_ = [("cbSize", wintypes.DWORD), ("dwFlags", wintypes.DWORD), ("hwndTrack", _HWND),
                ("dwHoverTime", wintypes.DWORD)]


for _library, _name, _gives, _takes in (
        (_user32, "SwitchDesktop", _BOOL, (_HANDLE,)),
        (_user32, "RegisterClassExW", wintypes.ATOM, (ctypes.POINTER(_WindowClass),)),
        (_user32, "DefWindowProcW", ctypes.c_ssize_t, (_HWND, _UINT, wintypes.WPARAM, wintypes.LPARAM)),
        (_user32, "ShowWindow", _BOOL, (_HWND, _INT)),
        (_user32, "SetWindowRgn", _INT, (_HWND, _HANDLE, _BOOL)),
        (_user32, "GetMessageW", _BOOL, (ctypes.POINTER(wintypes.MSG), _HWND, _UINT, _UINT)),
        (_user32, "TranslateMessage", _BOOL, (ctypes.POINTER(wintypes.MSG),)),
        (_user32, "DispatchMessageW", ctypes.c_ssize_t, (ctypes.POINTER(wintypes.MSG),)),
        (_user32, "PostQuitMessage", None, (_INT,)),
        (_user32, "BeginPaint", _HANDLE, (_HWND, ctypes.POINTER(_Paint))),
        (_user32, "EndPaint", _BOOL, (_HWND, ctypes.POINTER(_Paint))),
        (_user32, "FillRect", _INT, (_HANDLE, ctypes.POINTER(wintypes.RECT), _HANDLE)),
        (_user32, "InvalidateRect", _BOOL, (_HWND, _HANDLE, _BOOL)),
        (_user32, "TrackMouseEvent", _BOOL, (ctypes.POINTER(_TrackMouse),)),
        (_user32, "LoadCursorW", _HANDLE, (_HANDLE, _HANDLE)),
        (_user32, "SetTimer", ctypes.c_size_t, (_HWND, ctypes.c_size_t, _UINT, _HANDLE)),
        (_user32, "RegisterHotKey", _BOOL, (_HWND, _INT, _UINT, _UINT)),
        (_user32, "SystemParametersInfoW", _BOOL, (_UINT, _UINT, _HANDLE, _UINT)),
        (_user32, "GetDpiForSystem", _UINT, ()),
        (_user32, "GetDC", _HANDLE, (_HWND,)),
        (_user32, "ReleaseDC", _INT, (_HWND, _HANDLE)),
        (_gdi32, "CreateSolidBrush", _HANDLE, (wintypes.DWORD,)),
        (_gdi32, "CreatePen", _HANDLE, (_INT, _INT, wintypes.DWORD)),
        (_gdi32, "DeleteObject", _BOOL, (_HANDLE,)),
        (_gdi32, "SelectObject", _HANDLE, (_HANDLE, _HANDLE)),
        (_gdi32, "SetBkMode", _INT, (_HANDLE, _INT)),
        (_gdi32, "SetTextColor", wintypes.DWORD, (_HANDLE, wintypes.DWORD)),
        (_gdi32, "RoundRect", _BOOL, (_HANDLE, _INT, _INT, _INT, _INT, _INT, _INT)),
        (_gdi32, "CreateFontW", _HANDLE, (_INT, _INT, _INT, _INT, _INT, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD,
                                          wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD,
                                          wintypes.LPCWSTR)),
        (_gdi32, "CreateRoundRectRgn", _HANDLE, (_INT, _INT, _INT, _INT, _INT, _INT)),
        (_gdi32, "GetTextExtentPoint32W", _BOOL, (_HANDLE, wintypes.LPCWSTR, _INT, ctypes.POINTER(wintypes.SIZE))),
        (_gdi32, "ExtTextOutW", _BOOL, (_HANDLE, _INT, _INT, _UINT, ctypes.POINTER(wintypes.RECT), wintypes.LPCWSTR,
                                        _UINT, _HANDLE)),
        (_gdi32, "CreateCompatibleDC", _HANDLE, (_HANDLE,)),
        (_gdi32, "CreateCompatibleBitmap", _HANDLE, (_HANDLE, _INT, _INT)),
        (_gdi32, "CreateBitmap", _HANDLE, (_INT, _INT, _UINT, _UINT, ctypes.c_char_p)),
        (_user32, "UpdateLayeredWindow", _BOOL, (_HWND, _HANDLE, ctypes.POINTER(wintypes.POINT),
                                                 ctypes.POINTER(wintypes.SIZE), _HANDLE, ctypes.POINTER(wintypes.POINT),
                                                 wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD)),
        (_gdi32, "BitBlt", _BOOL, (_HANDLE, _INT, _INT, _INT, _INT, _HANDLE, _INT, _INT, wintypes.DWORD)),
        (_gdi32, "DeleteDC", _BOOL, (_HANDLE,)),
        (_kernel32, "GetModuleHandleW", _HANDLE, (wintypes.LPCWSTR,)),
        (_kernel32, "CreateEventW", _HANDLE, (_HANDLE, _BOOL, _BOOL, wintypes.LPCWSTR)),
        (_kernel32, "SetEvent", _BOOL, (_HANDLE,)),
        (_kernel32, "CloseHandle", _BOOL, (_HANDLE,)),
        (_kernel32, "WaitForSingleObject", wintypes.DWORD, (_HANDLE, wintypes.DWORD)),
        (_user32, "GetAsyncKeyState", ctypes.c_short, (_INT,)),
        (_user32, "GetSystemMetrics", _INT, (_INT,)),
):
    _function = getattr(_library, _name)
    _function.restype, _function.argtypes = _gives, list(_takes)

# push_screen's guard, a small program of its own (_agent_screen_push_guard starts it): it says that it is up
# (the event with "-up" after its name), then waits for this app to end, or for the visit to end (the event).
# Has the app ended, it puts the user's own screen back, once the agent's desktop is the one on it: a screen of
# Windows' own in between (the lock screen) is waited out, with no time limit, and it ends once the user's own
# desktop is on. It holds the agent's desktop open till then, so that this one is still there to be left.
# Its arguments: this app's process id, the event's name, the agent's desktop's name.
_PUSH_GUARD = """
import ctypes, sys, time
from ctypes import wintypes
u, k = ctypes.WinDLL('user32'), ctypes.WinDLL('kernel32')
for function in (u.OpenDesktopW, u.OpenInputDesktop, k.OpenProcess, k.OpenEventW):
    function.restype = ctypes.c_void_p
u.OpenDesktopW.argtypes = (wintypes.LPCWSTR, wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
u.OpenInputDesktop.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
u.SwitchDesktop.argtypes = u.CloseDesktop.argtypes = (ctypes.c_void_p,)
u.GetUserObjectInformationW.argtypes = (ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD, ctypes.c_void_p)
k.OpenProcess.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
k.OpenEventW.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.LPCWSTR)
k.SetEvent.argtypes = (ctypes.c_void_p,)
k.WaitForMultipleObjects.argtypes = (wintypes.DWORD, ctypes.c_void_p, wintypes.BOOL, wintypes.DWORD)
home = u.OpenDesktopW('Default', 0, False, 0x0100)
agent = u.OpenDesktopW(sys.argv[3], 0, False, 0x0100)
app = k.OpenProcess(0x00100000, False, int(sys.argv[1]))
done = k.OpenEventW(0x00100000, False, sys.argv[2])
up = k.OpenEventW(0x0002, False, sys.argv[2] + '-up')
if not (home and app and done and up):
    sys.exit(1)
k.SetEvent(up)
if k.WaitForMultipleObjects(2, (ctypes.c_void_p * 2)(app, done), False, 0xFFFFFFFF) != 0:
    sys.exit(0)
name, size = ctypes.create_unicode_buffer(256), wintypes.DWORD()
while True:
    shown = u.OpenInputDesktop(0, False, 0x0001)
    if shown:
        name.value = ''
        u.GetUserObjectInformationW(shown, 2, name, ctypes.sizeof(name), ctypes.byref(size))
        u.CloseDesktop(shown)
        if name.value == sys.argv[3]:
            u.SwitchDesktop(home)
        elif name.value == 'Default':
            break
    time.sleep(0.5)
"""


def _agent_screen_push_guard(done):
    """push_screen's guard is started (_PUSH_GUARD), to watch this app until the event named `done` is set.
    True once it is up and watching, which it says itself (10 s are given for that). A go-between starts it
    and ends at once: the guard is then no child of this app's processes, so ending the app's whole process
    tree does not end the guard with it. As a child it brought the screen back when the one process was ended,
    and died with a kill of the tree, and then the screen stayed on the agent's desktop (both measured).
    Both are run with -I: a file named like one of Python's own in the folder the app was started from would
    stop them otherwise."""
    quiet = dict(stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    between = ("import subprocess, sys; quiet = subprocess.DEVNULL; "
               "subprocess.Popen(sys.argv[1:], creationflags=0x08000200, stdin=quiet, stdout=quiet, stderr=quiet)")
    command = [sys.executable, "-I", "-c", between, sys.executable, "-I", "-c", _PUSH_GUARD, str(os.getpid()), done,
               _AGENT_SCREEN_DESKTOP]
    up = _kernel32.CreateEventW(None, True, False, done + "-up")                 # the guard sets it once it watches
    try:
        for flags in (0x08000000 | 0x01000000, 0x08000000):     # no window; and out of this app's job, where allowed
            try:
                started = subprocess.run(command, creationflags=flags, timeout=30, **quiet).returncode == 0
            except OSError:
                continue
            except subprocess.TimeoutExpired:
                return False
            return started and bool(up) and _kernel32.WaitForSingleObject(up, 10000) == 0
        return False
    finally:
        if up:
            _kernel32.CloseHandle(up)


def _agent_screen_push_draw(hwnd, dc, now):
    """push_screen's button as it is drawn `now` seconds after it came up: white with a thin grey ring, and one
    of this visit's lines in grey, with the app's text shimmer, a dark band that crosses the text. When a
    line's time is over, the next one comes up from below while it leaves upward, both fading. All of it is
    drawn on a picture in memory and put on the window in one go, so that nothing flickers."""
    box = wintypes.RECT()
    _user32.GetClientRect(hwnd, ctypes.byref(box))
    w, h, scale = box.right, box.bottom, _push_look["scale"]
    memory, picture = _gdi32.CreateCompatibleDC(dc), _gdi32.CreateCompatibleBitmap(dc, w, h)
    old_picture = _gdi32.SelectObject(memory, picture)
    ring = _gdi32.CreateSolidBrush(_PUSH_RING)
    _user32.FillRect(memory, ctypes.byref(box), ring)
    _gdi32.DeleteObject(ring)
    paper = _PUSH_FILL_HOT if _push_look["hot"] else _PUSH_FILL
    pen, fill = _gdi32.CreatePen(0, max(1, round(1.5 * scale)), _PUSH_RING), _gdi32.CreateSolidBrush(paper)
    old_pen, old_fill = _gdi32.SelectObject(memory, pen), _gdi32.SelectObject(memory, fill)
    corner = round(16 * scale)
    _gdi32.RoundRect(memory, 0, 0, w, h, corner, corner)
    _gdi32.SelectObject(memory, old_pen)
    _gdi32.SelectObject(memory, old_fill)
    _gdi32.DeleteObject(pen)
    _gdi32.DeleteObject(fill)
    _gdi32.SetBkMode(memory, 1)
    old_font = _gdi32.SelectObject(memory, _push_look["font"])
    # Which line it is, and how far the change to it has come (0 to 1; the first line is there from the start).
    turn = (now + _PUSH_SLIDE_TIME / 2) / _PUSH_LINE_TIME
    come = min(1.0, (turn - int(turn)) * _PUSH_LINE_TIME / _PUSH_SLIDE_TIME) if int(turn) else 1.0
    come = come * come * (3 - 2 * come)                 # slowly away, slowly to its place
    rise = _PUSH_RISE * h
    shown = [(int(turn), round((1 - come) * rise), come)]   # (the line, how far below its place, how strong)
    if come < 1.0:
        shown.append((int(turn) - 1, -round(come * rise), 1 - come))
    paper, edge = paper & 0xFF, max(1, round(2 * scale))    # the fill's grey; the text is never drawn over the ring
    for line, below, strength in shown:
        text = _push_look["lines"][line % len(_push_look["lines"])]
        wide, high = _push_look["sizes"][text]
        x, y = (w - wide) // 2, (h - high) // 2 + below
        # The band, as the app's shimmer has it (ui/thinking_orb/shimmer.css): its middle goes from one text
        # width before the text to one after it, it is 0.8 of the text wide and darkest in its middle.
        middle, half = x - wide + 3 * wide * (now % _PUSH_SHINE_TIME) / _PUSH_SHINE_TIME, max(1.0, 0.4 * wide)
        left, right = max(x, round(middle - half)), min(x + wide, round(middle + half))
        cuts = {x, x + wide} | (set(range(left, right, max(2, round(4 * scale)))) | {right} if left < right else set())
        cuts = sorted(cuts)
        for a, b in zip(cuts, cuts[1:]):                # the text piece by piece, each piece in its own grey
            piece = wintypes.RECT(max(a, edge), edge, min(b, w - edge), h - edge)
            if piece.left >= piece.right:
                continue
            dark = max(0.0, 1 - abs((a + b) / 2 - middle) / half)
            grey = _PUSH_INK + (_PUSH_SHINE - _PUSH_INK) * dark
            grey = round(paper + (grey - paper) * strength)
            _gdi32.SetTextColor(memory, grey | grey << 8 | grey << 16)
            _gdi32.ExtTextOutW(memory, x, y, 0x0004, ctypes.byref(piece), text, len(text), None)   # cut to the piece
    _gdi32.SelectObject(memory, old_font)
    _gdi32.BitBlt(dc, 0, 0, w, h, memory, 0, 0, 0x00CC0020)
    _gdi32.SelectObject(memory, old_picture)
    _gdi32.DeleteObject(picture)
    _gdi32.DeleteDC(memory)


@_WNDPROC
def _agent_screen_push_proc(hwnd, message, wparam, lparam):
    """push_screen's button: what it does with each message Windows gives it."""
    try:
        if message == 0x000F:                           # draw yourself
            paint = _Paint()
            _agent_screen_push_draw(hwnd, _user32.BeginPaint(hwnd, ctypes.byref(paint)),
                                    time.monotonic() - _push_look["since"])
            _user32.EndPaint(hwnd, ctypes.byref(paint))
            return 0
        if message == 0x0014:                           # clear the background: the drawing covers all of it
            return 1
        if message == _WM_MOUSEACTIVATE:
            return 3                                    # "do not make me active": the app in use keeps the keyboard
        if message == _WM_MOUSEMOVE and not _push_look["hot"]:
            _push_look["hot"] = True
            track = _TrackMouse(ctypes.sizeof(_TrackMouse), 0x0002, hwnd, 0)       # say when the mouse leaves
            _user32.TrackMouseEvent(ctypes.byref(track))
            _user32.InvalidateRect(hwnd, None, False)
            return 0
        if message == 0x02A3:                           # the mouse left
            _push_look["hot"] = False
            _user32.InvalidateRect(hwnd, None, False)
            return 0
        if message in (_WM_LBUTTONUP, 0x0312):          # a click on it, or Ctrl+Alt+Backspace
            if message == 0x0312:       # the keys are let go first (2 s at most): the app in front there reads that
                _agent_screen_wait(2.0, lambda: not any(_user32.GetAsyncKeyState(key) & 0x8000    # too, and does not
                                                        for key in (0x11, 0x12, 0x08)))           # take them as held
            _user32.DestroyWindow(hwnd)
            return 0
        if message == 0x0113 and wparam == 2:           # many times a second: the next picture of its moving text,
            _user32.InvalidateRect(hwnd, None, False)   # and the glow's breath
            _agent_screen_push_breathe()
            return 0
        if message == 0x0113:                           # each second: above every window again, its shade under it
            for window in (_user32.GetWindow(hwnd, 4), hwnd):       # 4: the window that owns it, which is its shade
                if window:
                    _user32.SetWindowPos(window, ctypes.c_void_p(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010)
            return 0
        if message == 0x0002:                           # it is gone: its thread's loop ends
            _user32.PostQuitMessage(0)
            return 0
    except Exception as e:                              # never leave the user there on a fault: the button goes
        logger.error(f"push_screen: the button failed: {e!r}")
        _user32.PostQuitMessage(0)
        return 0
    return _user32.DefWindowProcW(hwnd, message, wparam, lparam)


def _agent_screen_push_shade(x, y, w, h, scale, instance):
    """A soft, very light dark shade all around push_screen's button (its place and size are given), so that
    the white button stands out from a light wallpaper: a see-through window of its own that a click goes
    through. The button is made as a window it owns, so the button is always the one above. Gives the
    window, not shown yet, or None when it could not be made: the button then comes up without one."""
    from PIL import Image, ImageDraw, ImageFilter           # here, not at the top: only a push draws one
    blur, drop = _PUSH_SHADE_BLUR * scale, round(_PUSH_SHADE_DROP * scale)
    pad = round(3 * blur)                                   # the blur fades out within this much
    size = (w + 2 * pad, h + 2 * pad)
    shape = Image.new("L", size, 0)
    ImageDraw.Draw(shape).rounded_rectangle((pad, pad + drop, pad + w - 1, pad + drop + h - 1), round(8 * scale),
                                            fill=_PUSH_SHADE)
    dark, none = shape.filter(ImageFilter.GaussianBlur(blur)), Image.new("L", size, 0)
    bits = Image.merge("RGBA", (none, none, none, dark)).tobytes()      # black, as strong at each pixel as `dark` says
    return _agent_screen_push_layer(x - pad, y - pad, size, bits, instance)


def _agent_screen_push_layer(x, y, size, bits, instance):
    """A see-through window at x, y of the screen that a click goes through and that is never active, with the
    picture `bits` of that size on it (for each pixel blue, green, red and how strong it is, the colours
    already times that). Not shown yet. None when it could not be made."""
    hwnd = _user32.CreateWindowExW(_EX_LAYERED | _EX_TRANSPARENT | _EX_TOPMOST | 0x00000080 | _EX_NOACTIVATE, "Static", "",
                                   0x80000000, x, y, size[0], size[1], None, None, instance, None)
    if not hwnd:
        return None
    screen = _user32.GetDC(None)
    memory, picture = _gdi32.CreateCompatibleDC(screen), _gdi32.CreateBitmap(size[0], size[1], 1, 32, bits)
    old_picture = _gdi32.SelectObject(memory, picture)
    blend = (ctypes.c_ubyte * 4)(0, 0, 255, 1)              # over what lies under it, by the picture's own strength
    drawn = _user32.UpdateLayeredWindow(hwnd, screen, None, ctypes.byref(wintypes.SIZE(*size)), memory,
                                        ctypes.byref(wintypes.POINT(0, 0)), 0, blend, 2)
    _gdi32.SelectObject(memory, old_picture)
    _gdi32.DeleteObject(picture)
    _gdi32.DeleteDC(memory)
    _user32.ReleaseDC(None, screen)
    if not drawn:
        _user32.DestroyWindow(hwnd)
        return None
    return hwnd


def _agent_screen_push_glow(instance):
    """The glow of a visit, on the agent's desktop while the user is there: the soft light along the main
    monitor's four edges that Full control shows while an agent works (utils/agent_glow.py: its picture, its
    strength and its slow breath). Four see-through strips: the middle of the screen has no window over it.
    Gives the strips, on show, or none when they could not be made: the button then comes up without it."""
    strips = []
    try:
        from ...utils import agent_glow                     # here, not at the top: only a push draws one
        w, h = _user32.GetSystemMetrics(0), _user32.GetSystemMetrics(1)         # the main monitor, in real pixels
        thick = max(16, min(int(min(w, h) * agent_glow.GLOW_FRACTION), min(w, h) // 2))
        field = agent_glow.build_edge_glow(w, h, thick, agent_glow.GLOW_OPACITY)
        for box in agent_glow.edge_strips(w, h, thick):
            part = field.crop(box)
            strip = _agent_screen_push_layer(box[0], box[1], part.size, agent_glow._premultiplied_bgra(part), instance)
            if not strip:
                raise OSError("Windows refused a strip of it")
            strips.append(strip)
        for strip in strips:
            _user32.ShowWindow(strip, 4)                    # shown, not made active
    except Exception as e:
        logger.warning(f"push_screen: no glow this time: {e!r}")
        for strip in strips:
            _user32.DestroyWindow(strip)
        strips = []
    return strips


def _agent_screen_push_breathe():
    """The visit's glow is as strong as its slow breath says now: in and out, as in Full control. Only the
    strength changes, the picture stays. A fault leaves the glow as it is: the button goes on."""
    if not _push_look["glow"]:
        return
    try:
        from ...utils import agent_glow
        high = 0.5 - 0.5 * np.cos(2 * np.pi * time.monotonic() / agent_glow.BREATH_SECONDS)
        breath = round(255 * (agent_glow.BREATH_LOW + (agent_glow.BREATH_HIGH - agent_glow.BREATH_LOW) * high))
        if breath != _push_look["breath"]:
            _push_look["breath"] = breath
            blend = (ctypes.c_ubyte * 4)(0, 0, breath, 1)
            for strip in _push_look["glow"]:
                _user32.UpdateLayeredWindow(strip, None, None, None, None, None, 0, blend, 2)
    except Exception as e:
        logger.warning(f"push_screen: the glow breathes no more: {e!r}")
        _push_look["glow"] = ()


def _agent_screen_push_button(desk, ready, state, opening=_PUSH_OPENING):
    """push_screen's button, on a thread of its own that has joined the agent's desktop: at the bottom middle
    of the main monitor, above every window, till it is clicked (or Ctrl+Alt+Backspace is pressed there).
    With no `desk` it is on the user's own desktop, the same button (_agent_screen_push_app), and `opening`
    is its first line there.
    It has no title and takes no keyboard: the agent's typing goes to the titled app window in front
    (_agent_screen_key_target), and a titled panel of a test, always on top there, took it (measured).
    Its shade (_agent_screen_push_shade) lies under it and goes with it, and so does the visit's glow along
    the screen's edges (_agent_screen_push_glow), under both."""
    font, shade, glow = None, None, ()
    try:
        _user32.SetThreadDpiAwarenessContext(ctypes.c_void_p(-4))        # counts in real pixels, as the scan does
        if desk and not _user32.SetThreadDesktop(desk):
            raise OSError("the second desktop could not be joined: " + ctypes.FormatError(ctypes.get_last_error()))
        scale = _push_look["scale"] = (_user32.GetDpiForSystem() or 96) / 96.0
        _push_look["hot"] = False
        font = _push_look["font"] = _gdi32.CreateFontW(-round(14 * scale), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, "Segoe UI")
        instance = _kernel32.GetModuleHandleW(None)
        kind = _WindowClass(ctypes.sizeof(_WindowClass), 0x0003, _agent_screen_push_proc, 0, 0, instance,
                            None, _user32.LoadCursorW(None, 32649), None, None, "AutoCuaPushButton", None)   # a hand
        if not _user32.RegisterClassExW(ctypes.byref(kind)) and ctypes.get_last_error() != 1410:   # 1410: an earlier push made it
            raise OSError("its kind of window was refused: " + ctypes.FormatError(ctypes.get_last_error()))
        wit, lines = random.sample(_PUSH_WIT, len(_PUSH_WIT)), [opening, _PUSH_WAY_BACK]
        for at in range(0, len(wit), 3):                                         # this visit's lines, in their order
            lines += wit[at:at + 3] + [_PUSH_WAY_BACK]
        words, sizes, screen = wintypes.SIZE(), {}, _user32.GetDC(None)
        old_font = _gdi32.SelectObject(screen, font)
        for line in set(lines):                                                  # each line's size in that font
            _gdi32.GetTextExtentPoint32W(screen, line, len(line), ctypes.byref(words))
            sizes[line] = (words.cx, words.cy)
        _gdi32.SelectObject(screen, old_font)
        _user32.ReleaseDC(None, screen)
        _push_look["lines"], _push_look["sizes"], _push_look["since"] = tuple(lines), sizes, time.monotonic()
        area = wintypes.RECT()
        _user32.SystemParametersInfoW(0x0030, 0, ctypes.byref(area), 0)          # the main monitor, without its taskbar
        w, h = max(wide for wide, _ in sizes.values()) + round(44 * scale), round(40 * scale)   # room for its longest line
        x, y = area.left + (area.right - area.left - w) // 2, area.bottom - h - round(18 * scale)
        glow = _push_look["glow"] = _agent_screen_push_glow(instance)            # first: it lies under the other two
        _push_look["breath"] = -1
        shade = _agent_screen_push_shade(x, y, w, h, scale, instance)
        hwnd = _user32.CreateWindowExW(_EX_TOPMOST | 0x00000080 | _EX_NOACTIVATE, "AutoCuaPushButton", "", 0x80000000,
                                       x, y, w, h, shade, None, instance, None)  # above all, no taskbar entry, never active
        if not hwnd:
            raise OSError("it could not be made: " + ctypes.FormatError(ctypes.get_last_error()))
        corner = round(16 * scale)
        _user32.SetWindowRgn(hwnd, _gdi32.CreateRoundRectRgn(0, 0, w + 1, h + 1, corner, corner), True)
        if shade:
            _user32.ShowWindow(shade, 4)
        _user32.ShowWindow(hwnd, 4)                                              # shown, not made active
        _user32.SetTimer(hwnd, 1, 1000, None)
        _user32.SetTimer(hwnd, 2, 10, None)             # its moving text: at each tick of Windows' clock, 64 a second
        if not _user32.RegisterHotKey(hwnd, 1, 0x0001 | 0x0002, 0x08):           # Ctrl+Alt+Backspace
            logger.warning("push_screen: Ctrl+Alt+Backspace is taken by another program: the button is the one way back")
        state["hwnd"], state["ok"] = hwnd, bool(_user32.IsWindowVisible(hwnd))
    except Exception as e:
        _push_look["glow"] = ()
        for window in (shade, *glow):
            if window:
                _user32.DestroyWindow(window)
        if font:
            _gdi32.DeleteObject(font)
        state["error"] = str(e)
        ready.set()
        return
    ready.set()
    message = wintypes.MSG()
    while _user32.GetMessageW(ctypes.byref(message), None, 0, 0) > 0:
        _user32.TranslateMessage(ctypes.byref(message))
        _user32.DispatchMessageW(ctypes.byref(message))
    _push_look["glow"] = ()
    for window in (shade, *glow):
        if window:
            _user32.DestroyWindow(window)
    _gdi32.DeleteObject(font)


def _agent_screen_push_way():
    """What push_screen's question tells the user will happen on Yes, and the Store app it is about: (the
    app kept off the user's screen that is in front on the Agent screen, or None; the sentence). Such an
    app comes to them (_agent_screen_push_app); else their screen goes to the Agent screen."""
    from ...agent_screen.windows import service as screen
    app = screen.parked_front()
    if app:
        return app, (f"{screen.store_title(app)} comes onto your screen for it: click the white button at the "
                     "bottom once you are done.")
    return None, "Take the screen, and click the white button at the bottom there once you are done."


def _agent_screen_push(app=None, stop_event=None):
    """push_screen, after the user's Yes: their real screen goes to the agent's desktop, on every monitor, and
    they work there with their own mouse and keyboard. The main monitor's edges glow there as in Full
    control. A white button at the bottom middle of the main monitor, with lines that change, brings their
    own screen back at a click, and so does Ctrl+Alt+Backspace there. It returns once they are back: a
    screen of Windows' own that comes in between (the lock screen, an admin prompt) is waited out. Nothing
    is switched unless the button is on show and the guard is up (_agent_screen_push_guard). Raises
    _NotDone, with the user's own screen on, when it could not be done.
    `app` (_agent_screen_push_way): the Store app that was in front there when the user was asked. That app
    goes to them instead, on their own screen (_agent_screen_push_app); `stop_event` ends that visit too."""
    from ...agent_screen.windows import service as screen
    if screen.parked_front() != app:
        raise _NotDone("the app that was in front there when the user was asked is not in front any more")
    if app:
        return _agent_screen_push_app(app, stop_event)
    home = _user32.OpenDesktopW("Default", 0, False, 0x0100)                     # the right to switch back to it
    desk = _user32.OpenDesktopW(_AGENT_SCREEN_DESKTOP, 0, False, 0x10000000)
    done_name = f"AutoCuaPushScreen-{os.getpid()}-{time.monotonic_ns()}"
    done = _kernel32.CreateEventW(None, True, False, done_name)                  # set once the visit is over
    ready, state, thread, switched = threading.Event(), {"ok": False, "error": "", "hwnd": None}, None, False
    try:
        if not home or not desk or not done:
            raise _NotDone("the second desktop is not there" if home and done else "Windows refused what the switch needs")
        thread = threading.Thread(target=_agent_screen_push_button, args=(desk, ready, state), name="autocua-push",
                                  daemon=True)
        thread.start()
        ready.wait(15)
        if not state["ok"]:
            raise _NotDone("the button that brings the user back could not be shown there"
                           + (f" ({state['error']})" if state["error"] else ""))
        if not _agent_screen_push_guard(done_name):
            raise _NotDone("the guard that brings the user's screen back could not be started")
        if not _user32.SwitchDesktop(desk):
            raise _NotDone("Windows did not switch the screen: " + ctypes.FormatError(ctypes.get_last_error()))
        switched = True
        logger.info("push_screen: the user's screen is on the Agent screen")
        thread.join()                               # till the user presses the button there
    finally:
        back = bool(home) and _agent_screen_wait(3.0, lambda: _user32.SwitchDesktop(home))
        if switched and not back:       # a screen of Windows' own is on: Windows puts the agent's desktop back after
            logger.warning("push_screen: the user's own screen is not back yet: trying on")     # it (measured), so
            while not _user32.SwitchDesktop(home):                                  # this goes on, the guard still up
                time.sleep(0.2)
            back = True
        if thread is not None and thread.is_alive():        # not switched: the button goes
            if state["hwnd"]:
                _user32.PostMessageW(state["hwnd"], _WM_CLOSE, 0, 0)
            thread.join(5)
        if done:
            _kernel32.SetEvent(done)                # the guard ends
            _kernel32.CloseHandle(done)
        if home:
            _user32.CloseDesktop(home)
        if desk:
            _agent_screen_wait(0.2, lambda: _user32.CloseDesktop(desk))     # closes once the button's thread is gone
        if home and not back:
            logger.error("push_screen: the user's own screen could not be put back")


def _agent_screen_push_app(hwnd, stop_event=None):
    """push_screen, after the user's Yes, while a Store app kept off the user's screen is in front on the
    Agent screen (agent_screen/windows/service.py): that app is not on the agent's desktop, so the user
    would not find it there. It comes onto their own screen instead, in front (parked_lend), and they work
    in it with their own mouse and keyboard. The same white button, at the bottom middle of their main
    monitor, sends it back to the Agent screen at a click, and so does Ctrl+Alt+Backspace
    (parked_take_back). The visit is over, too, when they close the app, or press Stop. No screen is
    switched, so there is nothing to guard. It returns once the app is back. Raises _NotDone, with the app
    where it was, when it could not be done."""
    from ...agent_screen.windows import service as screen
    title = screen.store_title(hwnd) or "The app"
    ready, state = threading.Event(), {"ok": False, "error": "", "hwnd": None}
    thread = threading.Thread(target=_agent_screen_push_button, args=(None, ready, state, f"{title} is on your screen"),
                              name="autocua-push", daemon=True)
    thread.start()
    ready.wait(15)
    try:
        if not state["ok"]:             # first the way back, then the app: as the screen is switched
            raise _NotDone("the button that sends the app back could not be shown"
                           + (f" ({state['error']})" if state["error"] else ""))
        if not screen.parked_lend(hwnd):
            raise _NotDone(f"{title} has closed")
        logger.info(f"push_screen: {title} is on the user's own screen")
        while thread.is_alive():        # till the user presses the button
            thread.join(0.1)
            if not screen.parked_is(hwnd) or (stop_event is not None and stop_event.is_set()):
                break
    finally:
        if thread.is_alive():           # the app closed, Stop, or a fault: the button goes
            if state["hwnd"]:
                _user32.PostMessageW(state["hwnd"], _WM_CLOSE, 0, 0)
            thread.join(5)
        screen.parked_take_back(hwnd)


# ---- The watchdog: a port of the Mac's (watchdog in mac/controller/view.py). The tools of a step run one after
# another, and one can move the element the next one presses on (a part of the page opens, the page scrolls), or
# leave something on top of it (a list that opens). So before a later tool of a step presses on an element, the
# element is looked at live, through UI Automation: ControllerService.watchdog, below.

_WATCHED = ("left_click", "right_click", "input")       # the tools that press on an element, by its id
# The tools after which a later one of the same step is looked at: they work on the screen, run a command, or wait.
_MOVES_THE_SCREEN = ("left_click", "right_click", "input", "typewrite", "hotkey", "scroll", "ground_click",
                     "ground_drag", "switch_app", "shell", "wait")
_LOOK_UP = 30           # what holds the thing at a point is asked that far up at most


def _box(rect):
    """A rectangle of any kind as (left, top, right, bottom)."""
    return (rect.left, rect.top, rect.right, rect.bottom)


def frame_now(element):
    """The box of a scanned element now, as (left, top, right, bottom). None when it is gone, or has no size."""
    try:
        box = _box(element.rectangle())
    except Exception:
        return None
    return box if box[2] > box[0] and box[3] > box[1] else None


def _runtime_id(element):
    """UI Automation's runtime id of a scanned element (pywinauto's wrapper, of either scan): what tells it
    from every other one. None when it gives none."""
    try:
        raw = getattr(element.element_info, "element", None)
        if raw is None:                             # of the Win32 scan: it is a window
            from pywinauto.uia_defines import IUIA
            raw = IUIA().iuia.ElementFromHandle(element.handle)
        return tuple(raw.GetRuntimeId() or ()) or None
    except Exception:
        return None


def _named_at(uia, api, cache, x, y, until=None):
    """What UI Automation names as the thing at the point (x, y) of the screen, and what holds it, the innermost
    first: (runtime id, box, kind, name) of each, up to the one with the runtime id `until`. Nothing when
    nothing answers there."""
    named = []
    try:
        element, walker = uia.ElementFromPointBuildCache(api.tagPOINT(int(x), int(y)), cache), uia.RawViewWalker
        while element and len(named) < _LOOK_UP:
            named.append((tuple(element.GetRuntimeId() or ()), _box(element.CachedBoundingRectangle),
                          element.CachedControlType, element.CachedName or ""))
            if named[-1][0] == until:
                break
            element = walker.GetParentElementBuildCache(element, cache)
    except Exception:           # it went away while it was asked
        pass
    return named


class ControllerService:
    def __init__(self, stop_event=None):
        """Initialize the Controller Service"""
        self.elements_mapping = {}  # Will store {index: element_info}
        self.application_name = ""  # Current application name for typing mode detection
        self.stop_event = stop_event
        # True on the Agent screen (ControllerView.control): the agent works on a
        # desktop of its own (agent_screen/windows), the tools below act there,
        # and the user's keys and buttons are never touched.
        self.agent_screen = False
        self._step, self._takes = None, {}      # the watchdog's: the step it looks at, and what it noted before it

    def release_all_inputs(self):
        """Emergency release all hardware inputs (keyboard + mouse) via both Interception and pyautogui.
        Not on the Agent screen: the keys held down then are the user's."""
        if self.agent_screen:
            return
        kernel_release()
        try:
            for key in ['shift', 'ctrl', 'alt', 'shiftleft', 'shiftright', 'ctrlleft', 'ctrlright', 'altleft', 'altright']:
                pyautogui.keyUp(key)
            pyautogui.mouseUp(button='left')
            pyautogui.mouseUp(button='right')
            logger.info("Emergency release: all inputs released via pyautogui")
        except Exception as e:
            logger.error(f"pyautogui emergency release failed: {e}")
    
    def _move_mouse_smoothly(self, target_x, target_y):
        """Move mouse smoothly to target position"""
        current_x, current_y = win32api.GetCursorPos()
        
        # Ultra-fast animation with 10 steps
        steps = 10
        for i in range(steps + 1):
            progress = i / steps
            x = int(current_x + (target_x - current_x) * progress)
            y = int(current_y + (target_y - current_y) * progress)
            win32api.SetCursorPos((x, y))
            time.sleep(0.001)  # 1ms between steps

    def _get_click_coords_for_element(self, element_info):
        """
        Determine optimal click coordinates based on element visibility.
        Full elements: pixel centroid on full rect (avoids dead space).
        Partial elements: pixel centroid on visible_rect + adaptive safety clamp
        (keeps click away from clipping edges while guaranteeing it stays inside).
        
        Args:
            element_info: Dictionary containing element, rect, visible_rect, visibility
            
        Returns:
            tuple: (x, y) absolute screen coordinates for optimal click
        """
        visibility = element_info.get('visibility', 'full')
        
        if visibility.startswith('partial'):
            # Use visible portion for analysis
            rect = element_info.get('visible_rect') or element_info['rect']
            
            width = rect.right - rect.left
            height = rect.bottom - rect.top
            
            # Pixel centroid: finds content, avoids dead space
            centroid_x, centroid_y = self._find_click_point(rect)
            
            # Geometric center: safest point, farthest from all edges
            center_x = rect.left + width // 2
            center_y = rect.top + height // 2
            
            # Blend 50/50: content-aware but edge-safe
            click_x = int(0.5 * center_x + 0.5 * centroid_x)
            click_y = int(0.5 * center_y + 0.5 * centroid_y)
            
            # Adaptive safety margin: min(10px, 25% of dimension)
            margin_x = min(10, width // 4)
            margin_y = min(10, height // 4)
            
            # Calculate safe bounds (always inside visible_rect)
            safe_left = rect.left + margin_x
            safe_right = rect.right - 1 - margin_x
            safe_top = rect.top + margin_y
            safe_bottom = rect.bottom - 1 - margin_y
            
            # If element too small for margin, collapse to center
            if safe_left > safe_right:
                safe_left = safe_right = rect.left + width // 2
            if safe_top > safe_bottom:
                safe_top = safe_bottom = rect.top + height // 2
            
            # Clamp into safe zone
            click_x = max(safe_left, min(click_x, safe_right))
            click_y = max(safe_top, min(click_y, safe_bottom))
            
            return (click_x, click_y)
        else:
            # Full visibility - pixel centroid on full rect
            rect = element_info['rect']
            return self._find_click_point(rect)

    def _find_click_point(self, rect):
        """
        Analyze element pixels to find optimal click point.
        Uses mode (most common color) as background, finds content cluster centroid.
        Works for both normal and Interception-based clicks.
        
        Args:
            rect: Element rectangle with left, top, right, bottom
            
        Returns:
            tuple: (x, y) absolute screen coordinates for optimal click
        """
        try:
            width = rect.right - rect.left
            height = rect.bottom - rect.top
            
            # Too small - just use center
            if width < 5 or height < 5:
                return (rect.left + width // 2, rect.top + height // 2)
            
            # Capture element region from screen
            img = ImageGrab.grab(bbox=(rect.left, rect.top, rect.right, rect.bottom))
            pixels = np.array(img)
            
            # Convert to grayscale for faster processing
            if len(pixels.shape) == 3:
                gray = np.mean(pixels, axis=2).astype(np.uint8)
            else:
                gray = pixels
            
            # Find mode (most common color = background)
            flat = gray.flatten()
            counts = np.bincount(flat, minlength=256)
            background_color = np.argmax(counts)
            
            # Create mask of non-background pixels (with tolerance)
            tolerance = 15
            mask = np.abs(gray.astype(np.int16) - background_color) > tolerance
            
            # If mask is empty or nearly full, use center
            mask_ratio = np.sum(mask) / mask.size
            if mask_ratio < 0.01 or mask_ratio > 0.95:
                return (rect.left + width // 2, rect.top + height // 2)
            
            # Find coordinates of content pixels
            y_coords, x_coords = np.where(mask)
            
            if len(x_coords) == 0:
                return (rect.left + width // 2, rect.top + height // 2)
            
            # Calculate centroid of content
            centroid_x = int(np.mean(x_coords))
            centroid_y = int(np.mean(y_coords))
            
            # Convert to absolute screen coordinates
            abs_x = rect.left + centroid_x
            abs_y = rect.top + centroid_y
            
            return (abs_x, abs_y)
            
        except Exception as e:
            logger.warning(f"Smart click detection failed: {str(e)}, using center")
            # Fallback to center
            center_x = rect.left + (rect.right - rect.left) // 2
            center_y = rect.top + (rect.bottom - rect.top) // 2
            return (center_x, center_y)

    def _interception_mouse_click(self, target_x, target_y, click_type="left"):
        """
        Perform mouse click using Interception driver for UIPI-protected windows.
        
        Args:
            target_x: X coordinate to click
            target_y: Y coordinate to click
            click_type: "left", "right", or "double"
        
        Returns:
            bool: True if successful, False otherwise
        """
        try:
            if self.stop_event and self.stop_event.is_set():
                logger.info("Interception mouse click skipped — stop_event set")
                return False
            
            logger.info(f"🔧 Using Interception for {click_type} click at ({target_x}, {target_y})")

            from .tool.kernel_input import ensure_attached
            if not ensure_attached():
                logger.error("Interception could not be attached for mouse click")
                return False

            ctx = Interception()
            if not ctx.valid:
                logger.error("Interception driver not installed!")
                return False
            
            from .tool.kernel_input import mouse_device
            mouse = mouse_device(ctx)
            
            try:
                # Get virtual screen dimensions
                v_x = win32api.GetSystemMetrics(76)
                v_y = win32api.GetSystemMetrics(77)
                v_width = win32api.GetSystemMetrics(78)
                v_height = win32api.GetSystemMetrics(79)
                
                # Get primary monitor dimensions
                p_width = win32api.GetSystemMetrics(0)
                p_height = win32api.GetSystemMetrics(1)

                # Determine mapping strategy
                # If target is on primary monitor, map to primary monitor (0-65535 = Primary)
                # This fixes the issue where driver maps 0-65535 to primary but we calculated for virtual
                if 0 <= target_x < p_width and 0 <= target_y < p_height:
                    use_virtual_flag = False
                    abs_x = int((target_x / p_width) * 65535)
                    abs_y = int((target_y / p_height) * 65535)
                else:
                    # Target is on secondary monitor, must use virtual desktop mapping
                    use_virtual_flag = True
                    abs_x = int(((target_x - v_x) / v_width) * 65535)
                    abs_y = int(((target_y - v_y) / v_height) * 65535)

                # Step 1: Move mouse to position (absolute)
                # MouseStroke signature: (flags, button_flags, button_data, x, y)
                # Found via debug inspection: (flags: 'int', button_flags: 'int', button_data: 'int', x: 'int', y: 'int')
                
                flags = INTERCEPTION_MOUSE_MOVE_ABSOLUTE
                if use_virtual_flag:
                    flags |= INTERCEPTION_MOUSE_VIRTUAL_DESKTOP
                    
                # Arg 1: flags (Movement)
                # Arg 2: button_flags (Clicking)
                # Arg 3: button_data (Rolling)
                ctx.send(mouse, MouseStroke(flags, 0, 0, abs_x, abs_y))
                time.sleep(0.05)
                
                # Step 2: Click at current position (no movement, x=0, y=0)
                if click_type == "left":
                    # flags=0 (Relative/Keep), button_flags=LeftDown
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_LEFT_BUTTON_DOWN, 0, 0, 0))
                    time.sleep(0.05)
                    # flags=0, button_flags=LeftUp
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_LEFT_BUTTON_UP, 0, 0, 0))
                    
                elif click_type == "right":
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_RIGHT_BUTTON_DOWN, 0, 0, 0))
                    time.sleep(0.05)
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_RIGHT_BUTTON_UP, 0, 0, 0))
                    
                elif click_type == "double":
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_LEFT_BUTTON_DOWN, 0, 0, 0))
                    time.sleep(0.05)
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_LEFT_BUTTON_UP, 0, 0, 0))
                    time.sleep(0.1)
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_LEFT_BUTTON_DOWN, 0, 0, 0))
                    time.sleep(0.05)
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_LEFT_BUTTON_UP, 0, 0, 0))
                
                time.sleep(0.05)
                
            finally:
                # Only release buttons that were actually pressed
                if click_type == "left":
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_LEFT_BUTTON_UP, 0, 0, 0))
                elif click_type == "right":
                    ctx.send(mouse, MouseStroke(0, INTERCEPTION_MOUSE_RIGHT_BUTTON_UP, 0, 0, 0))
                # Remove the unconditional RIGHT_BUTTON_UP
                time.sleep(0.1)
                del ctx
                from .tool.kernel_input import release_when_idle
                release_when_idle()
            
            logger.info(f"✅ Interception {click_type} click successful")
            return True
            
        except Exception as e:
            logger.error(f"❌ Interception mouse click failed: {str(e)}")
            return False
        
    def _escape_for_type_keys(self, text):
        """
        Escape special characters for pywinauto's type_keys method.
        
        pywinauto interprets these characters as control sequences:
        - ( ) for grouping
        - ^ for Ctrl
        - + for Shift
        - % for Alt
        - ~ for Enter
        - { } for special keys
        
        This method wraps them in curly braces to type them literally.
        
        Args:
            text (str): The text to escape
            
        Returns:
            str: Escaped text safe for type_keys
        """
        special_chars = {
            '(': '{(}',
            ')': '{)}',
            '{': '{{}',
            '}': '{}}',
            '^': '{^}',
            '+': '{+}',
            '%': '{%}',
            '~': '{~}',
        }
        result = ''
        for char in text:
            result += special_chars.get(char, char)
        return result
    
    def set_elements(self, elements_mapping, application_name=""):
        """
        Set the elements mapping from scanner
        
        Args:
            elements_mapping (dict): Dictionary with index as key and element info as value
                                   element_info contains 'element' (pywinauto element) and 'rect' (position)
            application_name (str): Current application name for typing mode detection
        """
        self.elements_mapping = elements_mapping
        self.application_name = application_name
        logger.info(f"Controller received {len(self.elements_mapping)} elements for '{application_name}'")
        
    # ---- The watchdog (the note above the class): watchdog is called before every tool of a step.

    def watchdog(self, actions, place):
        """The tools of a step run one after another. One before `actions[place]` can have moved the element
        that this one presses on (a part of the page opened, the page scrolled), or left something on top of it
        (a list that is open now). So right before a later tool of a step presses on an element, the element is
        looked at live, through UI Automation, until a press lands on it:
          - it stands, or moves so slowly that the press stays on it;
          - it is what UI Automation names at the place of the press, or it holds that. What took a press there
            before the step began (_note_places) will do after 0.6 s: a link laid over it stays, a list that
            closes is gone by then. Where nothing was named, it goes after 0.3 s.
        After 1 s nothing more is waited for. Only left_click, right_click and input press on an element: a
        key, typed text, a scroll and the two ground tools are not looked at, and neither is the first tool of
        a step: the scan is fresh then.

        Gives None, or the result of a tool that is not to run: its element is out of view or covered by now,
        and a press would land on something else. So is one that is gone (the Mac's own tools see to that one
        themselves; click here would press where it was not). When the look itself cannot be made, the tool
        runs as before."""
        kinds = [action.get("type") for action in actions]
        looked_at = [self._watched(action) if any(kind in _MOVES_THE_SCREEN for kind in kinds[:n]) else None
                     for n, action in enumerate(actions)]
        if actions is not self._step:           # the first tool of the step: nothing ran before it
            self._step, self._takes = actions, {}
            later = [found for found in looked_at[place + 1:] if found]
            if later:
                self._look(lambda ask: self._note_places(ask, later))
            return None
        if not looked_at[place]:
            return None
        return self._look(lambda ask: self._watch(ask, *looked_at[place], kinds[place]))

    def _watched(self, action):
        """What a tool call presses on by its id, for the watchdog: (the id, what the scan holds of the
        element, True when the press goes to the middle of it: input's on your screen). None for a tool that
        presses on no element, and for an element that is not looked at: one with no object on your screen
        (it is clicked at its place of the scan), one the scan found hidden (the tool says so itself), and one
        of a Store app kept off the user's screen (it is pressed in that app, _agent_screen_parked_click)."""
        info = self.elements_mapping.get(str(action.get("id"))) if action.get("type") in _WATCHED else None
        if not info or info.get('rect') is None or info.get("parked") or info.get('visibility') == 'hidden' or (
                info.get('element') is None and not self.agent_screen):
            return None
        return str(action.get("id")), info, action.get("type") == "input" and not self.agent_screen

    def _look(self, work):
        """work(ask) with UI Automation ready, where ask(x, y, until) is _named_at; what it gives. On the Agent
        screen it runs on a thread that has joined the second desktop. None when the look cannot be made."""
        def ready(uia, api):
            cache = uia.CreateCacheRequest()
            for read_too in (30001, 30003, 30005):      # box, kind, name
                cache.AddProperty(read_too)
            cache.TreeFilter = uia.RawViewCondition
            return work(lambda x, y, until=None: _named_at(uia, api, cache, x, y, until))

        try:
            if self.agent_screen:
                return _on_second_desktop(lambda: _agent_screen_parked_uia(ready))
            from pywinauto.uia_defines import IUIA
            return ready(IUIA().iuia, IUIA().UIA_dll)
        except Exception as e:
            logger.warning(f"watchdog: the look could not be made ({e})")
            return None

    def _look_at(self, ask, info, middle, own=None, inside=None):
        """One look at an element of the scan: its box now (None: it is gone), what UI Automation names at the
        point a press on it goes to, with what holds that (_named_at), and, kept from one look to the next,
        `own`, its runtime id, and `inside`, where in its box the press goes.
        On your screen the element itself is asked where it is, and the press goes where its tool puts it: the
        middle of its box for input (`middle`), else the point click finds in it. An element of the Agent
        screen holds no object: it is pressed at the middle of its box of the scan, and it is what is named
        there, or what holds that, with its kind, its name and a box that holds that one."""
        element, rect = info.get('element'), _box(info['rect'])
        if element is None:
            x, y = (rect[0] + rect[2]) // 2, (rect[1] + rect[3]) // 2
            named = ask(x, y, own)
            if own is None:
                from ..tree.element import _AGENT_SCREEN_KINDS
                own = next((rid for rid, box, kind, name in named
                            if rid and name == info.get('name') and _AGENT_SCREEN_KINDS.get(kind, "Other") == info.get('type')
                            and box[0] <= rect[0] + 2 and box[1] <= rect[1] + 2
                            and box[2] >= rect[2] - 2 and box[3] >= rect[3] - 2), None)
            return next((box for rid, box, _, _ in named if rid == own), rect), named, own, inside
        at = frame_now(element)
        if at is None:
            return None, [], own, inside
        own = own or _runtime_id(element)
        if inside is None and not middle:
            x, y = self._get_click_coords_for_element(info)
            inside = (x - rect[0], y - rect[1])
        dx, dy = inside or ((at[2] - at[0]) // 2, (at[3] - at[1]) // 2)
        return at, ask(at[0] + max(0, min(dx, at[2] - at[0] - 1)),
                       at[1] + max(0, min(dy, at[3] - at[1] - 1)), own), own, inside

    def _note_places(self, ask, later):
        """Before the first tool of a step: what takes a press at the place of each element that a later one
        presses on, for the watchdog to look for there later: the element, when it is named there, else what
        is named in its place (a link laid over it, the page). 0.3 s at most. Chrome, Edge and Electron apps
        can answer from the boxes alone first: when it is not the element that is named, it is asked again two
        frames later, twice at most."""
        late = time.monotonic() + 0.3
        for i, info, middle in later:
            own = inside = None
            for rest in (0.0, 0.03, 0.03) if (i, middle) not in self._takes else ():
                if time.monotonic() > late:
                    break
                time.sleep(rest)
                at, named, own, inside = self._look_at(ask, info, middle, own, inside)
                if at is None:
                    break
                there = own is not None and any(rid == own for rid, *_ in named)
                self._takes[(i, middle)] = (own if there else (named[0][0] or None) if named else None, own, inside)
                if there:
                    break

    def _watch(self, ask, i, info, middle, action):
        """The look of the watchdog at one element, right before the tool `action` presses on it. Gives None,
        or the result of a tool that is not to run (watchdog)."""
        takes, own, inside = self._takes.get((i, middle), (None, None, None))
        began, seen, since, there, still = time.monotonic(), None, 0.0, False, False
        while not (self.stop_event and self.stop_event.is_set()):
            at, named, own, inside = self._look_at(ask, info, middle, own, inside)
            now = time.monotonic()
            if at and own is None and info.get('element') is not None:
                return None                     # it cannot be told from the others: the tool runs as before
            there = bool(at) and own is not None and any(rid == own for rid, *_ in named)
            still = bool(at) and not there and (
                takes is None or (takes != own and any(rid == takes for rid, *_ in named)))
            near = min(10, (at[2] - at[0]) / 4, (at[3] - at[1]) / 4) if at else 0
            if not at or seen is None or max(abs(at[0] - seen[0]), abs(at[1] - seen[1])) > near:
                seen, since = at, now
            elif now - since >= 0.03 and (there or (still and now - began >= (0.3 if takes is None else 0.6))):
                break
            if now - began > 1.0:
                there = there or still or (bool(at) and self._nothing_new_over(info, at, named))
                break
            time.sleep(0.005)
        if self.stop_event and self.stop_event.is_set():
            self.release_all_inputs()
            return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
        if not (there or still):
            return {"status": "error", "action": action, "index": i,
                    "message": f"Element {i} is not in view any more: the tools before it scrolled it away or "
                               "covered it. Nothing was done on it. Scroll to make it visible first."}
        return None

    def _nothing_new_over(self, info, at, named):
        """True when the element stands where the scan had it, and what takes a press on it there was on the
        screen at the scan too (it has the box of another element of the scan), or is not named: no tool of
        this step covered it."""
        boxes = {_box(other['rect']) for other in self.elements_mapping.values()
                 if other is not info and other.get('rect') is not None}
        return not named or (at == _box(info['rect']) and named[0][1] in boxes)

    def click(self, index):
        """
        Click on element by index using pywinauto's native click (live coordinates)
        
        Args:
            index (str): The element index to click
            
        Returns:
            dict: Result of click operation
        """
        try:
            index = str(index)  # Ensure index is string
            
            if index not in self.elements_mapping:
                return {
                    "status": "error", 
                    "action": "click",
                    "index": index,
                    "message": f"Element index {index} not found"
                }
            
            element_info = self.elements_mapping[index]
            element = element_info['element']
            
            # Agent screen: the click is made on the agent's own desktop, at the element's
            # place. It never reaches the code below, which moves the user's mouse.
            if self.agent_screen:
                return self._click_on_agent_screen(index, 1)

            # OCR_TEXT: no pywinauto element, use coordinate-based click
            if element is None:
                click_x, click_y = self._find_click_point(element_info['rect'])
                self._move_mouse_smoothly(click_x, click_y)
                time.sleep(0.05)
                pyautogui.click(click_x, click_y)
                time.sleep(1.0)
                return {"status": "success", "action": "click", "index": index, "element_name": element_info.get('name', 'Unknown')}
            
            # Check if element is hidden (not clickable)
            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {
                    "status": "error",
                    "action": "click",
                    "index": index,
                    "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."
                }
            
            # For partial elements, try InvokePattern first (no mouse, no coordinates)
            # Falls back to coordinate click if element doesn't support invoke
            if visibility.startswith('partial'):
                try:
                    import comtypes.client
                    _UIA_module = comtypes.client.GetModule("UIAutomationCore.dll")
                    raw_element = element.element_info.element
                    invoke_raw = raw_element.GetCurrentPattern(10000)  # UIA_InvokePatternId
                    if invoke_raw:
                        invoke_iface = invoke_raw.QueryInterface(_UIA_module.IUIAutomationInvokePattern)
                        invoke_iface.Invoke()
                        print(f"✅ InvokePattern clicked element {index} (visibility={visibility})")
                        time.sleep(1.0)
                        return {
                            "status": "success",
                            "action": "click",
                            "index": index,
                            "element_name": element_info.get('name', 'Unknown'),
                            "method": "invoke"
                        }
                except Exception:
                    pass  # No invoke support, fall through to coordinate click
            
            # Try native pywinauto click first (uses live coordinates)
            try:
                # Get fresh element rectangle (live position)
                current_rect = element.rectangle()
                
                # Get optimal click point using pixel analysis on appropriate rect
                click_x, click_y = self._get_click_coords_for_element(element_info)
                
                # Convert absolute coords to relative coords within element
                # Use original rect for offset calculation (pixel analysis was done on it)
                orig_rect = element_info['rect']
                rel_x = click_x - orig_rect.left
                rel_y = click_y - orig_rect.top
                
                # Clamp to current element bounds
                elem_width = current_rect.right - current_rect.left
                elem_height = current_rect.bottom - current_rect.top
                rel_x = max(0, min(rel_x, elem_width - 1))
                rel_y = max(0, min(rel_y, elem_height - 1))
                    
                # Use pywinauto's native click with relative coords (fetches live position internally)
                element.click_input(coords=(rel_x, rel_y))
                
                logger.info(f"Clicked element {index} at relative coords ({rel_x}, {rel_y})")
                
            except Exception as click_error:
                error_str = str(click_error)
                # Check if this is a UIPI/privilege error
                if "SetCursorPos" in error_str or "Cannot create a file" in error_str:
                    logger.warning(f"Normal click blocked by UIPI, trying Interception fallback...")
                    
                    # For Interception, get fresh absolute coords
                    try:
                        current_rect = element.rectangle()
                        abs_x = current_rect.left + rel_x
                        abs_y = current_rect.top + rel_y
                    except:
                        # Fallback to original calculated coords
                        abs_x, abs_y = self._get_click_coords_for_element(element_info)
                    
                    if not self._interception_mouse_click(abs_x, abs_y, "left"):
                        return {
                            "status": "error",
                            "action": "click",
                            "index": index,
                            "message": "Click failed: UIPI blocked and Interception fallback failed"
                        }
                else:
                    raise click_error
            
            # Wait 1 second after click to let UI update
            time.sleep(1.0)
            
            return {
                "status": "success",
                "action": "click", 
                "index": index,
                "element_name": element_info.get('name', 'Unknown')
            }
            
        except Exception as e:
            logger.error(f"Error clicking element {index}: {str(e)}")
            return {
                "status": "error",
                "action": "click",
                "index": index,
                "message": str(e)
            }
    
    def _paste_text(self, text, element=None):
        """Insert `text` verbatim via the clipboard (Ctrl+V).

        The insertion path for `input` (every value) and for multi-line
        `typewrite` content. The whole string lands at once instead of ~50 ms
        per keystroke, every character arrives verbatim (no type_keys escaping,
        nothing dropped for a layout without the key), and code editors that
        auto-indent on Enter (CodeMirror/Colab, Monaco) don't compound the
        indentation already present in `text`. Typing char-by-char sends each
        newline as an Enter keypress and the editor stacks its own indentation
        on top of the value's leading spaces — a 4→8→12-space cascade. Pasting
        inserts the exact characters with no auto-indent.

        `element` (a pywinauto wrapper) targets the paste at a specific control;
        when None, Ctrl+V is sent to the focused location.

        The clipboard itself goes through ctypes rather than pyperclip, which
        fixes the same four things the macOS side did:
          * every format the user had copied (an image, a file copied in
            Explorer, rich text) is saved and put back, not only plain text;
          * the value is marked no-history, so Win+V, the cloud clipboard and
            clipboard managers skip it — a pasted password included;
          * the old clipboard goes back only once the app has read the value.
            An app reads the clipboard when it gets round to handling the
            paste, and a busy web page or Office can take longer than a
            fraction of a second, which used to paste the OLD clipboard. With
            `element`, the app has read it as soon as the element shows the
            text. Where that cannot be seen (no element, a password field, a
            field that changes what it gets or showed this text before), it is
            0.8 s after Ctrl+V, longer for long text;
          * if something else wrote the clipboard while the paste was in
            flight (the user copied something), it is left alone.

        Raises _ClipboardUnavailable, before any key is sent, when the value
        cannot be put on the clipboard; the user's clipboard is put back first.
        """
        saved, emptied = None, False
        try:
            with _own_clipboard():
                saved = _save_clipboard()
                _user32.EmptyClipboard()
                emptied = True
                _write_clipboard_format(win32con.CF_UNICODETEXT,
                                        text.encode("utf-16-le") + b"\x00\x00")
                for name in _NO_HISTORY_FORMATS:
                    _write_clipboard_format(_user32.RegisterClipboardFormatW(name),
                                            b"\x00\x00\x00\x00")
            ours = _user32.GetClipboardSequenceNumber()
        except _ClipboardUnavailable:
            if emptied:
                _restore_clipboard(saved)
            raise
        except Exception as e:
            if emptied:
                _restore_clipboard(saved)
            raise _ClipboardUnavailable(str(e)) from e

        # What the element shows before the paste, to see the text arrive in it.
        wanted = text.replace("\r\n", "\n").replace("\r", "\n")
        before = _field_text(element, len(text)) if element is not None else None
        time.sleep(0.05)
        if element is not None:
            element.type_keys('^v', with_spaces=True)
        else:
            pyautogui.hotkey('ctrl', 'v')
        held = max(0.8, len(text) * 0.005)
        if before is None or wanted in before:
            time.sleep(held)
        else:
            # The app has read the clipboard once the element shows the text.
            end = time.monotonic() + held
            while time.monotonic() < end and wanted not in (_field_text(element, len(text)) or ""):
                time.sleep(0.02)

        # Put the user's clipboard back, unless something else wrote to it
        # meanwhile (the user copied something during the paste).
        try:
            if _user32.GetClipboardSequenceNumber() == ours:
                _restore_clipboard(saved)
        except Exception:
            pass

    def input(self, index, value):
        """
        Input text into element by index: click it, clear it, then insert the
        value whole through the clipboard (keystrokes only when the clipboard
        itself is unavailable — see below).

        Args:
            index (str): The element index to input into
            value (str): The text to input

        Returns:
            dict: Result of input operation
        """
        try:
            index = str(index)  # Ensure index is string
            
            if index not in self.elements_mapping:
                return {
                    "status": "error",
                    "action": "input",
                    "index": index,
                    "message": f"Element index {index} not found"
                }
            
            element_info = self.elements_mapping[index]
            element = element_info['element']

            # Agent screen: the same input on the agent's own desktop (_input_on_agent_screen). It never reaches
            # the code below, which uses the user's mouse, keyboard and clipboard.
            if self.agent_screen:
                return self._input_on_agent_screen(index, value)
            
            # Check if element is hidden (not interactable)
            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {
                    "status": "error",
                    "action": "input",
                    "index": index,
                    "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."
                }
            
            # Click to focus using pywinauto's native click (handles coordinate updates internally)
            element.click_input()
            time.sleep(0.1)
            
            # Clear existing content using element.type_keys (targets specific element)
            element.type_keys('^a', with_spaces=True)  # Ctrl+A to select all
            time.sleep(0.05)
            element.type_keys('{BACKSPACE}', with_spaces=True)  # Backspace to delete
            time.sleep(0.05)
            
            # The value is INSERTED whole through the clipboard (Ctrl+V into the
            # element) — single-line and multi-line alike, from the first
            # character. One paste lands in a fixed ~0.4 s where keystrokes cost
            # ~50 ms each, every character arrives verbatim (no type_keys
            # escaping, no dropped non-ASCII), and auto-indenting editors don't
            # compound the indentation already in `value` (see _paste_text).
            # This replaced the per-app "slow typing" list: Notepad, cmd and
            # PowerShell all take a Ctrl+V paste (verified on Windows 11 —
            # conhost and Windows Terminal both bind it). Keystrokes remain only
            # as the fallback when the clipboard itself can't be used (another
            # process holds it open — pyperclip gives up after its retries).
            value = "" if value is None else str(value)
            pasted = False
            if value:
                if self.stop_event and self.stop_event.is_set():
                    return {"status": "stopped", "action": "input", "message": "Stopped by user"}
                try:
                    self._paste_text(value, element=element)
                    pasted = True
                except _ClipboardUnavailable as e:
                    logger.info(f"clipboard unavailable ({e}); typing the value instead")
                    element.type_keys(self._escape_for_type_keys(value),
                                      with_spaces=True, with_newlines=True)

            logger.info(f"{'Pasted' if pasted else 'Typed'} '{value}' into element {index}")

            # A paste has landed when _paste_text is back, and the tool answers
            # at once: the loop waits before the next scan (input_wait in
            # lib.rs). Only keystrokes need the per-character settle
            # (20 ms/char, min 0.5 s).
            wait_time = 0 if pasted else max(0.5, len(value) * 0.02)
            time.sleep(wait_time)
            
            return {
                "status": "success",
                "action": "input",
                "index": index,
                "value": value,
                "element_name": element_info.get('name', 'Unknown'),
                "message": "verify yourself using Raw Vision"
            }
            
        except Exception as e:
            logger.error(f"Error inputting to element {index}: {str(e)}")
            return {
                "status": "error", 
                "action": "input",
                "index": index,
                "message": str(e)
            }

    def double_click(self, index):
        """
        Double-click on element by index using pywinauto's native double-click (live coordinates)
        
        Args:
            index (str): The element index to double-click
            
        Returns:
            dict: Result of double-click operation
        """
        try:
            index = str(index)  # Ensure index is string
            
            if index not in self.elements_mapping:
                return {
                    "status": "error", 
                    "action": "double_click",
                    "index": index,
                    "message": f"Element index {index} not found"
                }
            
            element_info = self.elements_mapping[index]
            element = element_info['element']
            
            # Agent screen: the double click is made on the agent's own desktop (see click).
            if self.agent_screen:
                return self._click_on_agent_screen(index, 2)

            # OCR_TEXT: no pywinauto element, use coordinate-based double click
            if element is None:
                click_x, click_y = self._find_click_point(element_info['rect'])
                self._move_mouse_smoothly(click_x, click_y)
                time.sleep(0.05)
                pyautogui.click(click_x, click_y, clicks=2, interval=0.05)
                time.sleep(1.0)
                return {"status": "success", "action": "double_click", "index": index, "element_name": element_info.get('name', 'Unknown')}
            
            # Check if element is hidden (not clickable)
            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {
                    "status": "error",
                    "action": "double_click",
                    "index": index,
                    "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."
                }
            
            # Try native pywinauto double-click first (uses live coordinates)
            try:
                # Get fresh element rectangle (live position)
                current_rect = element.rectangle()
                
                # Get optimal click point using pixel analysis on appropriate rect
                click_x, click_y = self._get_click_coords_for_element(element_info)
                
                # Convert absolute coords to relative coords within element
                orig_rect = element_info['rect']
                rel_x = click_x - orig_rect.left
                rel_y = click_y - orig_rect.top
                
                # Clamp to current element bounds
                elem_width = current_rect.right - current_rect.left
                elem_height = current_rect.bottom - current_rect.top
                rel_x = max(0, min(rel_x, elem_width - 1))
                rel_y = max(0, min(rel_y, elem_height - 1))
                
                # Use pywinauto's native double-click with relative coords (fetches live position internally)
                element.double_click_input(coords=(rel_x, rel_y))
                
                logger.info(f"Double-clicked element {index} at relative coords ({rel_x}, {rel_y})")
                
            except Exception as click_error:
                error_str = str(click_error)
                # Check if this is a UIPI/privilege error
                if "SetCursorPos" in error_str or "Cannot create a file" in error_str:
                    logger.warning(f"Normal double-click blocked by UIPI, trying Interception fallback...")
                    
                    # For Interception, get fresh absolute coords
                    try:
                        current_rect = element.rectangle()
                        abs_x = current_rect.left + rel_x
                        abs_y = current_rect.top + rel_y
                    except:
                        # Fallback to original calculated coords
                        abs_x, abs_y = self._get_click_coords_for_element(element_info)
                    
                    if not self._interception_mouse_click(abs_x, abs_y, "double"):
                        return {
                            "status": "error",
                            "action": "double_click",
                            "index": index,
                            "message": "Double-click failed: UIPI blocked and Interception fallback failed"
                        }
                else:
                    raise click_error
            
            # Wait 1 second after double-click to let UI update
            time.sleep(1.0)
            
            return {
                "status": "success",
                "action": "double_click", 
                "index": index,
                "element_name": element_info.get('name', 'Unknown')
            }
            
        except Exception as e:
            logger.error(f"Error double-clicking element {index}: {str(e)}")
            return {
                "status": "error",
                "action": "double_click",
                "index": index,
                "message": str(e)
            }
    
    def triple_click(self, index):
        """
        Triple-click on element by index (select entire line).
        Used primarily for OCR_TEXT elements to select the full line.
        
        Args:
            index (str): The element index to triple-click
            
        Returns:
            dict: Result of triple-click operation
        """
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {
                    "status": "error",
                    "action": "triple_click",
                    "index": index,
                    "message": f"Element index {index} not found"
                }

            element_info = self.elements_mapping[index]
            element = element_info['element']

            # Agent screen: the triple click is made on the agent's own desktop (see click).
            if self.agent_screen:
                return self._click_on_agent_screen(index, 3)

            # OCR_TEXT: no pywinauto element, use coordinate-based triple click
            if element is None:
                click_x, click_y = self._find_click_point(element_info['rect'])
                self._move_mouse_smoothly(click_x, click_y)
                time.sleep(0.05)
                pyautogui.click(click_x, click_y, clicks=3, interval=0.05)
                time.sleep(1.0)
                return {"status": "success", "action": "triple_click", "index": index, "element_name": element_info.get('name', 'Unknown')}

            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {
                    "status": "error",
                    "action": "triple_click",
                    "index": index,
                    "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."
                }

            try:
                current_rect = element.rectangle()
                click_x, click_y = self._get_click_coords_for_element(element_info)

                orig_rect = element_info['rect']
                rel_x = click_x - orig_rect.left
                rel_y = click_y - orig_rect.top

                elem_width = current_rect.right - current_rect.left
                elem_height = current_rect.bottom - current_rect.top
                rel_x = max(0, min(rel_x, elem_width - 1))
                rel_y = max(0, min(rel_y, elem_height - 1))

                abs_x = current_rect.left + rel_x
                abs_y = current_rect.top + rel_y

                self._move_mouse_smoothly(abs_x, abs_y)
                time.sleep(0.05)
                pyautogui.click(abs_x, abs_y, clicks=3, interval=0.05)

                logger.info(f"Triple-clicked element {index} at ({abs_x}, {abs_y})")

            except Exception as click_error:
                error_str = str(click_error)
                if "SetCursorPos" in error_str or "Cannot create a file" in error_str:
                    logger.warning(f"Normal triple-click blocked by UIPI, trying Interception fallback...")
                    try:
                        current_rect = element.rectangle()
                        abs_x = current_rect.left + rel_x
                        abs_y = current_rect.top + rel_y
                    except:
                        abs_x, abs_y = self._get_click_coords_for_element(element_info)

                    for i in range(3):
                        if not self._interception_mouse_click(abs_x, abs_y, "left"):
                            return {
                                "status": "error",
                                "action": "triple_click",
                                "index": index,
                                "message": "Triple-click failed: UIPI blocked and Interception fallback failed"
                            }
                        if i < 2:
                            time.sleep(0.05)
                else:
                    raise click_error

            time.sleep(1.0)

            return {
                "status": "success",
                "action": "triple_click",
                "index": index,
                "element_name": element_info.get('name', 'Unknown')
            }

        except Exception as e:
            logger.error(f"Error triple-clicking element {index}: {str(e)}")
            return {
                "status": "error",
                "action": "triple_click",
                "index": index,
                "message": str(e)
            }

    def right_click(self, index):
        """
        Right-click on element by index using pywinauto's native right-click (live coordinates)
        
        Args:
            index (str): The element index to right-click
            
        Returns:
            dict: Result of right-click operation
        """
        try:
            index = str(index)  # Ensure index is string
            
            if index not in self.elements_mapping:
                return {
                    "status": "error", 
                    "action": "right_click",
                    "index": index,
                    "message": f"Element index {index} not found"
                }
            
            element_info = self.elements_mapping[index]
            element = element_info['element']
            
            # Agent screen: the right click is made on the agent's own desktop (see click).
            if self.agent_screen:
                return self._click_on_agent_screen(index, 1, right=True)

            # OCR_TEXT: no pywinauto element, use coordinate-based right click
            if element is None:
                click_x, click_y = self._find_click_point(element_info['rect'])
                self._move_mouse_smoothly(click_x, click_y)
                time.sleep(0.05)
                pyautogui.rightClick(click_x, click_y)
                time.sleep(1.0)
                return {"status": "success", "action": "right_click", "index": index, "element_name": element_info.get('name', 'Unknown')}
            
            # Check if element is hidden (not clickable)
            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {
                    "status": "error",
                    "action": "right_click",
                    "index": index,
                    "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."
                }
            
            # Try native pywinauto right-click first (uses live coordinates)
            try:
                # Get fresh element rectangle (live position)
                current_rect = element.rectangle()
                
                # Get optimal click point using pixel analysis on appropriate rect
                click_x, click_y = self._get_click_coords_for_element(element_info)
                
                # Convert absolute coords to relative coords within element
                orig_rect = element_info['rect']
                rel_x = click_x - orig_rect.left
                rel_y = click_y - orig_rect.top
                
                # Clamp to current element bounds
                elem_width = current_rect.right - current_rect.left
                elem_height = current_rect.bottom - current_rect.top
                rel_x = max(0, min(rel_x, elem_width - 1))
                rel_y = max(0, min(rel_y, elem_height - 1))
                
                # Use pywinauto's native right-click with relative coords (fetches live position internally)
                element.right_click_input(coords=(rel_x, rel_y))
                
                logger.info(f"Right-clicked element {index} at relative coords ({rel_x}, {rel_y})")
                
            except Exception as click_error:
                error_str = str(click_error)
                # Check if this is a UIPI/privilege error
                if "SetCursorPos" in error_str or "Cannot create a file" in error_str:
                    logger.warning(f"Normal right-click blocked by UIPI, trying Interception fallback...")
                    
                    # For Interception, get fresh absolute coords
                    try:
                        current_rect = element.rectangle()
                        abs_x = current_rect.left + rel_x
                        abs_y = current_rect.top + rel_y
                    except:
                        # Fallback to original calculated coords
                        abs_x, abs_y = self._get_click_coords_for_element(element_info)
                    
                    if not self._interception_mouse_click(abs_x, abs_y, "right"):
                        return {
                            "status": "error",
                            "action": "right_click",
                            "index": index,
                            "message": "Right-click failed: UIPI blocked and Interception fallback failed"
                        }
                else:
                    raise click_error
            
            # Wait 1 second after right-click to let context menu appear
            time.sleep(1.0)
            
            return {
                "status": "success",
                "action": "right_click", 
                "index": index,
                "element_name": element_info.get('name', 'Unknown')
            }
            
        except Exception as e:
            logger.error(f"Error right-clicking element {index}: {str(e)}")
            return {
                "status": "error",
                "action": "right_click",
                "index": index,
                "message": str(e)
            }
            
    def scroll(self, index, direction):
        """
        Scroll an element in a specified direction
        
        Args:
            index (str): The element index to scroll
            direction (str): Direction to scroll ('up', 'down', 'left', 'right')
            
        Returns:
            dict: Result of scroll operation
        """
        try:
            index = str(index)  # Ensure index is string
            
            if index not in self.elements_mapping:
                return {
                    "status": "error",
                    "action": "scroll",
                    "index": index,
                    "message": f"Element index {index} not found"
                }
            
            element_info = self.elements_mapping[index]
            element = element_info['element']
            
            # For scroll, we allow scrolling even on hidden elements (to reveal them)
            # But we still use visible_rect if available for better positioning
            # Use visible_rect for partial elements, fallback to full rect if None
            rect = element_info.get('visible_rect') or element_info['rect']
            
            # Calculate center position of the element
            center_x = rect.left + (rect.right - rect.left) // 2
            center_y = rect.top + (rect.bottom - rect.top) // 2
            
            # Move mouse to the element
            self._move_mouse_smoothly(center_x, center_y)
            time.sleep(0.1)
            
            # Perform scroll based on direction
            scroll_amount = 3  # Number of scroll clicks
            
            if direction.lower() == "up":
                # Scroll up (positive scroll)
                for _ in range(scroll_amount):
                    pyautogui.scroll(120, x=center_x, y=center_y)
                    time.sleep(0.05)
            elif direction.lower() == "down":
                # Scroll down (negative scroll)
                for _ in range(scroll_amount):
                    pyautogui.scroll(-120, x=center_x, y=center_y)
                    time.sleep(0.05)
            elif direction.lower() == "left":
                # Scroll left (using horizontal scroll if supported)
                for _ in range(scroll_amount):
                    pyautogui.hscroll(-120, x=center_x, y=center_y)
                    time.sleep(0.05)
            elif direction.lower() == "right":
                # Scroll right (using horizontal scroll if supported)
                for _ in range(scroll_amount):
                    pyautogui.hscroll(120, x=center_x, y=center_y)
                    time.sleep(0.05)
            else:
                return {
                    "status": "error",
                    "action": "scroll",
                    "index": index,
                    "message": f"Invalid scroll direction: {direction}. Use 'up', 'down', 'left', or 'right'"
                }
            
            logger.info(f"Scrolled element {index} {direction} at position ({center_x}, {center_y})")
            
            # Wait briefly for UI to update
            time.sleep(0.5)
            
            return {
                "status": "success",
                "action": "scroll",
                "index": index,
                "direction": direction,
                "element_name": element_info.get('name', 'Unknown')
            }
            
        except Exception as e:
            logger.error(f"Error scrolling element {index}: {str(e)}")
            return {
                "status": "error",
                "action": "scroll",
                "index": index,
                "message": str(e)
            }
    
    def drag(self, start_x, start_y, end_x, end_y):
        """
        Drag mouse from start position to end position.
        Used for screenshot region selection and similar drag operations.
        
        Args:
            start_x, start_y: Starting coordinates
            end_x, end_y: Ending coordinates
            
        Returns:
            dict: Result of drag operation
        """
        try:
            # Move to start position
            self._move_mouse_smoothly(start_x, start_y)
            time.sleep(0.1)
            
            # Mouse down at start
            pyautogui.mouseDown(x=start_x, y=start_y)
            time.sleep(0.05)
            
            # Drag to end position (smooth movement)
            pyautogui.moveTo(end_x, end_y, duration=0.3)
            time.sleep(0.05)
            
            # Mouse up at end
            pyautogui.mouseUp(x=end_x, y=end_y)
            time.sleep(0.1)
            
            logger.info(f"Dragged from ({start_x}, {start_y}) to ({end_x}, {end_y})")
            
            return {
                "status": "success",
                "action": "drag",
                "start": (start_x, start_y),
                "end": (end_x, end_y)
            }
            
        except Exception as e:
            logger.error(f"Error dragging: {str(e)}")
            return {
                "status": "error",
                "action": "drag",
                "message": str(e)
            }

    # ---- The two tools for what has no element: ground_click and ground_drag. A point of the screenshot is
    # clicked or dragged as it is: no element is looked up, so nothing of one is checked or followed.

    def _ground_point(self, x, y):
        """A point of the screenshot, given from 0 to 1000 across it whatever its size in pixels, as the
        pixel of the screen it shows: of the Agent screen's own picture there, else of the primary screen,
        which the scan's picture is of. ValueError, in words for the model, for what is no such point."""
        try:
            x, y = float(x), float(y)
        except (TypeError, ValueError):
            raise ValueError(f"A point is two numbers from 0 to 1000, got ({x}, {y})")
        if not (0 <= x <= 1000 and 0 <= y <= 1000):
            raise ValueError(f"A point goes from 0 to 1000 across the screenshot, whatever its size in pixels, got "
                             f"({x:g}, {y:g}): divide a pixel by the picture's width (or height) and multiply by 1000")
        if self.agent_screen:
            from ...agent_screen.windows.service import agent_screen
            place = agent_screen().screen
            left, top, wide, high = place["x0"], place["y0"], place["width"], place["height"]
        else:
            left, top, wide, high = 0, 0, win32api.GetSystemMetrics(0), win32api.GetSystemMetrics(1)
        # 1000 is the last point of the screen, not the one past it
        return left + min(round(x * wide / 1000), wide - 1), top + min(round(y * high / 1000), high - 1)

    def ground_click(self, x, y, button="left", clicks=1):
        """ground_click: a click at a point of the screenshot, for what has no element: the left button one
        to three times, or the right one once. The point goes from 0 to 1000 (_ground_point). On the user's
        screen it is the click at a point that an element without an object gets (click, double_click,
        triple_click, right_click), with the real mouse; on the Agent screen it goes to the window there as
        messages (_ground_on_agent_screen). To write there, the agent uses typewrite right after."""
        said = {"action": "ground_click", "x": x, "y": y}
        try:
            at_x, at_y = self._ground_point(x, y)
            right = str(button).strip().lower() == "right"
            clicks = 1 if right else max(1, min(int(clicks or 1), 3))
            if self.agent_screen:
                did = self._ground_on_agent_screen(at_x, at_y, clicks, right)
                if did is None:
                    return {"status": "stopped", **said, "message": "Stopped by user"}
            else:
                self._move_mouse_smoothly(at_x, at_y)
                time.sleep(0.05)
                if right:
                    pyautogui.rightClick(at_x, at_y)
                else:
                    pyautogui.click(at_x, at_y, clicks=clicks, interval=0.05)
                did = "clicked"
            logger.info(f"ground_click at ({at_x}, {at_y}): {did}")
            time.sleep(1.0)     # the same rest as after an element's click: what it set off has shown by the next look
            return {"status": "success", **said, "button": "right" if right else "left", "clicks": clicks}
        except Exception as e:
            return {"status": "error", **said, "message": str(e)}

    def ground_drag(self, from_x, from_y, to_x, to_y):
        """ground_drag: the left button held down at one point of the screenshot, moved to another and let
        go there. Both points go from 0 to 1000 (_ground_point). On the user's screen it is the real
        mouse's drag (drag); on the Agent screen the drag goes to the window at the first point as messages
        (_ground_on_agent_screen)."""
        said = {"action": "ground_drag", "from_x": from_x, "from_y": from_y, "to_x": to_x, "to_y": to_y}
        try:
            start, end = self._ground_point(from_x, from_y), self._ground_point(to_x, to_y)
            if self.agent_screen:
                if self._ground_on_agent_screen(*start, to=end) is None:
                    return {"status": "stopped", **said, "message": "Stopped by user"}
            else:
                result = self.drag(*start, *end)
                if result.get("status") != "success":
                    raise RuntimeError(result.get("message"))
            logger.info(f"ground_drag from {start} to {end}")
            time.sleep(1.0)     # as after a click: what the drag set off has shown by the next look
            return {"status": "success", **said}
        except Exception as e:
            return {"status": "error", **said, "message": str(e)}

    def _ground_on_agent_screen(self, x, y, clicks=1, right=False, to=None):
        """Agent screen: ground_click's click at a point of the second desktop, or, with `to` (a second
        point), ground_drag's drag to it. Done as an element's click there (_click_on_agent_screen): the
        agent's mouse in the live view travels to the point and presses, and the click goes out while it is
        down, as messages to the window there (_agent_screen_click). For a drag the mouse then goes on to
        the second point with its press held, while the moves go out (_agent_screen_drag). The user's mouse
        is not used and its pointer does not move. A Store app kept off the user's screen is pressed its own
        way (_agent_screen_parked_click), and takes no drag. Gives what was done; None after a Stop, with
        nothing sent."""
        from ...agent_screen.windows.service import agent_screen, parked_front
        second_desktop = agent_screen()
        pressed = time.monotonic() + second_desktop.mouse_to(x, y)
        try:
            while time.monotonic() < pressed:
                if self.stop_event and self.stop_event.is_set():
                    return None
                time.sleep(0.02)
            parked = parked_front()
            if to is None:
                return (_agent_screen_parked_click(parked, x, y, clicks, right) if parked
                        else _on_second_desktop(lambda: _agent_screen_click(x, y, clicks, right)))
            if parked:
                raise _NotDone(f"a drag cannot be made in {_agent_screen_title(parked)} on the Agent screen: it is a "
                               "Store app there, which is pressed, not dragged")
            return _on_second_desktop(lambda: _agent_screen_drag(x, y, *to, second_desktop.mouse_drag_to))
        finally:
            second_desktop.mouse_up()    # after a failure or a Stop too, or the arrow stays down

    # ---- Agent screen: what these tools do on the second desktop.
    # The Agent screen itself (agent_screen/windows/service.py) only makes that desktop. The clicks and the
    # typed text are this file's own code: the part "Agent screen" above the class.

    def switch_app(self, app_id):
        """switch_app: an app of <switch_app> on top, by its id there: on your screen, or on the Agent screen
        on the agent's own desktop (tool/switch_app/service.rs). A Store app kept off the user's screen is
        none of that desktop's windows, where the tool looks: the Agent screen itself puts that one in front
        (parked_show, agent_screen/windows/service.py), with the tool's own reply. After any other app came
        on top there, the Agent screen shows the desktop's own windows again."""
        # The tool is Rust, in the extension that is built by the time a tool is called.
        from AutoCua.agent_native.windows.controller.tool.switch_app.service import switch_app
        if self.agent_screen:
            from ...agent_screen.windows import service as screen
            from ..tree.element import AgentScreenScanner
            try:
                parked = AgentScreenScanner._switch_ids.get(int(app_id))
            except (TypeError, ValueError):
                parked = None
            if screen.parked_is(parked):
                screen.parked_show(parked)
                title = screen.store_title(parked)
                logger.info(f"switch_app: [{app_id}] '{title}' is on top")
                return {"status": "success", "action": "switch_app", "id": app_id, "app": title,
                        "message": f"'{title}' is on top now."}
            if screen.parked_left(parked):      # it has closed, though Windows may keep its window
                return {"status": "error", "action": "switch_app", "id": app_id,
                        "message": f"App [{app_id}] of <switch_app> has been closed."}
        result = switch_app(app_id, self.agent_screen)
        if self.agent_screen and result.get("status") == "success":
            screen.parked_show(None)
        return result

    def _type_on_agent_screen(self, text, last=True):
        """Agent screen: type a text into the app in front on the second desktop,
        where its cursor is (_agent_screen_type, above the class). It goes as messages
        to that app: the user's keyboard is not used. A line end is the Enter
        key, a tab the Tab key. AgentScreenError with the reason when it was not
        done. Gives the app's title. `last`: the text is the whole text's last
        piece (typewrite sends a long one in pieces)."""
        from ...agent_screen.windows.service import AgentScreenError, parked_front
        try:
            parked = parked_front()     # a Store app kept off the user's screen is in front there: typed its way
            if parked:
                return _agent_screen_parked_type(parked, str(text), enter=last)
            return _on_second_desktop(lambda: _agent_screen_type(str(text)))
        except _NotDone as e:
            raise AgentScreenError(str(e)) from None

    def _click_on_agent_screen(self, index, clicks=1, right=False, value=None, rest=1.0):
        """Agent screen: a left click on an element of the scan, on the second
        desktop: one click, two (a double click) or three (a triple click),
        or a right click.
        An element of that scan holds no object to press, so it is clicked at
        its place: the middle of its box, the point the scan saw nothing
        above. The click goes to the window there as messages (_agent_screen_click,
        above the class): the user's mouse is not used and its pointer does
        not move.

        First the agent's mouse in the app's live view travels to the point
        and presses there (agent_screen().mouse_to: half a second), and the click
        goes out while it is down; then it comes up again. Full control
        clicks at once.

        An element of a Store app kept off the user's screen is pressed in that
        app (_agent_screen_parked_click); with `value`, input's, its text box
        takes the value instead of a click.

        `rest`: the seconds it rests after the click. input gives its own:
        it goes on as soon as the cursor is in the element."""
        from ...agent_screen.windows.service import agent_screen, AgentScreenError, parked_front
        action = "right_click" if right else {2: "double_click", 3: "triple_click"}.get(clicks, "click")
        element_info = self.elements_mapping[index]
        rect = element_info['rect']
        x, y = (rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2
        try:
            second_desktop = agent_screen()
            pressed = time.monotonic() + second_desktop.mouse_to(x, y)
            try:
                while time.monotonic() < pressed:
                    if self.stop_event and self.stop_event.is_set():
                        return {"status": "stopped", "action": action, "message": "Stopped by user"}
                    time.sleep(0.02)
                parked = element_info.get("parked")
                if parked != parked_front():        # the element is of the app that was in front at the last look
                    raise _NotDone("another app has come in front on the Agent screen since the last look: look again")
                did = (_agent_screen_parked_click(parked, x, y, clicks, right, value)
                       if parked else _on_second_desktop(lambda: _agent_screen_click(x, y, clicks, right)))
            finally:
                second_desktop.mouse_up()    # after a failure or a Stop too, or the arrow stays down
            logger.info(f"Agent screen: {action} on element {index} at ({x}, {y}): {did}")
        except (AgentScreenError, _NotDone) as e:
            return {"status": "error", "action": action, "index": index, "message": str(e)}
        # The same rest as after a click on the user's screen: what the click set off has shown by the next look.
        time.sleep(rest)
        return {"status": "success", "action": action, "index": index, "element_name": element_info.get('name', 'Unknown')}

    def _input_on_agent_screen(self, index, value):
        """Agent screen: input on the second desktop, done as on the user's screen: the element is clicked
        (_click_on_agent_screen: the agent's mouse goes there in the live view), its text is selected and deleted
        (ctrl+a, then Backspace, pressed as the hotkey tool presses keys there), and the value is typed where
        the cursor is (typewrite). All of it goes as messages to the app there: the user's mouse, keyboard
        and clipboard are not used. So the value is typed, not pasted as on the user's screen: Windows has
        one clipboard, and it is the user's. A line end in the value is the Enter key, as in typewrite.

        Nothing is deleted or typed unless the click put the cursor in the element: the window that has the
        keyboard focus there must be the one at the element's place. Otherwise the keys would go to what
        had the focus before, another field or another app.

        It answers as soon as the value is typed. The click's rest of a second is not taken: 0.1 s as after
        the click of input on the user's screen, and then the cursor is waited for, up to the rest of that
        second. The loop waits before the next scan (input_wait in lib.rs)."""
        from .hotkey.service import _keys_on_agent_screen, _press_on_agent_screen
        value = "" if value is None else str(value)
        if self.elements_mapping[index].get("parked"):
            # A Store app kept off the user's screen takes no keys: its text box takes the value as a whole,
            # with no click (_agent_screen_parked_click). The agent's mouse goes there in the live view.
            done = self._click_on_agent_screen(index, value=value, rest=0)
            if done.get("status") != "success":
                return {**done, "action": "input"}
            return {**done, "action": "input", "value": value, "message": "verify yourself using Raw Vision"}
        clicked = self._click_on_agent_screen(index, rest=0.1)
        if clicked.get("status") != "success":
            return {**clicked, "action": "input"}
        rect = self.elements_mapping[index]['rect']
        x, y = (rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2

        def clear():
            # The keys go where the click went: the window with the keyboard focus must be the one a click at
            # the element's place goes to, or one inside it (WinUI keeps its focus in a small window inside).
            # When a click missed Notepad's find box, ctrl+a and Backspace went to the text area under it and
            # deleted the whole text (measured, before a click took WinUI content first).
            def cursor_there():
                _, focus = _agent_screen_key_target()
                target = None
                for top in _agent_screen_windows():
                    if _agent_screen_holds(top, x, y) and not _agent_screen_click_through(top):
                        found = _agent_screen_window_at(top, x, y, [])
                        if found:
                            target = found[0]
                            break
                return target is not None and (focus == target or _agent_screen_is_inside(focus, target))

            # An app that is slow with the cursor is waited for, as long as the click rested before.
            if not _agent_screen_wait(0.9, cursor_there):
                raise _NotDone(f"the click did not put the cursor in element {index}: nothing was deleted or typed")
            for keys in ("ctrl+a", "backspace"):
                _press_on_agent_screen(_keys_on_agent_screen(keys))

        if self.stop_event and self.stop_event.is_set():
            return {"status": "stopped", "action": "input", "message": "Stopped by user"}
        try:
            _on_second_desktop(clear)
        except _NotDone as e:
            return {"status": "error", "action": "input", "index": index, "message": str(e)}
        if value:
            typed = self.typewrite(value)
            if typed.get("status") != "success":
                return {**typed, "action": "input", "index": index}
        logger.info(f"Agent screen: input of {len(value)} characters into element {index}")
        return {"status": "success", "action": "input", "index": index, "value": value,
                "element_name": self.elements_mapping[index].get('name', 'Unknown'),
                "message": "verify yourself using Raw Vision"}

    def typewrite(self, text):
        """
        Type text directly into currently focused location (no element targeting).
        UIPI-protected apps (e.g. Windows Security) route to kernel_input.py (kernel driver).
        Normal apps use pyautogui; falls back to kernel driver on failure.
        
        Args:
            text (str): The text to type
            
        Returns:
            dict: Result of canvas input operation
        """
        if self.agent_screen:
            # Agent screen: the same typing, into the app in front on the
            # agent's own desktop. The user's keyboard is not used. The app
            # there reads each character before the next goes, so a long text
            # takes the time the app needs: it goes in pieces, and Stop is
            # looked at between them (the loop below looks at every character).
            from ...agent_screen.windows.service import AgentScreenError
            if not text:
                return {"status": "error", "action": "typewrite", "message": "typewrite needs the text to type"}
            typed = str(text).replace("\r\n", "\n")
            for start in range(0, len(typed), 200):
                if self.stop_event and self.stop_event.is_set():
                    return {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}
                try:
                    self._type_on_agent_screen(typed[start:start + 200], start + 200 >= len(typed))
                except AgentScreenError as e:
                    before = f" ({start} characters of the text were typed before that)" if start else ""
                    return {"status": "error", "action": "typewrite", "text": text, "message": f"{e}{before}"}
            # The same rest as after the typing below. The app needs it: with none, a "ctrl+s" in
            # the same turn after 12,000 characters was not saved by Notepad; 0.1 s was enough (measured).
            time.sleep(0.22)
            return {"status": "success", "action": "typewrite", "text": text, "message": "verify yourself using visual"}

        from .tool.kernel_input import typewrite as kernel_typewrite

        if any(app.lower() in self.application_name.lower() for app in KERNEL_INPUT_APPS):
            logger.info(f"App '{self.application_name}' is UIPI-protected, routing to kernel typewrite")
            return kernel_typewrite(text, stop_event=self.stop_event)

        try:
            # Multi-line: paste verbatim so auto-indenting editors don't compound
            # the indentation (see _paste_text). Replaces any active selection,
            # which is exactly what the line-edit workflow expects.
            if '\n' in text:
                if self.stop_event and self.stop_event.is_set():
                    logger.info("typewrite (paste) interrupted by stop_event")
                    return {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}
                self._paste_text(text)
            else:
                # Type character by character so we can check stop_event
                for char in text:
                    if self.stop_event and self.stop_event.is_set():
                        logger.info("typewrite (pyautogui) interrupted by stop_event")
                        return {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}
                    pyautogui.write(char, interval=0.04)
            time.sleep(0.22)
            
            logger.info(f"Canvas input: typed '{text}' ({len(text)} chars)")
            
            return {
                "status": "success",
                "action": "typewrite",
                "text": text,
                "message": "verify yourself using visual"
            }
            
        except Exception as e:
            logger.warning(f"pyautogui typewrite failed: {e}, falling back to kernel driver")
            return kernel_typewrite(text)
