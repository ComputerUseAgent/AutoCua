# AutoCua/mac/controller/service.py
# macOS version — all mouse interactions via Quartz with proven approach:
#   - kCGEventSourceStatePrivate (not CombinedSessionState)
#   - CGWarpMouseCursorPosition for cursor placement
#   - CGEventSetLocation on all down/up events
# Keyboard/scroll still use pyautogui (works fine on macOS)

import ctypes
import logging
import os
import subprocess
import sys
import threading
import time
import objc
import pyautogui
import Quartz
from Quartz import (
    CGEventCreateMouseEvent, CGEventPost, CGEventSourceCreate,
    CGEventSetIntegerValueField, CGEventSetLocation,
    CGEventSetFlags, CGEventPostToPid,
    CGEventCreateKeyboardEvent, CGEventKeyboardSetUnicodeString,
    CGWarpMouseCursorPosition, CGAssociateMouseAndMouseCursorPosition,
    CGPointMake,
    CGWindowListCopyWindowInfo, kCGWindowListOptionOnScreenOnly,
    kCGWindowListExcludeDesktopElements, kCGNullWindowID,
    kCGWindowNumber, kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds,
    kCGEventMouseMoved, kCGEventLeftMouseDown, kCGEventLeftMouseUp,
    kCGEventRightMouseDown, kCGEventRightMouseUp,
    kCGEventLeftMouseDragged,
    kCGMouseButtonLeft, kCGMouseButtonRight,
    kCGMouseEventClickState,
    kCGHIDEventTap, kCGEventSourceStatePrivate,
    CGEventCreateScrollWheelEvent, kCGScrollEventUnitLine,
    CGWindowLevelForKey, kCGDesktopIconWindowLevelKey,
)
from ApplicationServices import (AXIsProcessTrusted, AXUIElementPerformAction, AXUIElementCopyActionNames,
                                 AXUIElementCreateApplication, AXUIElementCreateSystemWide,
                                 AXUIElementSetMessagingTimeout, AXUIElementSetAttributeValue,
                                 AXValueCreate, AXValueGetValue, kAXValueCFRangeType, kAXValueCGPointType)
from Cocoa import (NSWorkspace, NSApplicationActivateIgnoringOtherApps, NSData,
                   NSPasteboard, NSPasteboardItem, NSPasteboardTypeString)
from ..tree.element import get_screen, _find_topmost_app_on_screen, _apps_front_to_back, find_app, ax_attr, ax_attrs, get_frame, Rect, MAX_DEPTH

# pyautogui only used for keyboard + scroll (not mouse clicks)
pyautogui.MINIMUM_DURATION = 0
pyautogui.MINIMUM_SLEEP = 0
pyautogui.PAUSE = 0
pyautogui.FAILSAFE = False

logger = logging.getLogger(__name__)

# Clipboard-history apps (Maccy, Raycast, Alfred, Paste...) skip pasteboard
# entries carrying these markers (the nspasteboard.org convention), so values
# the agent pastes, passwords included, never land in the user's history.
_PASTE_MARKERS = ("org.nspasteboard.TransientType", "org.nspasteboard.ConcealedType")

# Text inputs keep the plain center: their whole box is the hit target, and
# moving the point onto one of their text lines would move the caret.
_EDITABLE_TYPES = frozenset({"TextField", "TextArea", "ComboBox"})
_GAP_MAX_DEPTH = 3       # child levels followed to reach real content
_GAP_MAX_CHILDREN = 50   # children read per level


class _ClipboardUnavailable(Exception):
    """The value could not be put on the pasteboard, so nothing was pasted."""


def _restore_pasteboard(pb, saved):
    """Best-effort: put back every item and type captured from `pb`."""
    try:
        pb.clearContents()
        items = []
        for pairs in saved:
            item = NSPasteboardItem.alloc().init()
            for kind, data in pairs:
                if data is not None:
                    item.setData_forType_(data, kind)
            items.append(item)
        if items:
            pb.writeObjects_(items)
    except Exception:
        pass


# ---- Writing into a text field: typewrite where a text field has the
# cursor, on your screen and on the Agent screen alike (_write_text). input,
# on both screens, is one paste over the field's text, nothing else
# (ControllerService.input, _input_on_agent_screen). The text goes in by the
# first of three ways the field takes, each checked by reading the field back
# through Accessibility (_took):
#   1. inserted through Accessibility: no clipboard and no key at all;
#   2. pasted (_paste_text): your clipboard is saved, holds the text for about
#      a second and is put back (on the Agent screen about two: the app turns
#      its Paste item on a second after the text is there, and it is pressed
#      only then). A Mac has one clipboard that Paste reads, for
#      every app on both screens, so there is no clipboard of the agent's own
#      to paste from;
#   3. typed, key by key.
# The same order in every app, on both screens. A field with no text to read
# back is pasted.

def _ax_text(element):
    """The text in the field `element`, or None when it shows none."""
    value = ax_attr(element, "AXValue") if element is not None else None
    return str(value) if isinstance(value, str) else None


def _ax_selection(element):
    """What is selected in the field `element`, as (start, length) in the
    UTF-16 units Accessibility counts in, or None."""
    span = ax_attr(element, "AXSelectedTextRange") if element is not None else None
    if span is None:
        return None
    ok, span = AXValueGetValue(span, kAXValueCFRangeType, None)
    return (int(span[0]), int(span[1])) if ok and span is not None else None


def _ax_select_all(element):
    """Select all the text in the field `element`. True when it took it."""
    if element is None:
        return False
    count = ax_attr(element, "AXNumberOfCharacters")
    if count is None:
        text = _ax_text(element)
        if text is None:
            return False
        count = len(text.encode("utf-16-le")) // 2
    whole = AXValueCreate(kAXValueCFRangeType, (0, int(count)))
    return AXUIElementSetAttributeValue(element, "AXSelectedTextRange", whole) == 0


def _text_field(element):
    """True when `element` is a text field: it has text and a cursor."""
    return _ax_text(element) is not None and _ax_selection(element) is not None


def _spliced(element, before, text):
    """The field's text as it reads once `text` is in place of its
    selection, or None when that is not known."""
    span = _ax_selection(element) if before is not None else None
    if span is None:
        return None
    units, start, end = before.encode("utf-16-le"), 2 * span[0], 2 * (span[0] + span[1])
    return (units[:start] + text.encode("utf-16-le") + units[end:]).decode("utf-16-le", "replace")


def _plain(text):
    """`text` with every line end as \\n, as fields differ in it."""
    return text.replace("\r\n", "\n").replace("\r", "\n") if text is not None else None


def _took(element, before, expected, wait):
    """True once the field `element`, read back for up to `wait` seconds,
    reads `expected`, or no longer reads `before`: it has taken the text, and
    a field may shape what it takes (a length limit, a format). The text is
    then not written again another way."""
    end = time.monotonic() + wait
    while True:
        now = _plain(_ax_text(element))
        if now is not None and (now == _plain(expected) or now != _plain(before)):
            return True
        if time.monotonic() >= end:
            return False
        time.sleep(0.02)


def _shows(element, before, text, wait):
    """Wait until the field `element` shows the pasted `text`, for up to
    `wait` seconds: the app has then read the clipboard. Spaces and line ends
    do not count, as a rich field changes them. The whole `wait` when that
    can not be told: a field that is not known or gives no text, or one that
    had the text in it `before`."""
    bare = lambda s: "".join(s.split())
    end, sign = time.monotonic() + wait, bare(text)
    known = before is not None and sign and sign not in bare(before)
    while time.monotonic() < end:
        if known and sign in bare(_ax_text(element) or ""):
            return
        time.sleep(0.02)


def _focused(pid=None):
    """The element with the keyboard focus: in the app `pid`, or on your
    screen when None."""
    if pid is None:
        return ax_attr(AXUIElementCreateSystemWide(), "AXFocusedUIElement")
    app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 1.0)
    return ax_attr(app, "AXFocusedUIElement")


def _holds(element, x, y):
    """True when the frame of `element` holds the point (x, y)."""
    frame = get_frame(element) if element is not None else None
    return bool(frame and frame["x"] <= x <= frame["x"] + frame["width"]
                and frame["y"] <= y <= frame["y"] + frame["height"])


def _in_view(element, rect):
    """The part of `rect`, the frame of `element`, that its scroll areas and
    its window show. One of them that shows nothing of it is left out."""
    for _ in range(MAX_DEPTH):
        element = ax_attr(element, "AXParent")
        role = ax_attr(element, "AXRole") if element is not None else None
        if role is None:
            break
        frame = get_frame(element) if role in ("AXScrollArea", "AXWindow") else None
        if frame:
            part = Rect(max(rect.left, int(frame["x"])), max(rect.top, int(frame["y"])),
                        min(rect.right, int(frame["x"] + frame["width"])),
                        min(rect.bottom, int(frame["y"] + frame["height"])))
            if part.right > part.left and part.bottom > part.top:
                rect = part
        if role == "AXWindow":
            break
    return rect


def _menu_item(pid, char, mods=0, code=None):
    """The menu item of the app `pid` that Cmd+`char` presses, with the keys
    `mods` held as well (Accessibility's mask: 1 Shift, 2 Option, 4 Control),
    from its menu bar, submenus too (Paste for "V"). `code` is the key's code,
    for a key with no character of its own (an arrow, F5). The Apple menu is
    not read (its items act on the person's own Mac: Lock Screen, Log Out),
    nor the submenus of the app's own menu (its Services start other apps).
    None when no item has that shortcut."""
    app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 1.0)
    char = char.upper()

    def find(menu, depth):
        for item in ax_attr(menu, "AXChildren") or ():
            keys = ax_attrs(item, ("AXMenuItemCmdChar", "AXMenuItemCmdModifiers",
                                   "AXMenuItemCmdVirtualKey", "AXChildren"))
            own = str(keys["AXMenuItemCmdChar"] or "")
            if keys["AXMenuItemCmdModifiers"] == mods and (
                    own.upper() == char if own else code is not None and keys["AXMenuItemCmdVirtualKey"] == code):
                return item
            for submenu in (keys["AXChildren"] or ()) if depth else ():
                found = find(submenu, depth - 1)
                if found is not None:
                    return found
        return None

    tops = list(ax_attr(ax_attr(app, "AXMenuBar"), "AXChildren") or ())
    for place, top in enumerate(tops[1:], 1):
        for menu in ax_attr(top, "AXChildren") or ():
            found = find(menu, 0 if place == 1 else 2)
            if found is not None:
                return found
    return None


# ---- Agent screen: the click on the agent's own display (_click_on_agent_screen).
# macOS has one pointer, and it stays with you, on your screen. So a click on
# the Agent screen is not made with it: its events are handed straight to the
# app of the agent whose window is at the point, by its process id
# (CGEventPostToPid). Nothing comes in front and your pointer does not move.
# It stands on three parts of macOS that Apple does not document, looked up by
# name: event field 51 with CGEventSetWindowLocation (the window an event is
# for, and the point inside it), SLPSPostEventRecordTo (a window is made key
# inside its app) and SLSGetWindowTags (a window a click passes through). It
# is the way the Agent screen's Rust tools clicked before they were taken out
# (5347616, mac/controller/tool/agent_screen_tools.rs).

_SKYLIGHT = "/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight"
_APP_SERVICES = "/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices"
_FIELD_BUTTON = 3      # kCGMouseEventButtonNumber
_FIELD_WINDOW = 51     # not in Apple's headers: the window a mouse event is for
_MENU_BAR_HIGH = 60    # the strips each app owns along the top of a display are no higher


class _Serial(ctypes.Structure):
    """ProcessSerialNumber: how SkyLight names an app."""
    _fields_ = [("high", ctypes.c_uint32), ("low", ctypes.c_uint32)]


class _Point(ctypes.Structure):
    """CGPoint, as ctypes hands it over."""
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


_UNDOCUMENTED = None


def _agent_screen_calls():
    """The three calls of macOS the click needs that PyObjC does not give:
    CGEventSetWindowLocation, SLPSPostEventRecordTo and GetProcessForPID."""
    global _UNDOCUMENTED
    if _UNDOCUMENTED is None:
        skylight, services = ctypes.CDLL(_SKYLIGHT), ctypes.CDLL(_APP_SERVICES)
        where = skylight.CGEventSetWindowLocation
        where.argtypes, where.restype = (ctypes.c_void_p, _Point), None
        post = skylight.SLPSPostEventRecordTo
        post.argtypes, post.restype = (ctypes.POINTER(_Serial), ctypes.c_char_p), ctypes.c_int32
        serial = services.GetProcessForPID
        serial.argtypes, serial.restype = (ctypes.c_int32, ctypes.POINTER(_Serial)), ctypes.c_int32
        _UNDOCUMENTED = (where, post, serial)
    return _UNDOCUMENTED


_IGNORES_MOUSE = 1 << 9     # the window tag of a window that ignores the mouse
_TAGS = None


def _agent_screen_passes_clicks(window):
    """True when a click passes through `window`: macOS marks it as one that
    ignores the mouse (tag bit 9), as the see-through cover TextEdit lays
    over a document to show what its find bar found. A real click there goes
    to the window under it, and so does the agent's."""
    global _TAGS
    if _TAGS is None:
        skylight = ctypes.CDLL(_SKYLIGHT)
        skylight.SLSMainConnectionID.restype = ctypes.c_int32
        tags_of = skylight.SLSGetWindowTags
        tags_of.argtypes = (ctypes.c_int32, ctypes.c_uint32, ctypes.POINTER(ctypes.c_uint64), ctypes.c_int32)
        tags_of.restype = ctypes.c_int32
        _TAGS = (skylight.SLSMainConnectionID(), tags_of)
    connection, tags_of = _TAGS
    tags = ctypes.c_uint64(0)
    return tags_of(connection, window, ctypes.byref(tags), 64) == 0 and bool(tags.value & _IGNORES_MOUSE)


