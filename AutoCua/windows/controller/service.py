import contextlib
import ctypes
import logging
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
_WM_MOUSEWHEEL, _WM_MOUSEHWHEEL = 0x020A, 0x020E
_WM_CLOSE, _WM_CHAR, _WM_SYSKEYDOWN, _WM_SYSKEYUP = 0x0010, 0x0102, 0x0104, 0x0105
_WM_GETDLGCODE, _DLGC_WANTCHARS = 0x0087, 0x0080     # a dialog's control, asked whether it takes characters
_EM_GETSEL, _EM_SETSEL = 0x00B0, 0x00B1               # a text box's cursor read, and its selection set (a rich text drag)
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
        ("GetForegroundWindow", _HWND, ()),
        ("GetKeyboardLayout", _HANDLE, (wintypes.DWORD,)),
        ("ToUnicodeEx", _INT, (_UINT, _UINT, ctypes.c_void_p, wintypes.LPWSTR, _INT, _UINT, _HANDLE)),
):
    _function = getattr(_user32, _name)
    _function.restype, _function.argtypes = _gives, list(_takes)
_dwmapi.DwmGetWindowAttribute.argtypes = [_HWND, wintypes.DWORD, _HANDLE, wintypes.DWORD]
_kernel32.GetCurrentThreadId.restype = wintypes.DWORD


class _NotDone(Exception):
    """What a tool was asked to do on the second desktop was not done (a click, typed text, a key). The words
    say why, for the model."""


def _on_second_desktop(work, limit=30):
    """Run work() on a thread of its own that has joined the agent's desktop, and give back what it gives. A
    window takes messages only from a thread of its own desktop, and the app's own threads are on yours.
    The tools of the Agent screen do their work there this way: the clicks and typed text (this file), the keys
    (hotkey/service.py) and the scan (AgentScreenScanner in windows/tree/element.py)."""
    desk = _user32.OpenDesktopW(_AGENT_SCREEN_DESKTOP, 0, False, 0x10000000)
    if not desk:
        raise _NotDone("the second desktop is not there")
    out = {}

    def run():
        try:
            _user32.SetThreadDpiAwarenessContext(ctypes.c_void_p(-4))    # counts in real pixels, as the scan does
            if not _user32.SetThreadDesktop(desk):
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