def _agent_screen_window_at(place, pids, x, y):
    """The window a click at (x, y) is for: the front-most window of the
    agent's apps (`pids`) that holds the point, from macOS's own list, front
    to back. A window of another app over it does not count: the events go to
    the app by its process id. The strip each app owns along the top of the
    Agent screen (its piece of the menu bar) is not a window to click in, and
    neither is a window a click passes through (_agent_screen_passes_clicks):
    the click goes to the window under it, as a real click does.
    Gives (window id, process id, layer, left, top), or None."""
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                                        kCGNullWindowID) or []
    for about in listed:
        pid, bounds = int(about.get(kCGWindowOwnerPID, -1)), about.get(kCGWindowBounds) or {}
        left, top = float(bounds.get("X", 0)), float(bounds.get("Y", 0))
        wide, high = float(bounds.get("Width", 0)), float(bounds.get("Height", 0))
        layer = int(about.get(kCGWindowLayer, 0))
        if pid not in pids or not (left <= x < left + wide and top <= y < top + high):
            continue
        if layer == 0 and high <= _MENU_BAR_HIGH and (left, top, wide) == tuple(place[:3]):
            continue
        if _agent_screen_passes_clicks(int(about[kCGWindowNumber])):
            continue
        return int(about[kCGWindowNumber]), pid, layer, left, top
    return None


def _agent_screen_desktop_at(place, x, y):
    """The desktop of the Agent screen at the point (x, y), for drag_drop:
    Finder's window of desktop icons for that display, when nothing else is
    on top there. The scan reads its icons when no app of the agent's shows
    (tree/element.py, _agent_screen_desktop). A window a click passes through
    does not count. Gives (window id, process id, layer, left, top), as
    _agent_screen_window_at does, or None."""
    finder = find_app("com.apple.finder")
    if not finder:
        return None
    pid, level = finder.processIdentifier(), CGWindowLevelForKey(kCGDesktopIconWindowLevelKey)
    for about in CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID) or []:
        bounds = about.get(kCGWindowBounds) or {}
        left, top = float(bounds.get("X", 0)), float(bounds.get("Y", 0))
        wide, high = float(bounds.get("Width", 0)), float(bounds.get("Height", 0))
        if not (left <= x < left + wide and top <= y < top + high):
            continue
        window = int(about[kCGWindowNumber])
        if _agent_screen_passes_clicks(window):
            continue
        if (int(about.get(kCGWindowOwnerPID, -1)) == pid and int(about.get(kCGWindowLayer, 0)) == level
                and (left, top, wide, high) == tuple(place)):
            return window, pid, level, left, top
        return None
    return None


def _agent_screen_make_key(pid, window):
    """Make a window key inside its own app, before a click on it. Three
    records go to the app: "you are in focus, with this window", then a mouse
    down and up for that window that land nowhere: without those two the first
    real click only wakes the window and is lost. The app then believes it is
    active. macOS does not: nothing comes in front, no window is raised, and
    your typing still goes to your own app. The app needs a moment after
    them: a text written into it within 0.15 s was later found with its last
    paragraph selected, or added after the old text instead of in its place;
    from 0.25 s on it was right every time (measured in TextEdit)."""
    _, post, serial_of = _agent_screen_calls()
    serial = _Serial()
    if serial_of(pid, ctypes.byref(serial)) != 0:
        raise RuntimeError(f"process {pid} is not an app macOS knows")
    record = bytearray(0xF8)
    record[0x04] = 0xF8                          # the record's length
    record[0x3C:0x40] = int(window).to_bytes(4, "little")
    focus = bytearray(record)
    focus[0x08] = 0x0D                           # the kind: focus
    focus[0x8A] = 0x01                           # 1 gives the focus, 2 takes it away
    failed = post(ctypes.byref(serial), bytes(focus))
    record[0x3A] = 0x10
    record[0x20:0x30] = b"\xff" * 16             # a place that is in no window
    for kind in (kCGEventLeftMouseDown, kCGEventLeftMouseUp):
        record[0x08] = kind
        failed |= post(ctypes.byref(serial), bytes(record))
    if failed:
        raise RuntimeError(f"macOS did not take the records for window {window} (error {failed})")
    time.sleep(0.35)                             # the app takes them in


# ---- Agent screen: the keyboard stays with you during a click there.
# A menu asks macOS for the keyboard when it opens (the menu of a right click,
# a pop-up, a menu of the menu bar), and macOS gives it although the menu's app
# is not in front: your typing would go to the agent's menu until it closes.
# The window server refuses the keyboard to an app that is not on its list of
# apps that may be in front, and that list counts only while it is not empty
# (SLPSAddToPermittedFrontPSNList and its Remove, not in Apple's headers). So
# for the moment of a click the list holds your own apps: the one that has the
# keyboard and the one in front. The agent's app is refused the keyboard, and
# its menu opens all the same and works by clicks.
# While the list is not empty no other app can come in front either, so it is
# held only until the app has taken the click: about a tenth of a second, and
# half a second for the first click in a window (_agent_screen_make_key). And
# a list left behind would keep every other app from coming in front. So a
# small child process (_KEYBOARD_WATCH) is told each app before it goes on the
# list, and takes it off when this process ends, however it ends, or when it
# has stayed on for _KEYBOARD_LIMIT seconds. A list that is in use already
# (the lock screen keeps one) is left alone.

_LAUNCH_SERVICES = ("/System/Library/Frameworks/CoreServices.framework/Frameworks/"
                    "LaunchServices.framework/LaunchServices")
_KEYBOARD_WAIT = 0.6     # the longest a click waits for its app, with the list held
_KEYBOARD_LIMIT = 2.0    # the child empties a list that is older than this
_KEYBOARD_WATCH = r"""
import ctypes, os, select, sys, time
limit = float(sys.argv[1])
sky = ctypes.CDLL(sys.argv[2])
class Serial(ctypes.Structure):
    _fields_ = [("high", ctypes.c_uint32), ("low", ctypes.c_uint32)]
sky.SLSMainConnectionID.restype = ctypes.c_int32
sky.SLSMainConnectionID()
take_off = sky.SLPSRemoveFromPermittedFrontPSNList
take_off.argtypes, take_off.restype = (ctypes.POINTER(Serial),), ctypes.c_int32
listed, since, rest = [], 0.0, b""
def empty():
    while listed:
        take_off(ctypes.byref(Serial(*listed.pop())))
try:
    while True:
        left = max(0.0, since + limit - time.monotonic()) if listed else None
        ready = select.select([0], [], [], left)[0]
        if listed and time.monotonic() - since >= limit:
            empty()
        if not ready:
            continue
        data = os.read(0, 4096)
        if not data:
            break
        rest += data
        while b"\n" in rest:
            line, rest = rest.split(b"\n", 1)
            numbers = [int(n) for n in line.split()]
            listed[:] = zip(numbers[0::2], numbers[1::2])
            since = time.monotonic()
finally:
    empty()
"""
_KEYBOARD_CALLS = None
_KEYBOARD_CHILD = None


def _agent_screen_keyboard_calls():
    """The calls of macOS the keyboard part needs: who has the keyboard, who is
    in front, the process id of an app, an app put on the list of apps that may
    be in front and taken off it, and how many apps the list holds."""
    global _KEYBOARD_CALLS
    if _KEYBOARD_CALLS is None:
        skylight, services = ctypes.CDLL(_SKYLIGHT), ctypes.CDLL(_APP_SERVICES)
        launch = ctypes.CDLL(_LAUNCH_SERVICES)
        keyboard = skylight.SLPSGetKeyFocusProcess
        keyboard.argtypes = (ctypes.POINTER(_Serial), ctypes.POINTER(ctypes.c_uint32))
        front = skylight._SLPSGetFrontProcess
        front.argtypes = (ctypes.POINTER(_Serial),)
        pid_of = services.GetProcessPID
        pid_of.argtypes = (ctypes.POINTER(_Serial), ctypes.POINTER(ctypes.c_int32))
        put_on, take_off = skylight.SLPSAddToPermittedFrontPSNList, skylight.SLPSRemoveFromPermittedFrontPSNList
        put_on.argtypes = take_off.argtypes = (ctypes.POINTER(_Serial),)
        for call in (keyboard, front, pid_of, put_on, take_off):
            call.restype = ctypes.c_int32
        read = launch._LSCopyMetaApplicationInformationItem
        read.argtypes, read.restype = (ctypes.c_int32, ctypes.c_void_p), ctypes.c_void_p
        count, release = services.CFArrayGetCount, services.CFRelease
        count.argtypes, count.restype = (ctypes.c_void_p,), ctypes.c_long
        release.argtypes, release.restype = (ctypes.c_void_p,), None
        key = ctypes.c_void_p.in_dll(launch, "_kLSPermittedFrontASNsArrayKey")

        def listed():
            apps = read(-2, key)                 # -2: this login session
            if not apps:
                return 0
            try:
                return count(apps)
            finally:
                release(apps)

        _KEYBOARD_CALLS = (keyboard, front, pid_of, put_on, take_off, listed)
    return _KEYBOARD_CALLS


def _agent_screen_keyboard_watch(serials):
    """Tell the child that watches the list which of your apps are on it now
    (none: an empty line). It is started at the first use, in a session of its
    own, so it is still there to empty the list when this process is ended. A
    built app has no Python to start it with: there the click is made without
    the child."""
    global _KEYBOARD_CHILD
    try:
        if _KEYBOARD_CHILD is None or _KEYBOARD_CHILD.poll() is not None:
            from ... import IS_COMPILED
            if IS_COMPILED:
                return
            _KEYBOARD_CHILD = subprocess.Popen(
                [sys.executable, "-I", "-S", "-c", _KEYBOARD_WATCH, str(_KEYBOARD_LIMIT), _SKYLIGHT],
                stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                start_new_session=True)
        _KEYBOARD_CHILD.stdin.write((" ".join(f"{high} {low}" for high, low in serials) + "\n").encode())
        _KEYBOARD_CHILD.stdin.flush()
    except OSError as error:
        logger.warning("Agent screen: the child that watches the keyboard list is not there: %s", error)


class _Held(list):
    """What _agent_screen_keyboard_hold gives: the serials of your apps it put
    on the list, and `follow`: for a click or keys in an app of yours lent to
    the agent, what the follow-up after them needs (_agent_screen_follow_start),
    else None."""

    def __init__(self, serials, follow):
        super().__init__(serials)
        self.follow = follow


def _agent_screen_keyboard_hold(agent_pids, target=None):
    """Before a click on the Agent screen: keep the keyboard with your own apps
    (the part above). Gives the apps put on the list, for
    _agent_screen_keyboard_free. An app of the agent is never put on it. An app
    of yours lent to the agent (app_exchange take) is still yours here, and a
    click or keys for it (`target`) while it has your keyboard or is in front
    are not made: its window on the Agent screen would take your typing.
    Raised then, and when macOS took none of yours: the click is not made.
    For one in a lent app, its windows and your front app are noted for the
    follow-up after it (the part "a window an app of yours lent to the agent
    opens")."""
    from ...agent_screen.mac.service import running
    screen = running()
    lent = screen.lent() if screen is not None else set()
    keyboard, front, pid_of, put_on, _, listed = _agent_screen_keyboard_calls()
    found = []                   # (process id, serial) of the app with your keyboard and of the front app
    for who in (lambda serial: keyboard(ctypes.byref(serial), ctypes.byref(ctypes.c_uint32())),
                lambda serial: front(ctypes.byref(serial))):
        serial, pid = _Serial(), ctypes.c_int32()
        if who(serial) == 0 and pid_of(ctypes.byref(serial), ctypes.byref(pid)) == 0:
            found.append((pid.value, (serial.high, serial.low)))
    if target in lent and any(pid == target for pid, _ in found):
        from AppKit import NSRunningApplication
        app = NSRunningApplication.runningApplicationWithProcessIdentifier_(target)
        name = str(app.localizedName() or "") if app is not None else ""
        raise RuntimeError(f"'{name}' is in front on the user's screen now, so its window on the Agent screen "
                           "would take their typing: nothing was done. Wait, then try again")
    follow = (target, _front_pid(), set(_lent_windows(target)), tuple(screen.place)) if target in lent else None
    if listed():
        return _Held([], follow)          # the list is in use: it is not ours to change
    yours = []
    for pid, serial in found:
        if (pid not in agent_pids or pid in lent) and serial not in yours:
            yours.append(serial)
    if not yours:
        return _Held([], follow)          # no app of yours is in front: there is no typing to keep
    _agent_screen_keyboard_watch(yours)
    held = [serial for serial in yours if put_on(ctypes.byref(_Serial(*serial))) == 0]
    if not held:
        _agent_screen_keyboard_watch([])
        raise RuntimeError("macOS did not keep the keyboard with your own app, so the click was not made")
    return _Held(held, follow)