def _agent_screen_type_key(key, text, extended=False, shift=False, alt_gr=False, caps=False):
    """take_screen: one key of the user's that types `text` (a letter, a digit, a sign, Space), given to the
    app in front on the second desktop as a real keyboard gives it: the key goes down, its character comes,
    the key comes up, each SENT (the app has it before the next), with Shift, AltGr and Caps Lock read
    there as the user had them, for that time. A canvas that ignores typewrite types by the key going down:
    a web page's canvas typed "Hi" so, Shift on the H (measured). The character is the one the user's own
    keyboard made: Windows does not make one from a sent key, and making it there would use the dead-key
    state the user's keyboard and the apps share. Gives the app's title.

    A classic menu open in the app, or a dialog's control that takes no characters (a button, a check box),
    reads a letter in the app's own loop (the menu's, or the dialog's for its letter keys), which only a
    POSTED key reaches: there the key is posted, as a real one comes, with the same Shift, AltGr and Caps
    Lock. Sent, Character Map's window menu took N as an "n" typed into the box behind it, an Edit box's
    menu took A so, and V on its focused Select button did nothing; posted, they minimized it, selected
    all, and switched Advanced view (measured). A menu open while the focus is a window of another thread
    (a WebView2 page in an app, a remote screen) is read in the app window's thread: the key goes to the
    menu's owner there. Given to the focus, an "n" went into a box of a second thread, and the menu stayed
    open (measured)."""
    top, focus = _agent_screen_key_target()
    menu = _agent_screen_gui(_agent_screen_thread(top))
    if menu is not None and menu.flags & _IN_MENU and _agent_screen_thread(focus) != _agent_screen_thread(top):
        focus = menu.hwndMenuOwner or top
    me, theirs = _kernel32.GetCurrentThreadId(), _agent_screen_thread(focus)
    dialog = _agent_screen_class(_user32.GetAncestor(focus, 1)) == "#32770"
    wants = _agent_screen_ask(focus, _WM_GETDLGCODE, key) if dialog else None
    posted = _agent_screen_in_menu(theirs) or (wants is not None and not wants & _DLGC_WANTCHARS)
    if not theirs or not _user32.AttachThreadInput(me, theirs, True):
        raise _NotDone(f"'{text}' could not be typed in {_agent_screen_title(top)}")
    before = (ctypes.c_ubyte * 256)()
    _user32.GetKeyboardState(before)
    now = (ctypes.c_ubyte * 256)(*before)
    # Shift, Ctrl and Alt, and their left and right keys: AltGr is the left Ctrl with the right Alt.
    for code, down in ((0x10, shift), (0xA0, shift), (0xA1, False), (0x11, alt_gr), (0xA2, alt_gr), (0xA3, False),
                       (0x12, alt_gr), (0xA4, False), (0xA5, alt_gr)):
        now[code] = now[code] | 0x80 if down else now[code] & 0x7F
    now[0x14] = now[0x14] | 0x01 if caps else now[0x14] & 0xFE
    _user32.SetKeyboardState(now)
    try:
        if posted:
            _agent_screen_post_key(focus, key, extended)
            taken = _agent_screen_read_out(focus, 0.01, 3)        # read while Shift and the rest read as set
        else:
            taken = _agent_screen_ask(focus, _WM_KEYDOWN, key, _agent_screen_key_word(key, extended),
                                      wait=3000) is not None
            for unit in memoryview(text.encode("utf-16-le")).cast("H"):
                taken = taken and _agent_screen_ask(focus, _WM_CHAR, unit, 1, wait=3000) is not None
            _agent_screen_ask(focus, _WM_KEYUP, key, _agent_screen_key_word(key, extended, up=True), wait=3000)
    finally:
        _user32.SetKeyboardState(before)
        _user32.AttachThreadInput(me, theirs, False)
    if not taken:
        raise _NotDone(f"{_agent_screen_title(top)} did not take '{text}'")
    return _agent_screen_title(top)


def _agent_screen_dead_sign(key, shift=False, alt_gr=False, caps=False):
    """take_screen: the sign a dead key of the user's types by itself (` or ´), as Windows types it before a
    key it does not go with (Enter, Tab, Backspace, Escape). Read from the user's keyboard layout, the one
    of the window in front on their desktop (run it there), with flag 4: that leaves what the layout holds
    as it is, so a dead key they pressed meanwhile stays theirs. "" when it is no dead key there."""
    state = (ctypes.c_ubyte * 256)()
    for code, down in ((0x10, shift), (0xA0, shift), (0x11, alt_gr), (0xA2, alt_gr), (0x12, alt_gr), (0xA5, alt_gr)):
        state[code] = 0x80 if down else 0
    state[0x14] = 1 if caps else 0
    layout = _user32.GetKeyboardLayout(_user32.GetWindowThreadProcessId(_user32.GetForegroundWindow(), None))
    sign = ctypes.create_unicode_buffer(8)
    made = _user32.ToUnicodeEx(key, _user32.MapVirtualKeyW(key, 0), state, sign, 8, 4, layout)
    return sign.value[:1] if made == -1 else ""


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


# take_screen: the user's drag while its left button is held down there (_agent_screen_drag): the window it
# was pressed in, the last place in it, counted as a mouse message carries it, whether it is a rich text box,
# whose text the drag selects otherwise (_agent_screen_post_click), and there where its cursor was put by the
# press (None when the box does not say).
_agent_screen_held = None


def _agent_screen_post_click(target, x, y, clicks, right=False, hold=False):
    """The mouse messages of one, two or three left clicks at a point, POSTED to the window that takes
    them, all at once: the pointer comes there, and for each click the button goes down and up. The second
    press of a double click is the "double click" message for a window that asks for those, as Windows
    makes it from a real one: two plain clicks never became a double click on a classic control, and a
    "double click" alone is a single click to Chromium (both measured).
    A right click is the right button down and up. On its "up" the app (or Windows for it) asks the window
    for its menu, as after a real one. With `hold` (the user's drag begins), the left button goes down and
    stays down. In a rich text box (a RichEdit class, also under a WinForms or Delphi name) it is a click
    there instead, and where it put the cursor is read: such a box selects nothing by moves with the button
    held, posted or sent, and the drag selects from there (_agent_screen_drag); Character Map's selected 13
    characters so, and none by the moves (measured)."""
    global _agent_screen_held
    at = wintypes.POINT(x, y)
    _user32.ScreenToClient(target, ctypes.byref(at))            # counted from the corner of the window's inside
    word = _agent_screen_word(at.x, at.y)
    doubles = _user32.GetClassLongPtrW(target, -26) & 0x0008    # its class asks for "double click" messages
    _agent_screen_post(target, _WM_MOUSEMOVE, 0, word)
    if hold:
        rich = "RICHEDIT" in _agent_screen_class(target).upper()
        _agent_screen_post(target, _WM_LBUTTONDOWN, 1, word)
        if rich:
            _agent_screen_post(target, _WM_LBUTTONUP, 0, word)
        _agent_screen_held = (target, word, rich, _agent_screen_caret(target) if rich else None)
        return
    if right:
        _agent_screen_post(target, _WM_RBUTTONDOWN, 2, word)  # 2: the right button is down
        _agent_screen_post(target, _WM_RBUTTONUP, 0, word)
        return
    for click in range(1, clicks + 1):
        _agent_screen_post(target, _WM_LBUTTONDBLCLK if click == 2 and doubles else _WM_LBUTTONDOWN, 1, word)
        _agent_screen_post(target, _WM_LBUTTONUP, 0, word)    # always with its "up": a press alone leaves the button held down


def _agent_screen_caret(hwnd):
    """Where a text box's cursor is, once it has read the click POSTED to it. None when it does not say: it
    did not answer, or its text is past 65535 characters, which this answer cannot count; and when the click
    selected text instead: left of a rich box's text it selects the line (measured)."""
    _agent_screen_read_out(hwnd, 0.02, 3)
    word = _agent_screen_ask(hwnd, _EM_GETSEL)
    if word is None or word == -1 or word & 0xFFFF != (word >> 16) & 0xFFFF:
        return None
    return (word >> 16) & 0xFFFF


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


def _agent_screen_press_at(top, x, y, right=False, within=None, twice=False):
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
    right click there shows."""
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


def _agent_screen_click_part(top, target, part, x, y, clicks, takes, right=False, hold=False):
    """The click, once the window that takes it and its part there are known. `takes` is the window its
    mouse messages go to (_agent_screen_close_pop_ups). Gives what was done. With `hold`, the user's drag
    begins there: only in the inside of a window that takes mouse messages."""
    title, on_screen = _agent_screen_title(top), _agent_screen_word(x, y)
    # Explorer's navigation pane (the same in the Open and Save dialogs): see below.
    pane = (_agent_screen_class(target) == "SysTreeView32"
            and _agent_screen_class(_user32.GetAncestor(target, 1)) == "NamespaceTreeControl")
    if hold and (part != _CLIENT or pane or _agent_screen_is_winui(target)):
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
    if hold:
        return "pressed"
    return "right click" if right else ("clicked", "double click", "triple click")[clicks - 1]


def _agent_screen_click(x, y, clicks=1, right=False, hold=False):
    """One, two or three left clicks at a point of the second desktop, on what is there now. It runs on a
    thread that has joined that desktop (_on_second_desktop). Gives what was done, in a few words. With
    `hold`, the left button is pressed there and held: the user's drag begins (_agent_screen_drag).

    The window is found as for a real click: the top one at the point, and inside it the window that takes
    it (_agent_screen_window_at). Told in words (_NotDone), with nothing clicked: a window that waits for its dialog
    (a posted click DOES press a control of such a window, and a greyed-out control too, where a real click
    cannot: measured), an app that does not answer, and a greyed-out control."""
    _agent_screen_let_go()
    for top in _agent_screen_windows():
        if not _agent_screen_holds(top, x, y) or _agent_screen_click_through(top):
            continue
        if _agent_screen_class(top) == _MENU_CLASS:
            if hold:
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


def _agent_screen_let_go():
    """A drag of the user's still held (take_screen: its "up" never came, the take ended first) is let go
    where it last was. Before any click there, the agent's too."""
    global _agent_screen_held
    held, _agent_screen_held = _agent_screen_held, None
    if held and not held[2] and _user32.IsWindow(held[0]):     # a rich text box's button is up already
        _user32.PostMessageW(held[0], _WM_LBUTTONUP, 0, held[1])