def _agent_screen_keyboard_free(held):
    """After the click: your apps come off the list, and it is empty as
    before. After one in an app of yours lent to the agent, its follow-up
    starts (_agent_screen_follow_start)."""
    if held:
        take_off = _agent_screen_keyboard_calls()[4]
        for serial in held:
            take_off(ctypes.byref(_Serial(*serial)))
        _agent_screen_keyboard_watch([])
    if getattr(held, "follow", None):
        _agent_screen_follow_start(*held.follow)


def _agent_screen_popups(pid):
    """The menus and other pop-ups an app shows now: the ids of its windows
    above the layer of normal windows."""
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID) or []
    return {int(about[kCGWindowNumber]) for about in listed
            if int(about.get(kCGWindowOwnerPID, -1)) == pid and int(about.get(kCGWindowLayer, 0)) > 0}


# ---- Agent screen: a window an app of yours lent to the agent opens. The
# Agent screen program keeps the windows of the agent's own apps on the Agent
# screen, a new one too (`keep` in Mac_CUA.rs). An app of yours lent to the
# agent (app_exchange take) is not one of those, so a window it opened after the
# agent's click, keys or drag came up on your screen, where macOS puts it:
# seen 2026-12-12 with Finder's question after "Delete Immediately…", which
# also brought Finder in front of your app, with your keyboard. So after each
# such action (_agent_screen_keyboard_free), for _LENT_FOLLOW seconds, a
# window the app did not have before it, or one of the helper macOS runs for
# it (an Open or Save panel), that comes up on a screen of yours is moved to
# the middle of the Agent screen through Accessibility, and when the app took
# the front from your app, your app gets it back. A window of the app that
# was there before stays where it is: it is yours. One follow-up runs for an
# app at a time, and each action makes it last _LENT_FOLLOW seconds from then.

_LENT_FOLLOW = 3.0            # seconds a new window of the app is looked for, after the action
_LENT_LAYERS = range(0, 20)   # ordinary windows up to utility panels: not a menu, the menu bar or a tooltip
_lent_follows = {}            # the app's process id: [until, your front app], while its follow-up runs
_lent_moved = set()           # ids of the windows moved, by any follow-up
_lent_lock = threading.Lock()
_responsible = None


def _front_pid():
    """The process id of the app in front on your screen, as the window
    server tells it; None when it does not."""
    _, front, pid_of = _agent_screen_keyboard_calls()[:3]
    serial, pid = _Serial(), ctypes.c_int32()
    if front(ctypes.byref(serial)) == 0 and pid_of(ctypes.byref(serial), ctypes.byref(pid)) == 0:
        return pid.value
    return None


def _give_front_back(pid):
    """The app `pid` put in front on your screen again, when it is not: by
    the window server (SkyLight), and by AppKit when that has not worked in
    0.3 seconds. Not AppKit first: measured 2026-12-13, with a lent app in
    front, AppKit's activate from this process waited a whole second and did
    not bring the app back, and the window server did it in 2 ms. True when
    it was not in front."""
    from AppKit import NSRunningApplication
    app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid) if pid else None
    if app is None or app.isTerminated() or _front_pid() == pid:
        return False
    serial = _Serial()
    try:
        set_front = ctypes.CDLL(_SKYLIGHT)._SLPSSetFrontProcessWithOptions
        set_front.argtypes = (ctypes.POINTER(_Serial), ctypes.c_uint32, ctypes.c_uint32)
        set_front.restype = ctypes.c_int32
        if _agent_screen_calls()[2](pid, ctypes.byref(serial)) == 0:
            set_front(ctypes.byref(serial), 0, 0x200)        # 0x200: kCPSUserGenerated
    except AttributeError:
        pass                                                # this macOS has no such call: AppKit's way only
    late = time.monotonic() + 0.3
    while _front_pid() != pid and time.monotonic() < late:
        time.sleep(0.01)
    if _front_pid() != pid:
        app.activateWithOptions_(NSApplicationActivateIgnoringOtherApps)
    return True


def _responsible_for(pid):
    """The app macOS holds responsible for a process (for the helper that
    shows an app's Open panel: that app), or None when this macOS does not
    say."""
    global _responsible
    if _responsible is None:
        try:
            call = ctypes.CDLL(None).responsibility_get_pid_responsible_for_pid
            call.argtypes, call.restype = (ctypes.c_int32,), ctypes.c_int32
            _responsible = call
        except AttributeError:
            _responsible = False
    found = _responsible(pid) if _responsible else -1
    return found if found > 0 else None


def _lent_windows(pid):
    """The windows on show of the app `pid` and of the helpers macOS runs for
    it: {window id: (process id, layer, (left, top, width, height))}."""
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                                        kCGNullWindowID) or []
    theirs, found = {pid: True}, {}
    for about in listed:
        owner = int(about.get(kCGWindowOwnerPID, -1))
        if owner not in theirs:
            theirs[owner] = _responsible_for(owner) == pid
        if theirs[owner]:
            bounds = about.get(kCGWindowBounds) or {}
            found[int(about[kCGWindowNumber])] = (owner, int(about.get(kCGWindowLayer, 0)), (
                float(bounds.get("X", 0)), float(bounds.get("Y", 0)),
                float(bounds.get("Width", 0)), float(bounds.get("Height", 0))))
    return found


def _move_window(pid, frame, to):
    """The window of the process `pid` at `frame` (left, top, width, height)
    moved to the point `to`, through Accessibility. True when it was."""
    app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 0.5)        # an app that does not answer does not hold the follow-up up
    left, top, wide, high = frame
    for window in ax_attr(app, "AXWindows") or []:
        now = get_frame(window)
        if now and (abs(now["x"] - left) < 3 and abs(now["y"] - top) < 3
                    and abs(now["width"] - wide) < 3 and abs(now["height"] - high) < 3):
            return AXUIElementSetAttributeValue(window, "AXPosition", AXValueCreate(kAXValueCGPointType, to)) == 0
    return False


def _agent_screen_follow_start(pid, front, before, place):
    """After the agent's click, keys or drag in `pid`, an app of yours lent to
    it: its follow-up (the part above) runs on for _LENT_FOLLOW seconds from
    now, on a thread of its own. `front`: your app in front then, `before`:
    the ids of the app's windows then, `place`: the Agent screen's (left, top,
    width, height)."""
    with _lent_lock:
        running = pid in _lent_follows
        _lent_follows[pid] = [time.monotonic() + _LENT_FOLLOW, front]
        if running:
            return                  # it goes on longer, with your front app as it is now
    threading.Thread(target=_agent_screen_follow_lent, args=(pid, before, place),
                     name="agent-screen-lent-follow", daemon=True).start()


def _agent_screen_follow_lent(pid, before, place):
    """The follow-up itself (_agent_screen_follow_start). It looks every 20 ms
    for a second, then every 50 ms."""
    from AppKit import NSRunningApplication
    x0, y0, wide, high = place
    gave, started = 0, time.monotonic()
    try:
        while True:
            with _lent_lock:
                until, front = _lent_follows[pid]
                if time.monotonic() > until:
                    del _lent_follows[pid]
                    return
            windows = _lent_windows(pid)
            for number, (owner, layer, frame) in windows.items():
                left, top, w, h = frame
                if (number in before or number in _lent_moved or layer not in _LENT_LAYERS or w < 40 or h < 30
                        or (x0 <= left + w / 2 < x0 + wide and y0 <= top + h / 2 < y0 + high)):
                    continue        # it was there, it was moved, it is no real window, or it is on the Agent screen
                to = (x0 + max(0.0, (wide - w) / 2), y0 + max(40.0, (high - h) / 3))
                if _move_window(owner, frame, to):
                    _lent_moved.add(number)
                    app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
                    logger.info("Agent screen: a window of '%s', lent to the agent, came up on your screen after "
                                "the agent's action: it was moved onto the Agent screen",
                                str(app.localizedName() or "") if app is not None else pid)
            now = _front_pid()
            if (front is not None and now not in (None, front) and gave < 3
                    and (now == pid or any(owner == now for owner, _, _ in windows.values()))):
                gave += 1
                if _give_front_back(front):
                    logger.info("Agent screen: an app lent to the agent came in front of your app after the "
                                "agent's action: %s", "your app has the front back" if _front_pid() == front
                                else "your app could not be put in front again")
            time.sleep(0.02 if time.monotonic() - started < 1.0 else 0.05)
    except Exception as error:      # a follow-up never ends the run
        logger.warning("Agent screen: the follow-up of a lent app stopped: %s", error)
        with _lent_lock:
            _lent_follows.pop(pid, None)


# ---- Agent screen: keys there (_type_on_agent_screen: typewrite on a canvas,
# and the last way of _write_text). The keys go the click's way: as events
# handed to the agent's app on the Agent screen, by its process id. Your
# keyboard is not used, and your typing stays with your own app. Each key
# carries its character (CGEventKeyboardSetUnicodeString): a key event made on
# another thread than the main one carries none of its own.

_KEY_RETURN, _KEY_TAB, _KEY_DELETE, _KEY_A = 36, 48, 51, 0
_SHIFT = 1 << 17      # kCGEventFlagMaskShift


def _agent_screen_front(place, pids):
    """The window typed text goes to: the front-most window of layer 0 of the
    agent's apps (`pids`) whose middle is on the Agent screen, by macOS's own
    list, but not a window a click passes through (_agent_screen_passes_clicks).
    Gives (window id, process id), or None."""
    x0, y0, wide, high = place
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                                        kCGNullWindowID) or []
    for about in listed:
        pid, bounds = int(about.get(kCGWindowOwnerPID, -1)), about.get(kCGWindowBounds) or {}
        if pid not in pids or int(about.get(kCGWindowLayer, 0)) != 0:
            continue
        left, top = float(bounds.get("X", 0)), float(bounds.get("Y", 0))
        w, h = float(bounds.get("Width", 0)), float(bounds.get("Height", 0))
        if h <= _MENU_BAR_HIGH and (left, top, w) == tuple(place[:3]):
            continue                                   # its piece of the menu bar
        if (x0 <= left + w / 2 < x0 + wide and y0 <= top + h / 2 < y0 + high
                and not _agent_screen_passes_clicks(int(about[kCGWindowNumber]))):
            return int(about[kCGWindowNumber]), pid
    return None