def _agent_screen_drag(step, points):
    """take_screen: the user's drag on the second desktop, by the mouse messages a real one ends up as,
    POSTED. "down": the left button is pressed at the first point and held, in the window found as for a
    click (_agent_screen_click). "move": it goes through the points; "up": it is let go at the last. Those go
    to the window it was pressed in, wherever they are, as Windows sends a held mouse's to the window that
    took the press. Measured on a web page's canvas on the Agent screen: a stroke drawn, a pointer event for
    each point. In a rich text box each move selects from where the drag began to its last point instead
    (_agent_screen_post_click): a plain click there puts the cursor at that place, and the text from the
    press's cursor to it is selected. A Shift+click right of a line's text selected nothing, and a drag past
    the end of "hello world" stopped at (0,8); so it selects (0,11) (measured). A box that does not say where
    its cursor is (past 65535 characters) still gets the Shift+click, and so does a point past the box's
    side: a click held to its edge there selected the wrong side of the line, or lost the selection above
    the box, and the Shift+click selects to it and scrolls the box on (measured). Gives what was done."""
    global _agent_screen_held
    if step == "down":
        return _agent_screen_click(*points[0], hold=True)
    if _agent_screen_held is None:
        return "nothing is held"                    # its press was not made (refused, and told so)
    target, rich, anchor = _agent_screen_held[0], _agent_screen_held[2], _agent_screen_held[3]
    if not _user32.IsWindow(target):
        _agent_screen_held = None
        raise _NotDone("the window the drag was in has closed")
    for x, y in points[-1:] if rich else points:
        at = wintypes.POINT(x, y)
        _user32.ScreenToClient(target, ctypes.byref(at))
        click = False
        if rich and anchor is not None:
            inside = wintypes.RECT()
            _user32.GetClientRect(target, ctypes.byref(inside))
            click = 0 <= at.x < inside.right and 0 <= at.y < inside.bottom
        word = _agent_screen_word(at.x, at.y)
        caret = None
        if click:
            _agent_screen_post(target, _WM_MOUSEMOVE, 0, word)
            _agent_screen_post(target, _WM_LBUTTONDOWN, 1, word)
            _agent_screen_post(target, _WM_LBUTTONUP, 0, word)
            caret = _agent_screen_caret(target)
            # Not told: back to the press, and the Shift+click below selects from there.
            _agent_screen_ask(target, _EM_SETSEL, anchor, anchor if caret is None else caret)
        if rich and caret is None:
            _agent_screen_post(target, _WM_MOUSEMOVE, 4, word)      # 4: Shift is held
            _agent_screen_post(target, _WM_LBUTTONDOWN, 5, word)    # 5: the left button, with Shift
            _agent_screen_post(target, _WM_LBUTTONUP, 4, word)
        elif not rich:
            _agent_screen_post(target, _WM_MOUSEMOVE, 1, word)    # 1: the left button is down
        _agent_screen_held = (target, word, rich, anchor)
    if step == "up":
        _agent_screen_let_go()
        return "let go"
    return "moved"


def _agent_screen_wheel(x, y, turn, across=False):
    """take_screen: the user's mouse wheel at a point of the second desktop, POSTED to the window there, as
    Windows sends a real one to the window under the mouse. `turn` is in Windows' wheel steps (120 a notch),
    up (or right, `across`) more. Measured on a web page's list on the Agent screen: two notches down
    scrolled it 200 px. WinUI content takes no mouse messages. Gives what was done."""
    for top in _agent_screen_windows():
        if not _agent_screen_holds(top, x, y) or _agent_screen_click_through(top):
            continue
        if not _user32.IsWindowEnabled(top) or not _agent_screen_answers(top):
            raise _NotDone(f"{_agent_screen_title(top)} takes nothing now")
        found = _agent_screen_window_at(top, x, y, [])
        if found is None:
            continue                                # it lets the mouse through to what is under it
        if _agent_screen_is_winui(found[0]):
            raise _NotDone(f"{_agent_screen_title(top)} is a WinUI app: the wheel does not reach it on the Agent screen")
        turn = max(-32768, min(32767, int(turn)))
        _agent_screen_post(found[0], _WM_MOUSEHWHEEL if across else _WM_MOUSEWHEEL, (turn & 0xFFFF) << 16,
                           _agent_screen_word(x, y))    # a wheel message carries the point on the screen
        return "scrolled"
    raise _NotDone("there is no window at that place")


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
          * the old clipboard goes back 0.8 s after Ctrl+V (longer for long
            text) instead of 0.3 s. An app reads the clipboard only when it
            gets round to handling the paste, and a busy web page or Office can
            take longer than a fraction of a second — which used to paste the
            OLD clipboard;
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

        time.sleep(0.05)
        if element is not None:
            element.type_keys('^v', with_spaces=True)
        else:
            pyautogui.hotkey('ctrl', 'v')
        time.sleep(max(0.8, len(text) * 0.005))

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

            # A paste has already landed and settled (_paste_text waits 0.8 s
            # before giving the clipboard back); only keystrokes need the
            # per-character settle (20 ms/char, min 0.5 s).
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

    # ---- Agent screen: what these tools do on the second desktop.
    # The Agent screen itself (agent_screen/windows/service.py) only makes that desktop. The clicks and the
    # typed text are this file's own code: the part "Agent screen" above the class.

    def _type_on_agent_screen(self, text):
        """Agent screen: type a text into the app in front on the second desktop,
        where its cursor is (_agent_screen_type, above the class). It goes as messages
        to that app: the user's keyboard is not used. A line end is the Enter
        key, a tab the Tab key. AgentScreenError with the reason when it was not
        done. Gives the app's title."""
        from ...agent_screen.windows.service import AgentScreenError
        try:
            return _on_second_desktop(lambda: _agent_screen_type(str(text)))
        except _NotDone as e:
            raise AgentScreenError(str(e)) from None

    def _click_on_agent_screen(self, index, clicks=1, right=False):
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
        clicks at once."""
        from ...agent_screen.windows.service import agent_screen, AgentScreenError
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
                did = _on_second_desktop(lambda: _agent_screen_click(x, y, clicks, right))
            finally:
                second_desktop.mouse_up()    # after a failure or a Stop too, or the arrow stays down
            logger.info(f"Agent screen: {action} on element {index} at ({x}, {y}): {did}")
        except (AgentScreenError, _NotDone) as e:
            return {"status": "error", "action": action, "index": index, "message": str(e)}
        # The same rest as after a click on the user's screen: what the click set off has shown by the next look.
        time.sleep(1.0)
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
        had the focus before, another field or another app."""
        from .hotkey.service import _keys_on_agent_screen, _press_on_agent_screen
        value = "" if value is None else str(value)
        clicked = self._click_on_agent_screen(index)
        if clicked.get("status") != "success":
            return {**clicked, "action": "input"}
        rect = self.elements_mapping[index]['rect']
        x, y = (rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2

        def clear():
            # The keys go where the click went: the window with the keyboard focus must be the one a click at
            # the element's place goes to, or one inside it (WinUI keeps its focus in a small window inside).
            # When a click missed Notepad's find box, ctrl+a and Backspace went to the text area under it and
            # deleted the whole text (measured, before a click took WinUI content first).
            _, focus = _agent_screen_key_target()
            target = None
            for top in _agent_screen_windows():
                if _agent_screen_holds(top, x, y) and not _agent_screen_click_through(top):
                    found = _agent_screen_window_at(top, x, y, [])
                    if found:
                        target = found[0]
                        break
            if target is None or not (focus == target or _agent_screen_is_inside(focus, target)):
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
                    self._type_on_agent_screen(typed[start:start + 200])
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