def _agent_screen_press(pid, code, text, flags=0):
    """One key, down and up, handed to the app `pid` alone: the key `code`,
    typing `text`, with the modifier keys `flags` held and no other."""
    source = CGEventSourceCreate(kCGEventSourceStatePrivate)
    for down in (True, False):
        event = CGEventCreateKeyboardEvent(source, code, down)
        if event is None:
            raise RuntimeError("macOS made no key event")
        CGEventKeyboardSetUnicodeString(event, len(text.encode("utf-16-le")) // 2, text)
        CGEventSetFlags(event, flags)
        CGEventPostToPid(pid, event)


def _still_runs(pid):
    """True while the process `pid` runs (an app a shortcut quit does not)."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except OSError:
        pass
    return True


def _agent_screen_read(pid, wait):
    """Wait, up to `wait` seconds, until the app `pid` has read what was
    handed to it: it has answered a question put after it. True when it has."""
    app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, wait)
    return ax_attr(app, "AXRole") is not None


# ---- Agent screen: a shortcut there (hotkey_on_agent_screen). The shortcut is
# pressed in the agent's app in front on the Agent screen, never on your
# keyboard. One with Cmd presses the app's own menu item that has it, through
# Accessibility: a Cmd shortcut handed to an app that is not in front as keys
# does nothing (measured: Cmd+A and Cmd+F in TextEdit). Any other shortcut,
# and a Cmd one no menu item has (Cmd+Left in a text), goes to the app as its
# keys, the way typing does; they work (measured: arrows with Shift, Option or
# Cmd, Ctrl+A, Cmd+Backspace, forward delete). A key carries its own
# character, also with Ctrl held: Ctrl+A with the character of Ctrl+A does
# nothing (measured).

_CMD, _OPTION, _CONTROL = 1 << 20, 1 << 19, 1 << 18     # kCGEventFlagMask Command, Alternate, Control
_FN, _PAD = 1 << 23, 1 << 21                            # kCGEventFlagMask SecondaryFn, NumericPad
_HOTKEY_KEYS = {    # a key's name: (key code, the character it carries, flags it carries, as a keyboard's)
    "return": (36, "\r", 0), "enter": (36, "\r", 0), "tab": (48, "\t", 0), "space": (49, " ", 0),
    "backspace": (51, chr(0x7F), 0), "delete": (117, chr(0xF728), _FN),
    "escape": (53, chr(0x1B), 0), "esc": (53, chr(0x1B), 0),
    "up": (126, chr(0xF700), _FN | _PAD), "down": (125, chr(0xF701), _FN | _PAD),
    "left": (123, chr(0xF702), _FN | _PAD), "right": (124, chr(0xF703), _FN | _PAD),
    "home": (115, chr(0xF729), _FN), "end": (119, chr(0xF72B), _FN),
    "pageup": (116, chr(0xF72C), _FN), "pagedown": (121, chr(0xF72D), _FN),
    "plus": (24, "+", 0), "minus": (27, "-", 0), "comma": (43, ",", 0), "period": (47, ".", 0),
    "slash": (44, "/", 0), "semicolon": (41, ";", 0), "equal": (24, "=", 0), "equals": (24, "=", 0),
}
_F_KEY_CODES = (122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111)      # F1 to F12
_MENU_REFRESH = 2.0     # an app whose menus are not shown sets which items are on about 1 s after a change
_USERS_OWN = "acts on the user's own Mac, not on an app: it cannot be pressed on the Agent screen"
_SYSTEM_SHORTCUTS = {frozenset(combo.split("+")) for combo in (
    "cmd+tab", "cmd+shift+tab", "cmd+space", "control+space", "cmd+option+space", "cmd+option+escape",
    "control+cmd+q", "cmd+shift+q", "cmd+option+shift+q", "cmd+shift+3", "cmd+shift+4", "cmd+shift+5",
    "control+cmd+shift+3", "control+cmd+shift+4", "cmd+option+h", "cmd+option+d",
    "control+up", "control+down", "control+left", "control+right")}


def _menu_item_on(item, wait):
    """True once the menu item `item` is on, read for up to `wait` seconds.
    An app whose menus are not shown sets which of their items are on only a
    moment after a change (measured: Redo about a second after an Undo), and
    pressing an item that reads as off does nothing."""
    end = time.monotonic() + wait
    while ax_attr(item, "AXEnabled") is False:
        if time.monotonic() >= end:
            return False
        time.sleep(0.05)
    return True


def _hotkey_keys(keys):
    """ "cmd+shift+z" read into (the held keys, the key's code, the character it
    carries, the flags it is pressed with, as written): at most three keys, and
    exactly one that is not held. Letter case, spaces and underscores do not
    count. ValueError, in words:
      - copy, cut and paste (Cmd+C, Cmd+X, Cmd+V): the clipboard is the
        person's own, and the Agent screen shares it with their screen. A copy
        would replace what they copied, and a paste would put their own last
        copy (a password, say) into the agent's app;
      - the shortcuts macOS itself reads from the person's keyboard (Cmd+Tab,
        Spotlight, Lock Screen, Log Out, screenshots, Hide Others, Spaces):
        handed to an app they would do nothing, and the tool would call that
        a success."""
    from pyautogui._pyautogui_osx import keyboardMapping
    wanted = keys.lower().replace(" ", "")
    names = [name.replace("_", "") if len(name) > 1 else name for name in wanted.split("+")]
    if not wanted or not all(names):
        raise ValueError(f"'{keys}' is not a key or a combination")
    if len(names) > 3:
        raise ValueError(f"Maximum 3 keys allowed, got {len(names)}")
    held, key = set(), None
    for name in names:
        if name in ("cmd", "command"):
            held.add("cmd")
        elif name == "shift":
            held.add("shift")
        elif name in ("option", "opt", "alt"):
            held.add("option")
        elif name in ("control", "ctrl"):
            held.add("control")
        elif key is not None:
            raise ValueError(f"'{keys}' names two keys to press: one, with what is held")
        else:
            key = {"esc": "escape", "enter": "return"}.get(name, name)
    if key is None:
        raise ValueError(f"'{keys}' holds keys but presses none")
    if key in _HOTKEY_KEYS:
        code, char, flags = _HOTKEY_KEYS[key]
    elif key[:1] == "f" and key[1:].isdigit() and 1 <= int(key[1:]) <= 12:
        code, char, flags = _F_KEY_CODES[int(key[1:]) - 1], chr(0xF703 + int(key[1:])), _FN
    elif len(key) == 1 and key in keyboardMapping:
        code, char, flags = keyboardMapping[key], key.upper() if "shift" in held else key, 0
    else:
        raise ValueError(f"'{key}' is not a key this tool knows")
    if "cmd" in held and key in ("c", "x", "v"):
        raise ValueError(f"'{wanted}' would use the clipboard, and the clipboard is the user's own (the Agent "
                         "screen shares it with their screen): it cannot be pressed on the Agent screen. To put a "
                         "text somewhere, use input or typewrite.")
    if frozenset(held | {key}) in _SYSTEM_SHORTCUTS:
        raise ValueError(f"'{wanted}' is a shortcut macOS itself handles: it {_USERS_OWN}")
    for name, flag in (("cmd", _CMD), ("shift", _SHIFT), ("option", _OPTION), ("control", _CONTROL)):
        if name in held:
            flags |= flag
    return held, code, char, flags, wanted


class ControllerService:
    def __init__(self, stop_event=None):
        """Initialize the Controller Service"""
        self.elements_mapping = {}
        self.application_name = ""
        self.stop_event = stop_event
        # Where this batch's pointer actions landed, read by data_extraction.
        self.clicks = []
        # An Agent screen run: the screen tools work on the Agent screen
        # (agent_screen/mac/service.py), each by its Agent screen branch, and
        # the person's pointer and keyboard are never touched. Off by default:
        # the main screen. The controller view sets it from the run's `control`.
        self.agent_screen = False
        self._agent_screen_keys = {}   # per app there: the window made key in it (_click_on_agent_screen)
        # Take back (ControllerView.take_back): the process ids of the person's apps they are taking
        # back from the agent right now. No more keys of the agent's go to one of them.
        self.leaving = set()

        trusted = AXIsProcessTrusted()
        if not trusted:
            logger.warning(
                "Accessibility permission NOT granted — mouse clicks will be silently dropped by macOS. "
                "Go to System Settings > Privacy & Security > Accessibility and add this app."
            )
        else:
            logger.info("Accessibility permission OK")

    def release_all_inputs(self):
        """Emergency release all hardware inputs (keyboard + mouse) via pyautogui."""
        # An Agent screen run pressed nothing of the person's: the keys and buttons
        # held now are their own.
        if self.agent_screen:
            return
        try:
            for key in ['shift', 'ctrl', 'alt', 'shiftleft', 'shiftright',
                        'ctrlleft', 'ctrlright', 'altleft', 'altright']:
                pyautogui.keyUp(key)
            pyautogui.mouseUp(button='left')
            pyautogui.mouseUp(button='right')
            logger.info("Emergency release: all inputs released via pyautogui")
        except Exception as e:
            logger.error(f"pyautogui emergency release failed: {e}")

    # ------------------------------------------------------------------
    # Quartz primitives — single source per interaction
    # The move and click MUST share the same event source or macOS
    # drops the click silently.
    # ------------------------------------------------------------------

    def _quartz_source(self):
        """Create a Private event source — required for clicks to register."""
        return CGEventSourceCreate(kCGEventSourceStatePrivate)

    def _force_focus_target_app(self):
        """Re-activate the topmost app on the built-in display before clicking.

        After extract_all() scans the AX tree it restores focus to the calling
        process (this agent).  macOS treats the first click on an inactive
        window as an activation click rather than an element click, so we must
        bring the target app back to front before posting Quartz events.
        Mirrors the force_focus_main() step from element/click.py.
        """
        try:
            screen = get_screen()
            top, _ = _find_topmost_app_on_screen(screen)
            target_pid = top["pid"] if top else None

            if target_pid is None:
                finder = find_app("com.apple.finder")
                if finder:
                    target_pid = finder.processIdentifier()

            if target_pid is None:
                return

            ws = NSWorkspace.sharedWorkspace()
            for app in ws.runningApplications():
                if app.processIdentifier() == target_pid:
                    app.activateWithOptions_(NSApplicationActivateIgnoringOtherApps)
                    time.sleep(0.5)
                    return
        except Exception as e:
            logger.warning(f"force_focus_target_app failed: {e}")

    def _target_app_in_front(self):
        """True when the app a click is for (_force_focus_target_app) is the
        front app already."""
        top, _ = _find_topmost_app_on_screen(get_screen())
        return top is not None and top["pid"] == _front_pid()

    def _warp_move_click(self, x, y, click_count=1, at_once=False):
        """
        Full click sequence with ONE event source (proven working approach):
        force-focus target app → warp cursor → move event → click down/up.

        In an Agent screen run the click is made on the Agent screen instead
        (_click_on_agent_screen): the same point and count, the agent's mouse
        there first. It never falls through to the real pointer.

        `at_once` (input): the press comes with none of the rests in front of
        it. An app that is not in front is still brought there first, and
        waited for.
        """
        if self.agent_screen:
            self._click_on_agent_screen(x, y, click_count)
            return

        if not (at_once and self._target_app_in_front()):
            self._force_focus_target_app()

        point = CGPointMake(float(x), float(y))
        source = self._quartz_source()

        # Warp cursor physically
        CGWarpMouseCursorPosition(point)
        CGAssociateMouseAndMouseCursorPosition(True)
        if not at_once:
            time.sleep(0.5)

        # Move event (same source)
        move = CGEventCreateMouseEvent(
            source, kCGEventMouseMoved, point, kCGMouseButtonLeft
        )
        if move is None:
            logger.error("Quartz: failed to create move event")
            return
        CGEventPost(kCGHIDEventTap, move)
        if not at_once:
            time.sleep(0.3)

        # Click down/up (same source)
        for i in range(1, click_count + 1):
            down = CGEventCreateMouseEvent(
                source, kCGEventLeftMouseDown, point, kCGMouseButtonLeft
            )
            up = CGEventCreateMouseEvent(
                source, kCGEventLeftMouseUp, point, kCGMouseButtonLeft
            )
            if down is None or up is None:
                logger.error(f"Quartz: failed to create click events (pass {i})")
                return

            CGEventSetIntegerValueField(down, kCGMouseEventClickState, i)
            CGEventSetIntegerValueField(up, kCGMouseEventClickState, i)
            CGEventSetLocation(down, point)
            CGEventSetLocation(up, point)

            CGEventPost(kCGHIDEventTap, down)
            time.sleep(0.08)
            CGEventPost(kCGHIDEventTap, up)
            if i < click_count:
                time.sleep(0.06)

    def _warp_move_right_click(self, x, y):
        """
        Full right-click sequence with ONE event source.

        In an Agent screen run the right click is made on the Agent screen
        instead (_click_on_agent_screen), the agent's mouse there first. It
        never falls through to the real pointer.
        """
        if self.agent_screen:
            self._click_on_agent_screen(x, y, right=True)
            return

        self._force_focus_target_app()

        point = CGPointMake(float(x), float(y))
        source = self._quartz_source()

        CGWarpMouseCursorPosition(point)
        CGAssociateMouseAndMouseCursorPosition(True)
        time.sleep(0.5)

        move = CGEventCreateMouseEvent(
            source, kCGEventMouseMoved, point, kCGMouseButtonLeft
        )
        if move is None:
            logger.error("Quartz: failed to create move event")
            return
        CGEventPost(kCGHIDEventTap, move)
        time.sleep(0.3)

        down = CGEventCreateMouseEvent(
            source, kCGEventRightMouseDown, point, kCGMouseButtonRight
        )
        up = CGEventCreateMouseEvent(
            source, kCGEventRightMouseUp, point, kCGMouseButtonRight
        )
        if down is None or up is None:
            logger.error("Quartz: failed to create right-click events")
            return

        CGEventSetIntegerValueField(down, kCGMouseEventClickState, 1)
        CGEventSetIntegerValueField(up, kCGMouseEventClickState, 1)
        CGEventSetLocation(down, point)
        CGEventSetLocation(up, point)

        CGEventPost(kCGHIDEventTap, down)
        time.sleep(0.08)
        CGEventPost(kCGHIDEventTap, up)

    def _warp_cursor_only(self, x, y):
        """
        Just warp + move (for scroll, drag start). No click.
        Returns the source so drag can reuse it.
        """
        point = CGPointMake(float(x), float(y))
        source = self._quartz_source()

        CGWarpMouseCursorPosition(point)
        CGAssociateMouseAndMouseCursorPosition(True)
        time.sleep(0.5)

        move = CGEventCreateMouseEvent(
            source, kCGEventMouseMoved, point, kCGMouseButtonLeft
        )
        if move:
            CGEventPost(kCGHIDEventTap, move)
        time.sleep(0.3)

        return source

    def _quartz_mouse_down(self, source, x, y):
        """Mouse down using provided source."""
        point = CGPointMake(float(x), float(y))
        down = CGEventCreateMouseEvent(
            source, kCGEventLeftMouseDown, point, kCGMouseButtonLeft
        )
        if down is None:
            logger.error("Quartz: failed to create mouseDown event")
            return
        CGEventSetIntegerValueField(down, kCGMouseEventClickState, 1)
        CGEventSetLocation(down, point)
        CGEventPost(kCGHIDEventTap, down)

    def _quartz_mouse_up(self, source, x, y):
        """Mouse up using provided source."""
        point = CGPointMake(float(x), float(y))
        up = CGEventCreateMouseEvent(
            source, kCGEventLeftMouseUp, point, kCGMouseButtonLeft
        )
        if up is None:
            logger.error("Quartz: failed to create mouseUp event")
            return
        CGEventSetIntegerValueField(up, kCGMouseEventClickState, 1)
        CGEventSetLocation(up, point)
        CGEventPost(kCGHIDEventTap, up)

    # ---- Agent screen: the click there (the part "Agent screen" above the class).
    # The Agent screen itself (agent_screen/mac/service.py) only makes the display
    # and draws the agent's mouse in the app's live views.

    def _click_on_agent_screen(self, x, y, clicks=1, right=False, at_once=False):
        """An Agent screen run: `clicks` clicks of the left button at a point of
        the Agent screen (2 is a double click, 3 a triple click), or a right
        click, in the points all screens share, as the scan's boxes are.

        First the agent's mouse in the app's live views travels to the point
        and presses there (agent_screen().mouse_to: half a second), and the
        click goes out while it is down; then it comes up again, as on
        Windows. A Stop meanwhile sends nothing. The click goes to the window
        of the agent's apps at the point (_agent_screen_window_at), as events
        handed to its app: your pointer does not move and nothing comes in
        front. A menu the click opens does not get your keyboard (the part
        "the keyboard stays with you" above the class). Raised, with the
        reason, when it was not made.

        `at_once` (input): the click goes out while the mouse still travels
        there, and the caller lets the mouse come up (mouse_up)."""
        from ...agent_screen.mac.service import agent_screen
        screen = agent_screen()
        pressed = time.monotonic() + screen.mouse_to(x, y)
        held = []
        try:
            while True:
                if self.stop_event and self.stop_event.is_set():
                    raise RuntimeError("Stopped by user")
                if at_once or time.monotonic() >= pressed:
                    break
                time.sleep(0.02)
            pids = screen.pids()
            found = _agent_screen_window_at(screen.place, pids, x, y)
            if found is None:
                raise RuntimeError(f"no window of the agent's apps is at {x:.0f},{y:.0f} on the Agent screen")
            window, pid, layer, left, top = found
            held = _agent_screen_keyboard_hold(pids, pid)     # from here the agent's app is refused the keyboard
            shown = _agent_screen_popups(pid) if right else set()
            # A menu or another pop-up (layer above 0) is left as it is: its app follows it already.
            if layer == 0 and not (self._agent_screen_keys.get(pid) == window
                                   and ax_attr(AXUIElementCreateApplication(pid), "AXFrontmost") is not False):
                _agent_screen_make_key(pid, window)
                self._agent_screen_keys[pid] = window
            where = _agent_screen_calls()[0]
            source, point = self._quartz_source(), CGPointMake(float(x), float(y))
            down, up, button = ((kCGEventRightMouseDown, kCGEventRightMouseUp, kCGMouseButtonRight) if right
                                else (kCGEventLeftMouseDown, kCGEventLeftMouseUp, kCGMouseButtonLeft))
            count = 1 if right else clicks
            for click in range(1, count + 1):
                for kind in (down, up):
                    event = CGEventCreateMouseEvent(source, kind, point, button)
                    if event is None:
                        raise RuntimeError("macOS made no mouse event")
                    CGEventSetIntegerValueField(event, kCGMouseEventClickState, click)
                    CGEventSetIntegerValueField(event, _FIELD_BUTTON, button)
                    CGEventSetIntegerValueField(event, _FIELD_WINDOW, window)
                    where(event.__c_void_p__(), _Point(x - left, y - top))   # the point inside the window
                    CGEventSetFlags(event, 0)                                # no modifier key held
                    CGEventPostToPid(pid, event)
                    if kind == down:
                        time.sleep(0.03)                     # a real click has one
                if click < count:
                    time.sleep(0.08)                         # well inside the double click time
            # The keyboard is held until the app has taken the click: it has
            # answered a question put after it, and a right click's menu shows.
            waited = time.monotonic() + _KEYBOARD_WAIT
            app = AXUIElementCreateApplication(pid)
            AXUIElementSetMessagingTimeout(app, _KEYBOARD_WAIT)
            ax_attr(app, "AXRole")
            while right and time.monotonic() < waited and not (_agent_screen_popups(pid) - shown):
                time.sleep(0.01)
        finally:
            try:
                _agent_screen_keyboard_free(held)
            finally:
                if not at_once:
                    screen.mouse_up()    # after a failure or a Stop too, or the arrow stays down

    def _drag_on_agent_screen(self, x, y, to_x, to_y):
        """drag_drop on the Agent screen: the left button is pressed at
        (x, y), moved to (to_x, to_y) and let go there, as on your screen
        (drag). The events go to the window at (x, y), as a click's do: a
        window of the agent's apps, else the desktop there, whose icons are
        Finder's (_agent_screen_desktop_at). The agent's mouse travels to the
        first point and presses, as for a click, then travels on pressed to
        the second, and the events go out along its way. A drag that starts a
        drag and drop, as a folder dragged onto another, ends where the events
        say, not where your pointer is (measured). Your pointer does not move
        and your keyboard stays yours (the part "the keyboard stays with you").
        A Stop before the press sends nothing. Raised, with the reason, when it
        was not made."""
        from ...agent_screen.mac.service import agent_screen, _eased
        screen = agent_screen()
        pressed = time.monotonic() + screen.mouse_to(x, y)
        held = []
        try:
            while time.monotonic() < pressed:
                if self.stop_event and self.stop_event.is_set():
                    raise RuntimeError("Stopped by user")
                time.sleep(0.02)
            pids = screen.pids()
            found = _agent_screen_window_at(screen.place, pids, x, y) or _agent_screen_desktop_at(screen.place, x, y)
            if found is None:
                raise RuntimeError(f"no window of the agent's apps and no desktop is at {x:.0f},{y:.0f} "
                                   "on the Agent screen")
            window, pid, layer, left, top = found
            held = _agent_screen_keyboard_hold(pids, pid)     # from here the agent's app is refused the keyboard
            if layer == 0 and not (self._agent_screen_keys.get(pid) == window
                                   and ax_attr(AXUIElementCreateApplication(pid), "AXFrontmost") is not False):
                _agent_screen_make_key(pid, window)
                self._agent_screen_keys[pid] = window
            where, source = _agent_screen_calls()[0], self._quartz_source()

            def post(kind, at_x, at_y):
                event = CGEventCreateMouseEvent(source, kind, CGPointMake(float(at_x), float(at_y)), kCGMouseButtonLeft)
                if event is None:
                    raise RuntimeError("macOS made no mouse event")
                CGEventSetIntegerValueField(event, kCGMouseEventClickState, 1)
                CGEventSetIntegerValueField(event, _FIELD_BUTTON, kCGMouseButtonLeft)
                CGEventSetIntegerValueField(event, _FIELD_WINDOW, window)
                where(event.__c_void_p__(), _Point(at_x - left, at_y - top))   # the point inside the window
                CGEventSetFlags(event, 0)                                      # no modifier key held
                CGEventPostToPid(pid, event)

            post(kCGEventLeftMouseDown, x, y)
            time.sleep(0.05)                                 # a real press has one
            start = time.monotonic()
            travel = screen.mouse_drag_to(to_x, to_y)
            steps = 20
            for step in range(1, steps + 1):                 # along the agent's mouse, as it travels
                time.sleep(max(0.0, start + travel * step / steps - time.monotonic()))
                part = _eased(step / steps)
                post(kCGEventLeftMouseDragged, x + (to_x - x) * part, y + (to_y - y) * part)
            post(kCGEventLeftMouseUp, to_x, to_y)
            _agent_screen_read(pid, _KEYBOARD_WAIT)
        finally:
            try:
                _agent_screen_keyboard_free(held)
            finally:
                screen.mouse_up()    # after a failure or a Stop too, or the arrow stays down
        logger.info(f"Agent screen: dragged from ({x}, {y}) to ({to_x}, {to_y})")
        return {"status": "success", "action": "drag", "start": (x, y), "end": (to_x, to_y)}

    def _scroll_on_agent_screen(self, index, element_info, direction):
        """scroll on the Agent screen, as on your screen: three scrolls of
        five lines at the middle of the element, a twentieth of a second
        apart. They go as events to the window of the agent's apps there
        (_agent_screen_window_at), once the agent's mouse is there; it does
        not press. Your pointer does not move and nothing comes in front. A
        Stop before it is there sends nothing."""
        from ...agent_screen.mac.service import agent_screen
        # A positive sideways value scrolls left, as a positive one up or down scrolls up (measured in TextEdit).
        lines = {"up": (5, 0), "down": (-5, 0), "left": (0, 5), "right": (0, -5)}.get(str(direction).lower())
        if lines is None:
            return {"status": "error", "action": "scroll", "index": index,
                    "message": f"Invalid scroll direction: {direction}. Use 'up', 'down', 'left', or 'right'"}
        rect = element_info.get('visible_rect') or element_info['rect']
        x = rect.left + (rect.right - rect.left) // 2
        y = rect.top + (rect.bottom - rect.top) // 2
        screen = agent_screen()
        there = time.monotonic() + screen.mouse_to(x, y, press=False)
        while time.monotonic() < there:
            if self.stop_event and self.stop_event.is_set():
                return {"status": "stopped", "action": "scroll", "index": index, "message": "Stopped by user"}
            time.sleep(0.02)
        found = _agent_screen_window_at(screen.place, screen.pids(), x, y)
        if found is None:
            return {"status": "error", "action": "scroll", "index": index,
                    "message": f"no window of the agent's apps is at {x:.0f},{y:.0f} on the Agent screen"}
        window, pid, _, left, top = found
        where, source = _agent_screen_calls()[0], self._quartz_source()
        for _ in range(3):
            event = CGEventCreateScrollWheelEvent(source, kCGScrollEventUnitLine, 2, *lines)
            if event is None:
                return {"status": "error", "action": "scroll", "index": index, "message": "macOS made no scroll event"}
            CGEventSetLocation(event, CGPointMake(float(x), float(y)))
            CGEventSetIntegerValueField(event, _FIELD_WINDOW, window)
            where(event.__c_void_p__(), _Point(x - left, y - top))   # the point inside the window
            CGEventSetFlags(event, 0)
            CGEventPostToPid(pid, event)
            time.sleep(0.05)
        _agent_screen_read(pid, 3.0)
        self._note_click(index, x, y)
        logger.info(f"Agent screen: scrolled element {index} {direction} at ({x}, {y})")
        time.sleep(0.5)
        return {"status": "success", "action": "scroll", "index": index,
                "direction": direction, "element_name": element_info.get('name', 'Unknown')}

    def screenshot_on_agent_screen(self, rect, index, folder):
        """The screenshot tool on the Agent screen, done as the screenshot
        service does it on your screen (tool/screenshot.rs): the element's
        rectangle, in the points all screens share, is cut out of the Agent
        screen's picture, the one the agent sees, and saved as
        screenshot_<element>_<date>_<time>.png in `folder` (the shell tool's
        folder), or on the Desktop when there is none. A part of the rectangle
        outside the picture stays empty (transparent)."""
        from datetime import datetime
        from pathlib import Path
        from ...agent_screen.mac.service import agent_screen
        try:
            screen = agent_screen()
            picture = screen.picture()
            if picture is None or not screen.place:
                return {"status": "error", "action": "screenshot", "message": "Failed to capture the Agent screen"}
            x, y, wide, _ = screen.place
            scale = picture.width / wide                     # pixels a point
            left, top = int((rect.left - x) * scale), int((rect.top - y) * scale)
            right, bottom = int((rect.right - x) * scale), int((rect.bottom - y) * scale)
            if right < left:
                raise RuntimeError("Coordinate 'right' is less than 'left'")
            if bottom < top:
                raise RuntimeError("Coordinate 'lower' is less than 'upper'")
            if right == left or bottom == top:
                raise RuntimeError("cannot write empty image")
            piece = picture.convert("RGBA").crop((left, top, right, bottom))
            where = Path(folder) if folder and os.path.isdir(str(folder)) else Path.home() / "Desktop"
            path = where / f"screenshot_{index}_{datetime.now().strftime('%Y-%m-%d_%H-%M-%S')}.png"
            piece.save(path, "PNG")
        except Exception as e:
            logger.error(f"Screenshot capture failed: {e}")
            return {"status": "error", "action": "screenshot", "message": f"Screenshot failed: {e}"}
        logger.info(f"Screenshot saved: {path}")
        return {"status": "success", "action": "screenshot", "message": f"Image saved at: {path}", "path": str(path)}

    def front_pid(self):
        """The process id of the app in front on your screen, as the window
        server tells it; None when it does not."""
        return _front_pid()

    def give_front_back(self, pid):
        """After app_exchange take: the app that was in front on your screen
        (`pid`) is put in front again when the take took that from it
        (_give_front_back)."""
        if _give_front_back(pid):
            logger.info("app_exchange: the take took the front app on your screen: %s",
                        "it was given back" if _front_pid() == pid else "it could not be given back")

    def bring_in_front(self, pid, harder=False):
        """app_exchange: the app `pid`, sent to your screen, is put in front
        there, so its window is on top and has your keyboard (_give_front_back;
        when your screen shows another Space, macOS goes to the app's). With
        `harder`, for a second try: AppKit is asked too, for every window of
        the app, and its main window is raised. Gives whether it is the front
        app."""
        from AppKit import NSRunningApplication, NSApplicationActivateAllWindows
        _give_front_back(pid)
        if harder:
            app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
            if app is not None and not app.isTerminated():
                app.activateWithOptions_(NSApplicationActivateAllWindows | NSApplicationActivateIgnoringOtherApps)
            window = ax_attr(AXUIElementCreateApplication(pid), "AXMainWindow")
            if window is not None:
                AXUIElementPerformAction(window, "AXRaise")
        return _front_pid() == pid

    def forget_key_window(self, pid):
        """app_exchange: the app was yours to work in on your screen for a
        while, with a key window of its own choosing. The window made key in
        it on the Agent screen is known no longer, so the next keys there
        make it key again (_agent_screen_key_window)."""
        self._agent_screen_keys.pop(pid, None)

    def switch_app_on_agent_screen(self, app_id):
        """switch_app on the Agent screen: the app with that id in the last
        <switch_app> sent (the Agent screen's list, AgentScreenScanner's
        _switch_ids) gets its window on top of the other windows there: its
        main window, else its first (of an app of yours lent to the agent by
        app_exchange take: of those on the Agent screen), raised through
        Accessibility, as the Agent screen program raises an app it opens
        (`raise` in Mac_CUA.rs).
        The app is not made the front app, so your front app and your keyboard
        stay yours. A hidden app is shown first (unhide brings nothing in
        front) and a minimized window comes back. Nothing is opened or closed;
        on your screen the tool is mac/controller/tool/switch_app.rs."""
        from AppKit import NSRunningApplication
        from ..tree.element import AgentScreenScanner
        from ...agent_screen.mac.service import agent_screen
        listed = AgentScreenScanner._switch_ids
        try:
            pid = listed.get(int(app_id))
        except (TypeError, ValueError):
            pid = None
        if pid is None:
            have = ", ".join(f"[{number}]" for number in listed) or "none"
            return {"status": "error", "action": "switch_app", "id": app_id,
                    "message": f"No app has id {app_id} in <switch_app> (its ids now: {have}). "
                               "The selected one is on top already."}
        screen = agent_screen()
        app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
        if app is None or app.isTerminated() or pid not in screen.pids():
            return {"status": "error", "action": "switch_app", "id": app_id,
                    "message": f"App [{app_id}] of <switch_app> has been closed."}
        name = str(app.localizedName() or "")
        if app.isHidden():
            app.unhide()
        app_ax = AXUIElementCreateApplication(pid)
        x, y, wide, high = screen.place
        lent = screen.lent()

        def here(window):          # its middle is on the Agent screen
            frame = get_frame(window)
            return bool(frame) and (x <= frame["x"] + frame["width"] / 2 < x + wide
                                    and y <= frame["y"] + frame["height"] / 2 < y + high)

        # A lent app (app_exchange take) has windows on your screen too: of it, one on the Agent screen.
        window = next((window for window in [ax_attr(app_ax, "AXMainWindow"), *(ax_attr(app_ax, "AXWindows") or [])]
                       if window is not None and (pid not in lent or here(window))), None)
        if window is None:
            return {"status": "error", "action": "switch_app", "id": app_id, "app": name,
                    "message": f"'{name}' has no window to bring on top."}
        if ax_attr(window, "AXMinimized"):
            AXUIElementSetAttributeValue(window, "AXMinimized", False)
        AXUIElementPerformAction(window, "AXRaise")
        place = {"x": x, "y": y, "width": wide, "height": high}
        late = time.monotonic() + 1.0
        while True:
            front = _apps_front_to_back(place, screen.pids())    # the agent's apps there, front to back
            if front and front[0][0] == pid:
                break
            if time.monotonic() > late:
                return {"status": "error", "action": "switch_app", "id": app_id, "app": name,
                        "message": f"'{name}' did not come on top."}
            time.sleep(0.05)
        time.sleep(0.5)            # it has drawn itself in front by the next look
        logger.info(f"switch_app: [{app_id}] '{name}' is on top of the Agent screen")
        return {"status": "success", "action": "switch_app", "id": app_id, "app": name,
                "message": f"'{name}' is on top now."}

    def _agent_screen_key_window(self, pid, window, pids):
        """Make `window` key inside its app before keys go to it, as a click
        does (_agent_screen_make_key), with your keyboard held meanwhile. Not
        again for the window made key last, while its app still takes itself
        for active."""
        if (self._agent_screen_keys.get(pid) == window
                and ax_attr(AXUIElementCreateApplication(pid), "AXFrontmost") is not False):
            return
        held = _agent_screen_keyboard_hold(pids, pid)
        try:
            _agent_screen_make_key(pid, window)
            self._agent_screen_keys[pid] = window
            _agent_screen_read(pid, _KEYBOARD_WAIT)
        finally:
            _agent_screen_keyboard_free(held)

    def _type_on_agent_screen(self, pid, text):
        """`text` typed into the agent's app `pid` on the Agent screen, where
        its cursor is. Each character is a key press that carries it, on its own
        key where a US keyboard has one (with Shift when it needs it), else on
        the A key: the app gets the character itself, whatever keyboard is
        set. A line end is the Return key and a tab the Tab key, so the app
        does with them what it does with a real press; another control
        character is dropped, as on Windows: a keyboard makes one only with
        Ctrl. A Return or Tab may open a window, so your keyboard is held for
        it until the app has read it, as for a click. Gives (characters done,
        characters in all): fewer at a Stop. RuntimeError when the person takes
        the app back meanwhile (ControllerView.take_back): no more keys go to
        it."""
        from pyautogui._pyautogui_osx import keyboardMapping
        from ...agent_screen.mac.service import agent_screen
        pids = agent_screen().pids()
        text = text.replace("\r\n", "\n").replace("\r", "\n")
        done = 0
        for char in text:
            if self.stop_event and self.stop_event.is_set():
                break
            if pid in self.leaving:
                # Not a Stop: the step ends as one that failed, and the run goes on.
                raise RuntimeError("the user is taking this app back: the rest was not typed")
            if char in "\n\t":
                held = _agent_screen_keyboard_hold(pids, pid)
                try:
                    _agent_screen_press(pid, *((_KEY_RETURN, "\r") if char == "\n" else (_KEY_TAB, "\t")))
                    _agent_screen_read(pid, _KEYBOARD_WAIT)
                finally:
                    _agent_screen_keyboard_free(held)
            elif ord(char) >= 0x20 and char != "\x7f":
                _agent_screen_press(pid, keyboardMapping.get(char, _KEY_A), char,
                                    _SHIFT if pyautogui.isShiftCharacter(char) else 0)
                time.sleep(0.002)
            done += 1
        _agent_screen_read(pid, 3.0)      # a busy app is waited for, up to 3 s, as on Windows
        return done, len(text)

    def _input_on_agent_screen(self, index, element_info, value):
        """input on the Agent screen, done as on your screen: the element is
        clicked (_click_on_agent_screen), all its text is selected through
        Accessibility, and the value is pasted over it once with the app's own
        Paste menu item (a Cmd+V would not reach an app that is not in front).
        The click goes out while the agent's mouse travels there, and the text
        goes in as the mouse arrives, 0.18 s after the app took the click at
        the earliest: a page may open another box on the click, and the cursor
        goes there (0.1 s was too early for one that took 0.15 s). Nothing is
        read back and written again another way (see ControllerService.input).
        An empty value deletes the selection with the Delete key handed to the
        app. Your mouse and keyboard are not used, and your clipboard only for
        the paste, saved and put back.

        Nothing is written unless the click put the cursor in the element:
        the app's focused element must hold the point clicked. Otherwise the
        value would go to what had the cursor before."""
        from ...agent_screen.mac.service import agent_screen, _MOUSE_TRAVEL
        x, y = self._get_click_coords_for_element(element_info)
        value = "" if value is None else str(value)
        screen = agent_screen()
        there = time.monotonic() + _MOUSE_TRAVEL
        try:
            try:
                self._click_on_agent_screen(x, y, at_once=True)
            except RuntimeError as e:
                status = "stopped" if str(e) == "Stopped by user" else "error"
                return {"status": status, "action": "input", "index": index, "message": str(e)}
            ready = max(there, time.monotonic() + 0.18) - 0.05     # _paste_text takes the 0.05 s itself
            self._note_click(index, x, y)
            found = _agent_screen_window_at(screen.place, screen.pids(), x, y)
            pid = found[1] if found else None
            item = _menu_item(pid, "V") if found and value else None
            while time.monotonic() < ready and not (self.stop_event and self.stop_event.is_set()):
                time.sleep(0.01)
            focused = _focused(pid) if found else None
            if not _holds(focused, x, y):
                return {"status": "error", "action": "input", "index": index,
                        "message": f"the click did not put the cursor in element {index}: nothing was deleted or typed"}
            try:
                self._select_all(focused, pid)
            except RuntimeError as e:
                return {"status": "error", "action": "input", "index": index, "message": f"element {index}: {e}"}
            if self.stop_event and self.stop_event.is_set():
                return {"status": "stopped", "action": "input", "index": index, "message": "Stopped by user"}
            if value:
                if item is None:
                    return {"status": "error", "action": "input", "index": index,
                            "message": f"element {index}: the app has no Paste menu item: nothing was written. Use typewrite."}
                pressed = []

                def press():
                    # The app turns its Paste item on about a second after the
                    # text is on the clipboard (measured in TextEdit); pressed
                    # while it reads off, it pastes nothing.
                    if _menu_item_on(item, _MENU_REFRESH):
                        pressed.append(AXUIElementPerformAction(item, "AXPress") == 0)
                try:
                    self._paste_text(value, press, field=focused)
                except _ClipboardUnavailable as e:
                    return {"status": "error", "action": "input", "index": index,
                            "message": f"the clipboard is not available ({e}): nothing was written. Use typewrite."}
                if not any(pressed):
                    return {"status": "error", "action": "input", "index": index,
                            "message": f"element {index}: the app's Paste menu item stayed off: nothing was pasted. Use typewrite."}
            else:
                _agent_screen_press(pid, _KEY_DELETE, "\x7f")
                time.sleep(0.22)
        finally:
            screen.mouse_up()        # after a failure or a Stop too, or the arrow stays down
        logger.info(f"Agent screen: input of {len(value)} characters into element {index}, pasted")
        return {"status": "success", "action": "input", "index": index, "value": value,
                "element_name": element_info.get('name', 'Unknown'),
                "message": "verify yourself using Raw Vision"}

    def _typewrite_on_agent_screen(self, text):
        """typewrite on the Agent screen, into the agent's window in front
        there (_agent_screen_front), where its cursor is: written as into a
        text field (_write_text) when a text field has the cursor, else typed
        key by key (_type_on_agent_screen), as on a canvas."""
        from ...agent_screen.mac.service import agent_screen
        if not text:
            return {"status": "error", "action": "typewrite", "message": "typewrite needs the text to type"}
        text = str(text)
        screen = agent_screen()
        pids = screen.pids()
        found = _agent_screen_front(screen.place, pids)
        if found is None:
            return {"status": "error", "action": "typewrite", "text": text,
                    "message": "no app of the agent's is open on the Agent screen to type in: open one first"}
        window, pid = found
        try:
            self._agent_screen_key_window(pid, window, pids)
            field = _focused(pid)
            if _text_field(field):
                how = self._write_text(field, text, whole=False, pid=pid)
            else:
                done, total = self._type_on_agent_screen(pid, text)
                how = "typed" if done == total else "stopped"
        except RuntimeError as e:
            return {"status": "error", "action": "typewrite", "text": text, "message": str(e)}
        if how == "stopped":
            return {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}
        time.sleep(0.22)       # the rest after typing, as below and on Windows
        logger.info(f"Agent screen: typewrite of {len(text)} characters, {how}")
        return {"status": "success", "action": "typewrite", "text": text, "message": "verify yourself using visual"}

    def hotkey_on_agent_screen(self, shortcut):
        """The hotkey tool on the Agent screen (see "a shortcut there" at the
        top): the shortcut is pressed in the agent's window in front there
        (_agent_screen_front), made key inside its app as for typing. With
        Cmd, the app's own menu item with that shortcut is pressed, once it is
        on (_menu_item_on), and not when it stays off; else, and for a Cmd
        shortcut no menu item has, its keys go to the app alone. A
        shortcut may open a window, so your keyboard is held for it until the
        app has read it, as for a click. Answers as the hotkey service does."""
        from ...agent_screen.mac.service import agent_screen
        try:
            held, code, char, flags, wanted = _hotkey_keys(str(shortcut or ""))
        except ValueError as e:
            return {"status": "error", "action": "hotkey", "shortcut": shortcut, "message": str(e)}
        if self.stop_event and self.stop_event.is_set():
            return {"status": "stopped", "action": "hotkey", "shortcut": shortcut, "message": "Stopped by user"}
        screen = agent_screen()
        pids = screen.pids()
        found = _agent_screen_front(screen.place, pids)
        if found is None:
            return {"status": "error", "action": "hotkey", "shortcut": shortcut,
                    "message": "no app of the agent's is open on the Agent screen to press keys in: open one first"}
        window, pid = found
        try:
            self._agent_screen_key_window(pid, window, pids)
            mods = (1 if "shift" in held else 0) | (2 if "option" in held else 0) | (4 if "control" in held else 0)
            item = _menu_item(pid, char, mods, code) if "cmd" in held else None
            if item is not None and not _menu_item_on(item, _MENU_REFRESH):
                return {"status": "error", "action": "hotkey", "shortcut": shortcut,
                        "message": f"'{wanted}' is the app's menu item '{ax_attr(item, 'AXTitle') or ''}', and it "
                                   "is off in the app now: nothing was done"}
            held_keyboard = _agent_screen_keyboard_hold(pids, pid)
            try:
                if item is not None:
                    AXUIElementSetMessagingTimeout(item, 1.0)    # a menu item that opens a dialog answers late
                    AXUIElementPerformAction(item, "AXPress")
                else:
                    _agent_screen_press(pid, code, char, flags)
                _agent_screen_read(pid, _KEYBOARD_WAIT)
            finally:
                _agent_screen_keyboard_free(held_keyboard)
        except RuntimeError as e:
            return {"status": "error", "action": "hotkey", "shortcut": shortcut, "message": str(e)}
        if not _agent_screen_read(pid, 3.0) and _still_runs(pid):    # a busy app: waited for up to 3 s
            return {"status": "error", "action": "hotkey", "shortcut": shortcut,
                    "message": f"the app was busy and has not read '{wanted}' yet: it may arrive late. "
                               "Look before going on."}
        time.sleep(0.1)       # what the shortcut set off has begun when the tool answers, as on Windows
        logger.info(f"Agent screen: sent shortcut {shortcut}, "
                    f"{'its menu item ' + repr(str(ax_attr(item, 'AXTitle') or '')) if item is not None else 'as keys'}")
        return {"status": "success", "action": "hotkey", "shortcut": shortcut}

    # ------------------------------------------------------------------
    # Click coordinate calculation
    # ------------------------------------------------------------------

    def _get_click_coords_for_element(self, element_info):
        """The element's geometric center. That is the click point.

        The rect is where the element is now (_live_rects): the scan's, moved
        with the element when an action since the scan moved it.

        Deliberately simple, and deliberately pure arithmetic on the rect the
        scanner already resolved - no screen sampling. The previous version
        grabbed the element's pixels and clicked the "ink centroid" instead.
        That cost a ~250ms screencapture on EVERY click and mixed coordinate
        spaces: rects are CG points, but ImageGrab returns the crop at backing
        resolution (2x on Retina), so a pixel centroid was added to a
        point-space origin and the click landed up to a full element-size
        down-and-right - outside the element, on whatever sits below it.

        The center is also what the annotated screenshot shows the model, so
        the click now lands where the model was told the element is. Same rule
        every mainstream automation stack uses.

        Partially visible elements click the center of `visible_rect`, so the
        point is on the part actually on screen rather than the middle of a
        clipped box.

        One exception: when the center is on none of the element's children,
        it is a gap between them. A Google result link is the site header row
        plus the title below it; its frame is their union, and the center sits
        right of the header, above the title - dead page space the click falls
        through (Chrome's own AX hit-test still reports the link there, so it
        cannot catch this). The click then goes to the largest child instead,
        the title, which is still inside the box the model was shown.
        """
        rect, visible_rect = self._live_rects(element_info)
        visibility = element_info.get('visibility', 'full')
        if visibility.startswith('partial'):
            rect = visible_rect

        if element_info.get('type') in _EDITABLE_TYPES:
            return self._rect_center(rect)
        return self._point_on_content(element_info.get('ax_element'), rect)

    @staticmethod
    def _live_rects(element_info):
        """The element's rect and visible rect where it is NOW. The scan gave
        them where it was then, and an action before this one, in the same
        turn, can have moved it (Gmail's To turns an address into a chip, its
        row grows, and Subject moves down). Its Accessibility frame, which is
        what the scan's rect was made of, is read again, and the visible rect
        moves with it. Of a frame that changed only the part in view counts
        (_in_view): a text box grows with its text, and the middle of one
        longer than its window lies outside the window. An element with no
        Accessibility handle (an OCR line), or one that no longer gives a
        frame, keeps the scan's rects."""
        rect = element_info['rect']
        visible = element_info.get('visible_rect') or rect
        ax_el = element_info.get('ax_element')
        frame = get_frame(ax_el) if ax_el is not None else None
        if not frame or frame["width"] <= 0 or frame["height"] <= 0:
            return rect, visible
        now = Rect(int(frame["x"]), int(frame["y"]),
                   int(frame["x"] + frame["width"]), int(frame["y"] + frame["height"]))
        dx, dy = now.left - rect.left, now.top - rect.top
        if now != rect:
            now = _in_view(ax_el, now)
        moved = Rect(max(now.left, visible.left + dx), max(now.top, visible.top + dy),
                     min(now.right, visible.right + dx), min(now.bottom, visible.bottom + dy))
        if moved.right <= moved.left or moved.bottom <= moved.top:
            moved = now
        if (dx, dy) != (0, 0):
            logger.info(f"Element '{element_info.get('name', '')}' moved by ({dx}, {dy}) since the scan")
        return now, moved

    @staticmethod
    def _rect_center(rect):
        return (rect.left + (rect.right - rect.left) // 2,
                rect.top + (rect.bottom - rect.top) // 2)

    def _point_on_content(self, ax_el, rect, depth=0):
        """The center of `rect`, unless it falls in a gap between the children
        of `ax_el`; then the same rule applied to the largest child, clipped
        to `rect`. No children, or the center on one of them: the center."""
        cx, cy = self._rect_center(rect)
        if ax_el is None or depth >= _GAP_MAX_DEPTH:
            return cx, cy

        parts = []
        for child in list(ax_attr(ax_el, "AXChildren") or [])[:_GAP_MAX_CHILDREN]:
            f = get_frame(child)
            if not f:
                continue
            part = Rect(max(rect.left, int(f["x"])), max(rect.top, int(f["y"])),
                        min(rect.right, int(f["x"] + f["width"])),
                        min(rect.bottom, int(f["y"] + f["height"])))
            if part.right > part.left and part.bottom > part.top:
                parts.append((child, part))

        if not parts or any(p.left <= cx < p.right and p.top <= cy < p.bottom
                            for _, p in parts):
            return cx, cy

        child, part = max(parts, key=lambda cp: (cp[1].right - cp[1].left)
                                                * (cp[1].bottom - cp[1].top))
        return self._point_on_content(child, part, depth + 1)

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def set_elements(self, elements_mapping, application_name=""):
        """Set the elements mapping from scanner"""
        self.elements_mapping = elements_mapping
        self.application_name = application_name
        self.clicks = []   # a new batch starts with every set_elements
        logger.info(f"Controller received {len(self.elements_mapping)} elements for '{application_name}'")

    def _note_click(self, index, x, y, via="mouse"):
        """Keep the point a pointer action used on element `index`. `via` is
        "axpress" when a partial element was pressed through AX: no mouse
        moved, and the point is where the mouse would have clicked."""
        self.clicks.append({"index": str(index), "point": [int(x), int(y)], "via": via})

    def click(self, index):
        """Click on element by index"""
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {"status": "error", "action": "click", "index": index,
                        "message": f"Element index {index} not found"}

            element_info = self.elements_mapping[index]

            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {"status": "error", "action": "click", "index": index,
                        "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."}

            # On the Agent screen every click is the agent's mouse at the point
            # (_click_on_agent_screen), a partly shown element's too.
            if visibility.startswith('partial') and not self.agent_screen:
                ax_el = element_info.get('ax_element')
                if ax_el:
                    try:
                        err, actions = AXUIElementCopyActionNames(ax_el, None)
                        if err == 0 and actions and "AXPress" in actions:
                            err = AXUIElementPerformAction(ax_el, "AXPress")
                            if err == 0:
                                # Guarded: the press already happened, so a failure
                                # here must never reach the mouse fallback below.
                                try:
                                    self._note_click(index, *self._get_click_coords_for_element(element_info),
                                                     via="axpress")
                                except Exception:
                                    pass
                                time.sleep(1.0)
                                logger.info(f"AXPress element {index} (partial)")
                                return {"status": "success", "action": "click", "index": index,
                                        "element_name": element_info.get('name', 'Unknown')}
                            else:
                                logger.warning(f"AXPress failed (err={err}) for element {index}, falling back to mouse click")
                        else:
                            logger.info(f"AXPress not available for element {index}, falling back to mouse click")
                    except Exception as e:
                        logger.warning(f"AXPress exception for element {index}: {e}, falling back to mouse click")

            click_x, click_y = self._get_click_coords_for_element(element_info)
            self._warp_move_click(click_x, click_y, click_count=1)
            self._note_click(index, click_x, click_y)
            time.sleep(1.0)

            logger.info(f"Clicked element {index} at ({click_x}, {click_y})")
            return {"status": "success", "action": "click", "index": index,
                    "element_name": element_info.get('name', 'Unknown')}

        except Exception as e:
            logger.error(f"Error clicking element {index}: {str(e)}")
            return {"status": "error", "action": "click", "index": index, "message": str(e)}

    def _paste_text(self, text, press=None, field=None):
        """Insert `text` verbatim at the focused caret via the clipboard (Cmd+V).

        The paste way of _write_text (input, and typewrite into a text field),
        and multi-line `typewrite` content where no text field has the cursor.
        `press` presses Paste; None is Cmd+V on your keyboard, on your screen.
        The whole string lands at once
        instead of ~40 ms per keystroke, every character arrives verbatim
        (pyautogui silently drops characters it has no key for, such as é or
        emoji), and code editors that auto-indent on Return (CodeMirror/Colab,
        Monaco) don't compound the indentation already present
        in `text`. Typing char-by-char would send each '\n' as a Return keypress,
        the editor would auto-indent the new line, and the value's own leading
        spaces would stack on top — producing a 4→8→12-space cascade. Pasting
        inserts the exact characters with no auto-indent.

        It talks to NSPasteboard directly rather than through pbcopy/pbpaste:
          * every item and type on the user's clipboard (an image, a copied
            Finder file, rich text) is saved first and put back afterwards,
            not just its plain text;
          * the value is marked transient + concealed, so clipboard-history
            apps don't keep it;
          * the text goes over as a string, so no locale can garble it and a
            value that happens to start with {\\rtf stays plain text.

        The old clipboard goes back 0.8 s after Cmd+V (longer for long text).
        An app reads the pasteboard only when it gets round to handling the
        paste, and a busy web page or Office can take longer than a fraction
        of a second, which would paste the OLD clipboard. With `field`, the
        text field pasted into (input), it goes back as soon as the field
        shows the text (_shows). If something else writes the clipboard in
        that window, it is left alone.

        Raises _ClipboardUnavailable, before any key is sent, if the value
        can't be put on the pasteboard; the user's clipboard is put back first.
        """
        before = _ax_text(field)
        with objc.autorelease_pool():
            pb = NSPasteboard.generalPasteboard()
            saved, cleared = None, False
            try:
                saved = [[(kind, item.dataForType_(kind)) for kind in item.types()]
                         for item in (pb.pasteboardItems() or [])]
                value = NSPasteboardItem.alloc().init()
                value.setString_forType_(text, NSPasteboardTypeString)
                for marker in _PASTE_MARKERS:
                    value.setData_forType_(NSData.data(), marker)
                pb.clearContents()
                cleared = True
                if not pb.writeObjects_([value]):
                    raise RuntimeError("the pasteboard refused the value")
                ours = pb.changeCount()
            except Exception as e:
                if cleared:                 # the user's clipboard is already gone
                    _restore_pasteboard(pb, saved)
                raise _ClipboardUnavailable(str(e)) from e

            time.sleep(0.05)
            if press is None:
                pyautogui.hotkey('command', 'v')
            else:
                press()
            _shows(field, before, text, max(0.8, len(text) * 0.005))

            # Put the user's clipboard back, unless something else wrote to it
            # meanwhile (the user copied something during the paste).
            try:
                if pb.changeCount() == ours:
                    _restore_pasteboard(pb, saved)
            except Exception:
                pass

    def _write_text(self, element, text, whole, pid=None):
        """Write `text` into the text field `element` by the first way it
        takes (see "Writing into a text field" at the top): in place of all
        its text when `whole` (input), else in place of its selection, at its
        cursor (typewrite). For input the field is emptied first, also when it
        reads empty (_empty_field), and the text then goes in. `pid` is the
        agent's app on the Agent screen: its own Paste menu item is pressed
        through Accessibility and the keys go to it alone, as a Cmd shortcut
        handed to an app not in front does nothing. None is your screen, where
        the keys are pressed as before; there `element` may be None, when the
        field is not known: it is then emptied with Cmd+A and Delete, and the
        text pasted. Gives "inserted", "pasted", "typed" or "stopped". Raises
        RuntimeError, with nothing written, when the field's text can not be
        selected on the Agent screen."""
        stopped = lambda: bool(self.stop_event and self.stop_event.is_set())
        if whole:
            self._empty_field(element, pid)
        before = _ax_text(element)
        expected = text if whole else _spliced(element, before, text)

        def insert():
            if before is None:
                return False
            if whole:
                self._select_all(element, pid)
            return (AXUIElementSetAttributeValue(element, "AXSelectedText", text) == 0
                    and _took(element, before, expected, 1.0))

        def paste():
            item = _menu_item(pid, "V") if pid is not None and text else None
            if not text or stopped() or (pid is not None and item is None):
                return False
            if whole:
                self._select_all(element, pid)
            pressed = []

            def press():
                # The app turns its Paste item on about a second after the
                # text is on the clipboard (measured in TextEdit); pressed
                # while it reads off, it pastes nothing.
                if _menu_item_on(item, _MENU_REFRESH):
                    pressed.append(AXUIElementPerformAction(item, "AXPress") == 0)
            try:
                self._paste_text(text, None if pid is None else press)
            except _ClipboardUnavailable as e:
                logger.info(f"clipboard unavailable ({e}); typing the text instead")
                return False
            if pid is not None and not any(pressed):
                # Nothing was pasted: a change the field makes by itself
                # meanwhile is not taken for the paste.
                logger.info("the app's Paste menu item stayed off; typing the text instead")
                return False
            return before is None or _took(element, before, expected, 0.5)

        for how, way in (("inserted", insert), ("pasted", paste)):
            if way():
                return how

        if stopped():
            return "stopped"
        if whole:
            self._select_all(element, pid)    # what a field keeps when empty, as a mask, is typed over
        if pid is None:
            return "typed" if self._type_keys(text) else "stopped"
        done, total = self._type_on_agent_screen(pid, text)
        return "typed" if done == total else "stopped"

    def _empty_field(self, element, pid):
        """Empty the field `element` before input writes into it, also when
        it reads empty: all its text is selected and taken out through
        Accessibility, else with the Delete key, and the field is read back.
        After the key it is read until it has changed, for up to a second, as
        an app handles a key later than a change through Accessibility
        (measured: a Delete handled after the text that came next cut its
        last letter); a field that reads empty or not at all gets 0.2 s. With
        the field empty, a click the app handles late can only put the cursor
        where the text goes in anyway. What a field still shows then, as a
        mask, is written over: _write_text selects all that is in it."""
        self._select_all(element, pid)
        before = _ax_text(element)
        if (before is not None and AXUIElementSetAttributeValue(element, "AXSelectedText", "") == 0
                and _took(element, before, "", 0.5)):
            return
        if before is not None:
            self._select_all(element, pid)
        if pid is None:
            pyautogui.press('backspace')
        else:
            _agent_screen_press(pid, _KEY_DELETE, "\x7f")
        if not before or not _took(element, before, "", 1.0):
            time.sleep(0.2)

    def _select_all(self, element, pid):
        """Select all the text in the field `element`: through Accessibility,
        else with Cmd+A on your screen (`pid` None)."""
        if _ax_select_all(element):
            return
        if pid is not None:
            raise RuntimeError("its text could not be selected: nothing was deleted or typed")
        pyautogui.hotkey('command', 'a')
        time.sleep(0.05)

    def _type_keys(self, text):
        """Type `text` key by key on your screen, as before. False at a Stop."""
        for char in text:
            if self.stop_event and self.stop_event.is_set():
                return False
            pyautogui.write(char, interval=0.04)
        return True

    def input(self, index, value):
        """Input text into element by index"""
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {"status": "error", "action": "input", "index": index,
                        "message": f"Element index {index} not found"}

            element_info = self.elements_mapping[index]

            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {"status": "error", "action": "input", "index": index,
                        "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."}

            # An Agent screen run: the same input there (_input_on_agent_screen).
            # It never falls through to the person's pointer and keyboard below.
            if self.agent_screen:
                return self._input_on_agent_screen(index, element_info, value)

            click_x, click_y = self._get_click_coords_for_element(element_info)
            self._warp_move_click(click_x, click_y, click_count=1, at_once=True)
            self._note_click(index, click_x, click_y)
            time.sleep(0.1)          # a page may open another box on the click, and the cursor goes there

            # One way only: all the field's text is selected and the value
            # pasted over it through the clipboard, once. Nothing is read back
            # and written again another way: a field may take the text and
            # empty itself (Gmail's To turns an address into a chip), which a
            # second way would write in again. The field is the one with the
            # cursor when it holds the point clicked: its text is selected
            # through Accessibility; else with Cmd+A. An empty value deletes
            # the selection. Typing key by key is `typewrite`.
            value = "" if value is None else str(value)
            if self.stop_event and self.stop_event.is_set():
                return {"status": "stopped", "action": "input", "message": "Stopped by user"}
            focused = _focused()
            field = focused if _holds(focused, click_x, click_y) else None
            self._select_all(field, None)
            if value:
                try:
                    self._paste_text(value, field=field)
                except _ClipboardUnavailable as e:
                    return {"status": "error", "action": "input", "index": index,
                            "message": f"the clipboard is not available ({e}): nothing was written. Use typewrite."}
            else:
                pyautogui.press('backspace')

            logger.info(f"Pasted '{value}' into element {index}")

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
            return {"status": "error", "action": "input", "index": index, "message": str(e)}

    def double_click(self, index):
        """Double-click on element by index"""
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {"status": "error", "action": "double_click", "index": index,
                        "message": f"Element index {index} not found"}

            element_info = self.elements_mapping[index]

            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {"status": "error", "action": "double_click", "index": index,
                        "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."}

            click_x, click_y = self._get_click_coords_for_element(element_info)
            self._warp_move_click(click_x, click_y, click_count=2)
            self._note_click(index, click_x, click_y)
            time.sleep(1.0)

            logger.info(f"Double-clicked element {index} at ({click_x}, {click_y})")
            return {"status": "success", "action": "double_click", "index": index,
                    "element_name": element_info.get('name', 'Unknown')}

        except Exception as e:
            logger.error(f"Error double-clicking element {index}: {str(e)}")
            return {"status": "error", "action": "double_click", "index": index, "message": str(e)}

    def triple_click(self, index):
        """Triple-click on element by index (select entire line)."""
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {"status": "error", "action": "triple_click", "index": index,
                        "message": f"Element index {index} not found"}

            element_info = self.elements_mapping[index]

            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {"status": "error", "action": "triple_click", "index": index,
                        "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."}

            click_x, click_y = self._get_click_coords_for_element(element_info)
            self._warp_move_click(click_x, click_y, click_count=3)
            self._note_click(index, click_x, click_y)
            time.sleep(1.0)

            logger.info(f"Triple-clicked element {index} at ({click_x}, {click_y})")
            return {"status": "success", "action": "triple_click", "index": index,
                    "element_name": element_info.get('name', 'Unknown')}

        except Exception as e:
            logger.error(f"Error triple-clicking element {index}: {str(e)}")
            return {"status": "error", "action": "triple_click", "index": index, "message": str(e)}

    def right_click(self, index):
        """Right-click on element by index"""
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {"status": "error", "action": "right_click", "index": index,
                        "message": f"Element index {index} not found"}

            element_info = self.elements_mapping[index]

            visibility = element_info.get('visibility', 'full')
            if visibility == 'hidden':
                clipped_by = element_info.get('clipped_by', 'unknown container')
                return {"status": "error", "action": "right_click", "index": index,
                        "message": f"Element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."}

            click_x, click_y = self._get_click_coords_for_element(element_info)
            self._warp_move_right_click(click_x, click_y)
            self._note_click(index, click_x, click_y)
            time.sleep(1.0)

            logger.info(f"Right-clicked element {index} at ({click_x}, {click_y})")
            return {"status": "success", "action": "right_click", "index": index,
                    "element_name": element_info.get('name', 'Unknown')}

        except Exception as e:
            logger.error(f"Error right-clicking element {index}: {str(e)}")
            return {"status": "error", "action": "right_click", "index": index, "message": str(e)}

    def scroll(self, index, direction):
        """Scroll an element in a specified direction"""
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {"status": "error", "action": "scroll", "index": index,
                        "message": f"Element index {index} not found"}

            element_info = self.elements_mapping[index]

            # An Agent screen run: the same scroll there (_scroll_on_agent_screen).
            # It never falls through to the person's pointer below.
            if self.agent_screen:
                return self._scroll_on_agent_screen(index, element_info, direction)

            rect = element_info.get('visible_rect') or element_info['rect']

            center_x = rect.left + (rect.right - rect.left) // 2
            center_y = rect.top + (rect.bottom - rect.top) // 2

            # Warp cursor to scroll target
            self._warp_cursor_only(center_x, center_y)

            # macOS scrolls in LINE units — pyautogui posts one scroll event per unit,
            # so this is a small, gentle nudge. This is NOT the Windows "120 == one wheel
            # notch" convention: a value like 120 here becomes ~120 line events and macOS
            # momentum scrolling then flings the view straight to the end. Keep it small.
            # ~3 steps x 5 lines = a modest scroll; tune scroll_clicks to taste.
            scroll_amount = 3
            scroll_clicks = 5

            if direction.lower() == "up":
                for _ in range(scroll_amount):
                    pyautogui.scroll(scroll_clicks, x=center_x, y=center_y)
                    time.sleep(0.05)
            elif direction.lower() == "down":
                for _ in range(scroll_amount):
                    pyautogui.scroll(-scroll_clicks, x=center_x, y=center_y)
                    time.sleep(0.05)
            # On macOS a positive hscroll scrolls left, as a positive scroll
            # scrolls up (measured in TextEdit on the Agent screen).
            elif direction.lower() == "left":
                for _ in range(scroll_amount):
                    pyautogui.hscroll(scroll_clicks, x=center_x, y=center_y)
                    time.sleep(0.05)
            elif direction.lower() == "right":
                for _ in range(scroll_amount):
                    pyautogui.hscroll(-scroll_clicks, x=center_x, y=center_y)
                    time.sleep(0.05)
            else:
                return {"status": "error", "action": "scroll", "index": index,
                        "message": f"Invalid scroll direction: {direction}. Use 'up', 'down', 'left', or 'right'"}

            self._note_click(index, center_x, center_y)
            logger.info(f"Scrolled element {index} {direction} at position ({center_x}, {center_y})")
            time.sleep(0.5)

            return {"status": "success", "action": "scroll", "index": index,
                    "direction": direction, "element_name": element_info.get('name', 'Unknown')}

        except Exception as e:
            logger.error(f"Error scrolling element {index}: {str(e)}")
            return {"status": "error", "action": "scroll", "index": index, "message": str(e)}

    def drag(self, start_x, start_y, end_x, end_y):
        """Drag mouse from start position to end position via Quartz events."""
        try:
            # Warp to start position — returns source for reuse
            source = self._warp_cursor_only(start_x, start_y)

            # Mouse down at start (same source)
            self._quartz_mouse_down(source, start_x, start_y)
            time.sleep(0.05)

            # Drag in steps (same source)
            steps = 20
            for i in range(1, steps + 1):
                progress = i / steps
                ix = int(start_x + (end_x - start_x) * progress)
                iy = int(start_y + (end_y - start_y) * progress)
                point = CGPointMake(float(ix), float(iy))
                drag_ev = CGEventCreateMouseEvent(
                    source, kCGEventLeftMouseDragged, point, kCGMouseButtonLeft
                )
                if drag_ev:
                    CGEventSetLocation(drag_ev, point)
                    CGEventPost(kCGHIDEventTap, drag_ev)
                time.sleep(0.015)

            # Mouse up at end (same source)
            self._quartz_mouse_up(source, end_x, end_y)
            time.sleep(0.1)

            logger.info(f"Dragged from ({start_x}, {start_y}) to ({end_x}, {end_y})")
            return {"status": "success", "action": "drag",
                    "start": (start_x, start_y), "end": (end_x, end_y)}

        except Exception as e:
            logger.error(f"Error dragging: {str(e)}")
            return {"status": "error", "action": "drag", "message": str(e)}

    def drag_drop(self, from_index, to_index):
        """Drag from one element to another by index (drag and drop)."""
        try:
            from_index = str(from_index)
            to_index = str(to_index)

            if from_index not in self.elements_mapping:
                return {"status": "error", "action": "drag_drop", "from_index": from_index,
                        "message": f"Source element index {from_index} not found"}

            if to_index not in self.elements_mapping:
                return {"status": "error", "action": "drag_drop", "to_index": to_index,
                        "message": f"Target element index {to_index} not found"}

            from_info = self.elements_mapping[from_index]
            to_info = self.elements_mapping[to_index]

            for label, idx, info in [("Source", from_index, from_info), ("Target", to_index, to_info)]:
                if info.get('visibility', 'full') == 'hidden':
                    clipped_by = info.get('clipped_by', 'unknown container')
                    return {"status": "error", "action": "drag_drop", "index": idx,
                            "message": f"{label} element is hidden (clipped by '{clipped_by}'). Scroll to make it visible first."}

            from_x, from_y = self._get_click_coords_for_element(from_info)
            to_x, to_y = self._get_click_coords_for_element(to_info)

            # An Agent screen run: the same drag there (_drag_on_agent_screen).
            # It never falls through to the person's pointer.
            if self.agent_screen:
                try:
                    result = self._drag_on_agent_screen(from_x, from_y, to_x, to_y)
                except RuntimeError as e:
                    status = "stopped" if str(e) == "Stopped by user" else "error"
                    return {"status": status, "action": "drag_drop", "message": str(e)}
            else:
                result = self.drag(from_x, from_y, to_x, to_y)

            if result.get("status") == "success":
                self._note_click(from_index, from_x, from_y)
                self._note_click(to_index, to_x, to_y)
                logger.info(f"Drag-dropped from element {from_index} to element {to_index}")
                return {"status": "success", "action": "drag_drop",
                        "from_index": from_index, "to_index": to_index,
                        "from_element": from_info.get('name', 'Unknown'),
                        "to_element": to_info.get('name', 'Unknown')}
            return result

        except Exception as e:
            logger.error(f"Error drag-dropping from {from_index} to {to_index}: {str(e)}")
            return {"status": "error", "action": "drag_drop", "message": str(e)}

    def typewrite(self, text):
        """Type text directly into currently focused location (no element targeting)."""
        try:
            # An Agent screen run: the same typing there, into the agent's app
            # (_typewrite_on_agent_screen). It never falls through to the
            # person's keyboard below.
            if self.agent_screen:
                return self._typewrite_on_agent_screen(text)

            if self.stop_event and self.stop_event.is_set():
                logger.info("typewrite interrupted by stop_event")
                return {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}

            # A text field has the cursor: the text is written in place of its
            # selection by the first way it takes (_write_text): inserted,
            # else pasted, else typed. Else, as on a canvas: multi-line text
            # is pasted verbatim so auto-indenting editors don't compound the
            # indentation (see _paste_text), and other text is typed.
            field = _focused()
            if _text_field(field):
                how = self._write_text(field, text, whole=False)
            elif '\n' in text:
                self._paste_text(text)
                how = "pasted"
            else:
                how = "typed" if self._type_keys(text) else "stopped"
            if how == "stopped":
                logger.info("typewrite interrupted by stop_event")
                return {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}
            time.sleep(0.22)

            logger.info(f"typewrite: {how} '{text}' ({len(text)} chars)")
            return {"status": "success", "action": "typewrite", "text": text,
                    "message": "verify yourself using visual"}

        except Exception as e:
            logger.error(f"typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}