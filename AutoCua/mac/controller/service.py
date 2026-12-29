# AutoCua/mac/controller/service.py
# macOS version — all mouse interactions via Quartz with proven approach:
#   - kCGEventSourceStatePrivate (not CombinedSessionState)
#   - CGWarpMouseCursorPosition for cursor placement
#   - CGEventSetLocation on all down/up events
# Scroll, Cmd+A and Cmd+V still use pyautogui (works fine on macOS); typed
# text goes as key events of its own (_type_keys): pyautogui rests 20 ms a letter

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
    CGWindowListCopyWindowInfo, kCGWindowListOptionAll, kCGWindowListOptionOnScreenOnly,
    kCGWindowListExcludeDesktopElements, kCGNullWindowID,
    kCGWindowNumber, kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds,
    kCGEventMouseMoved, kCGEventLeftMouseDown, kCGEventLeftMouseUp,
    kCGEventRightMouseDown, kCGEventRightMouseUp,
    kCGEventLeftMouseDragged,
    kCGMouseButtonLeft, kCGMouseButtonRight,
    kCGMouseEventClickState,
    kCGHIDEventTap, kCGEventSourceStatePrivate,
    CGEventCreateScrollWheelEvent, kCGScrollEventUnitLine,
    CGWindowLevelForKey, kCGDesktopIconWindowLevelKey, kCGPopUpMenuWindowLevelKey,
)
from ApplicationServices import (AXIsProcessTrusted, AXUIElementPerformAction, AXUIElementCopyActionNames,
                                 AXUIElementCopyAttributeNames, AXUIElementCopyAttributeValue,
                                 AXUIElementCopyElementAtPosition,
                                 AXUIElementCreateApplication, AXUIElementCreateSystemWide, AXUIElementGetPid,
                                 AXUIElementSetMessagingTimeout, AXUIElementSetAttributeValue,
                                 AXValueCreate, AXValueGetValue, kAXErrorCannotComplete, kAXErrorInvalidUIElement,
                                 kAXValueCFRangeType, kAXValueCGPointType)
from Cocoa import (NSApplicationActivateIgnoringOtherApps, NSData, NSEvent,
                   NSPasteboard, NSPasteboardItem, NSPasteboardTypeString)
from ..tree.element import (get_screen, _find_topmost_app_on_screen, _apps_front_to_back, find_app, ax_attr, ax_attrs,
                            get_frame, build_label, Rect, ELEMENT_CONFIG, MAX_DEPTH)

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

# What a press does something on by itself. With one of these in the middle of another one, a press there is its own.
_PRESSED = _EDITABLE_TYPES | {"Button", "Link", "CheckBox", "RadioButton", "PopUpButton", "MenuButton"}
_TWO_LINES = 28          # points high at least: a link that goes over two lines of text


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
#   1. inserted through Accessibility: no clipboard and no key at all. Not
#      tried in a web page, where it does nothing (_in_page);
#   2. pasted (_paste_text): your clipboard is saved, holds the text until the
#      field shows it (0.8 s when that can not be seen) and is put back (on
#      the Agent screen a second more in some apps: the app turns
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


_NO_LINE = 2 ** 63 - 1      # NSNotFound


def _has_cursor(element):
    """True when `element` has text, and says that a selection or the cursor is
    in it. An empty document of TextEdit does not say so."""
    span = _ax_selection(element) if _ax_text(element) is not None else None
    return span is not None and (span[1] > 0 or ax_attr(element, "AXInsertionPointLineNumber") != _NO_LINE)


def _text_field(element):
    """True when `element`, which has the focus, is a text field. Text and a
    selection are not enough: Chrome, Brave and Electron apps give both for a
    button or a link that has the focus too (measured in Brave)."""
    return (_ax_text(element) is not None and _ax_selection(element) is not None
            and (ax_attr(element, "AXRole") in ("AXTextArea", "AXTextField") or _has_cursor(element)))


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


_DOT = chr(0x2022)      # what a password field shows for each letter


def _shows(element, before, text, wait):
    """Wait until the field `element` shows the pasted `text`, for up to
    `wait` seconds: the app has then read the clipboard. Spaces and line ends
    do not count, as a rich field changes them. It shows once it is in the
    field more often than `before`, so a word typed again into a text that
    has it already counts too. A password field shows a dot a letter: it
    has the text once it has that many. The whole `wait` when that can not
    be told: a field that is not known or gives no text, or the same text
    pasted over."""
    bare = lambda s: "".join(s.split())
    end, sign = time.monotonic() + wait, bare(text)
    had = bare(before).count(sign) if before is not None and sign else None
    while time.monotonic() < end:
        if had is not None:
            now = _ax_text(element) or ""
            if bare(now).count(sign) > had or (set(now) == {_DOT} and now != before and len(now) >= len(text)):
                return
        time.sleep(0.01)


def _in_page(element):
    """True for a field of a web page: only a page's parts have an id of the
    page (AXDOMIdentifier). Such a field answers ok to a text set through
    Accessibility and takes nothing (measured in WebKit and in Brave)."""
    error, names = AXUIElementCopyAttributeNames(element, None)
    return error == 0 and "AXDOMIdentifier" in (names or ())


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


def frame_now(element, patience=1.0):
    """The frame of `element` now, as a Rect. None when it gives none, or its
    app does not answer within `patience` seconds: it is asked one thing
    first, as get_frame asks an app that hangs four."""
    if element is None:
        return None
    AXUIElementSetMessagingTimeout(element, patience)
    error, _ = AXUIElementCopyAttributeValue(element, "AXRole", None)
    frame = get_frame(element) if error != kAXErrorCannotComplete else None
    AXUIElementSetMessagingTimeout(element, 0)
    if not frame or frame["width"] <= 0 or frame["height"] <= 0:
        return None
    return Rect(int(frame["x"]), int(frame["y"]),
                int(frame["x"] + frame["width"]), int(frame["y"] + frame["height"]))


def _named_at(element, x, y, patience):
    """What the app of `element` names as the thing at the point (x, y), or
    None. Being asked, Chrome, Brave and Electron apps also bring the places
    they tell up to date, within a frame (16 ms): else they tell a move up to
    0.4 s late (measured in Brave)."""
    error, pid = AXUIElementGetPid(element, None)
    if error != 0:
        return None
    app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, patience)
    error, named = AXUIElementCopyElementAtPosition(app, x, y, None)
    return named if error == 0 else None


def _cursor_at(focused, x, y):
    """What has the cursor at the point (x, y) clicked, or None: `focused`, the
    element with the keyboard focus, when it holds the point. A suggestion box
    with its list open says the suggestion marked there has the focus (Google
    Flights): then the text field at the point, when it says the cursor is in
    it. Asked twice: the first answer can be the one from before."""
    if focused is None or _holds(focused, x, y):
        return focused
    for rest in (0.03, 0.0):
        named = _named_at(focused, x, y, 1.0)
        if _has_cursor(named):
            return named
        time.sleep(rest)
    return None


_SMALL = 100    # points high at most: a row, a label or a button, not a page or a window, which hold what covers it too


def is_at(element, x, y):
    """Whether its app names `element`, or a part of it, as what is at the
    point (x, y). What shares a row or a label with it counts too: a page
    names the text of a checkbox, or the button of a text."""
    first = named = _named_at(element, x, y, 1.0)
    holder = ax_attr(element, "AXParent") if named is not None else None
    frame = get_frame(holder) if holder is not None else None
    row = frame is not None and frame["height"] <= _SMALL
    for _ in range(MAX_DEPTH):
        if named is None:
            break
        if named == element or (row and named == holder):
            return True
        named = ax_attr(named, "AXParent")
    frame = get_frame(first) if first is not None else None
    if not frame or frame["height"] > _SMALL:
        return False
    for _ in range(MAX_DEPTH):           # a small thing that holds it: the button of a text deep in it
        if holder is None or holder == first:
            break
        holder = ax_attr(holder, "AXParent")
    return holder is not None and holder == first


def _is_on(element, x, y):
    """Whether a press at (x, y) lands on `element` or a part of it, None when
    its app names nothing there. Asked twice, two frames apart: the first
    answer of Chrome, Brave and Electron apps comes from the boxes alone, and
    the box of a link over two lines holds words that are not the link's."""
    _named_at(element, x, y, 0.3)
    time.sleep(0.03)
    named = _named_at(element, x, y, 0.3)
    if named is None:
        return None
    for _ in range(MAX_DEPTH):
        if named is None or named == element:
            break
        named = ax_attr(named, "AXParent")
    return named is not None


def what_takes(element, x, y):
    """What takes a press at (x, y), the click point of `element`, for the
    watchdog to look for there later: the element, when its app names it, else
    what it names in its place: a link laid over it, a list that is open there,
    the page. None when it names nothing."""
    return element if is_at(element, x, y) else _named_at(element, x, y, 0.1)


def _let_go(element, seen, x, y, held):
    """Holds a press for `held` seconds. Gives the point to let go at: (x, y),
    moved as far as `element` moved since `seen`, its frame as the button went
    down. The press itself can move it: the field the cursor leaves shows an
    error line, and the button below it goes down. Let go beside the button,
    it is no click. An app that hangs is asked for 0.05 s, twice: the button
    is not held for it."""
    time.sleep(held - 0.02)
    if seen is not None:
        _named_at(element, x, y, 0.05)
    time.sleep(0.02)
    now = frame_now(element, 0.05) if seen is not None else None
    return (x, y) if now is None else (x + now.left - seen.left, y + now.top - seen.top)


def _each_click(element, count, x, y):
    """The clicks of a click, a double or a triple click at the point (x, y)
    of `element`: (number, x, y) for each. The first one can move the element:
    a file chosen in an Open window goes 307 points to the left, by its
    preview, and the second click landed beside it. Then they start again
    where it is by then, once, and not before the double click time of macOS
    is over: sooner, or with the first click at the old place, that window
    takes none for a double click (measured 2026-12-29). An app at work on the
    first click is waited for, 0.5 s at most. No button is held meanwhile."""
    seen = frame_now(element, 0.1) if count > 1 else None
    for again in (True, False):
        for click in range(1, count + 1):
            yield click, x, y
            if click == count:
                return
            if seen is not None:
                _named_at(element, x, y, 0.1)      # a browser brings its places up to date
            time.sleep(0.08)                       # well inside the double click time
            now = frame_now(element, 0.5) if seen is not None else None
            if now is None:
                continue
            moved = again and max(abs(now.left - seen.left), abs(now.top - seen.top)) > 4      # less: a button sinks in
            if moved:
                time.sleep(NSEvent.doubleClickInterval())
                now = frame_now(element, 0.5) or now
            x, y, seen = x + now.left - seen.left, y + now.top - seen.top, now
            if moved:
                break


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
    the click goes to the window under it, as a real click does. A window of
    a helper macOS runs for one of the apps is theirs: the list that opens
    under a button of the Save window (_agent_screen_drawn_by).
    Gives (window id, process id, layer, left, top), or None."""
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                                        kCGNullWindowID) or []
    for about in listed:
        pid, bounds = int(about.get(kCGWindowOwnerPID, -1)), about.get(kCGWindowBounds) or {}
        left, top = float(bounds.get("X", 0)), float(bounds.get("Y", 0))
        wide, high = float(bounds.get("Width", 0)), float(bounds.get("Height", 0))
        layer = int(about.get(kCGWindowLayer, 0))
        if (not (left <= x < left + wide and top <= y < top + high)
                or (pid not in pids and _responsible_for(pid) not in pids)):
            continue
        if layer == 0 and high <= _MENU_BAR_HIGH and (left, top, wide) == tuple(place[:3]):
            continue
        if _agent_screen_passes_clicks(int(about[kCGWindowNumber])):
            continue
        return int(about[kCGWindowNumber]), pid, layer, left, top
    return None


def _agent_screen_drawn_by(pid, window):
    """Who draws the inside of `window`, a window of the app `pid`, and takes
    the clicks and keys for it: (process id, window id). The app itself, but
    for the Save and Open windows of macOS. A helper macOS runs for the app
    draws those, in a window of its own that does not show, at the very place
    of the app's. A real click goes to the helper. One handed to the app was
    lost, and so was Enter (measured 2026-12-29 in Brave and TextEdit: Save
    did nothing; handed to the helper it saved). The look takes 2 ms."""
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionAll, kCGNullWindowID) or []
    frame = next((about.get(kCGWindowBounds) for about in listed if int(about[kCGWindowNumber]) == window), None)
    for about in listed if frame is not None else ():
        owner = int(about.get(kCGWindowOwnerPID, -1))
        if owner != pid and about.get(kCGWindowBounds) == frame and _responsible_for(owner) == pid:
            return owner, int(about[kCGWindowNumber])
    return pid, window


def _agent_screen_keys_to(pid, window):
    """The process that takes the keys for `window`, a window of the app
    `pid`: of the app and the helpers macOS runs for it, the one with a list
    open, else the one that draws the window (_agent_screen_drawn_by)."""
    return next((owner for owner, layer, _ in _lent_windows(pid).values()
                 if layer == CGWindowLevelForKey(kCGPopUpMenuWindowLevelKey)), None) or _agent_screen_drawn_by(pid, window)[0]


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


def _open_menus(pids=None):
    """The menus that are open now, of the processes `pids` (None: of any
    app): the ids of their windows."""
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID) or []
    return {int(about[kCGWindowNumber]) for about in listed
            if int(about.get(kCGWindowLayer, 0)) == CGWindowLevelForKey(kCGPopUpMenuWindowLevelKey)
            and (pids is None or int(about.get(kCGWindowOwnerPID, -1)) in pids)}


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

_KEY_RETURN, _KEY_TAB, _KEY_DELETE, _KEY_A, _KEY_SHIFT = 36, 48, 51, 0, 56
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


_last_key = {}      # the app's process id: when it was handed its last key


def _agent_screen_press(pid, code, text, flags=0, to=None):
    """One key, down and up, handed to the app `pid` alone: the key `code`,
    typing `text`, with the modifier keys `flags` held and no other. `to`: who
    takes the keys of its window, when not the app (_agent_screen_keys_to)."""
    _last_key[pid] = time.monotonic()
    source = CGEventSourceCreate(kCGEventSourceStatePrivate)
    for down in (True, False):
        event = CGEventCreateKeyboardEvent(source, code, down)
        if event is None:
            raise RuntimeError("macOS made no key event")
        CGEventKeyboardSetUnicodeString(event, len(text.encode("utf-16-le")) // 2, text)
        CGEventSetFlags(event, flags)
        CGEventPostToPid(to or pid, event)


def _after_keys(pid):
    """Before the app `pid` is told something through Accessibility: until 0.1 s
    after its last key. A key takes another road, and an app can answer before
    it is there (seen in TextEdit: Cmd+S saved before the Backspace that came
    first)."""
    time.sleep(max(0.0, _last_key.get(pid, 0.0) + 0.1 - time.monotonic()))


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

        Nothing is done when it is in front already. Else the window server
        puts it there (_give_front_back), in a few ms. AppKit's activate took
        longer than half a second, and a click on a web page before it was
        done was lost (measured 2026-12-28).
        """
        try:
            screen = get_screen()
            top, _ = _find_topmost_app_on_screen(screen)
            target_pid = top["pid"] if top else None

            if target_pid is None:
                finder = find_app("com.apple.finder")
                if finder:
                    target_pid = finder.processIdentifier()

            if _give_front_back(target_pid):
                late = time.monotonic() + 0.5
                while _front_pid() != target_pid and time.monotonic() < late:
                    time.sleep(0.01)
        except Exception as e:
            logger.warning(f"force_focus_target_app failed: {e}")

    def _warp_move_click(self, x, y, click_count=1, element=None):
        """
        Full click sequence with ONE event source (proven working approach):
        force-focus target app → warp cursor → move event → click down/up.
        One right after the other: an app takes them in the order they come.
        The button is let go on `element` when the press moved it (_let_go).
        Gives that point.

        In an Agent screen run the click is made on the Agent screen instead
        (_click_on_agent_screen): the same point and count. It never falls
        through to the real pointer.
        """
        if self.agent_screen:
            return self._click_on_agent_screen(x, y, click_count, element=element)

        self._force_focus_target_app()

        point = CGPointMake(float(x), float(y))
        source = self._quartz_source()

        # Warp cursor physically
        CGWarpMouseCursorPosition(point)
        CGAssociateMouseAndMouseCursorPosition(True)

        # Move event (same source)
        move = CGEventCreateMouseEvent(
            source, kCGEventMouseMoved, point, kCGMouseButtonLeft
        )
        if move is None:
            logger.error("Quartz: failed to create move event")
            return x, y
        CGEventPost(kCGHIDEventTap, move)

        # Click down/up (same source)
        for i, x, y in _each_click(element, click_count, x, y):
            point = CGPointMake(float(x), float(y))
            down = CGEventCreateMouseEvent(
                source, kCGEventLeftMouseDown, point, kCGMouseButtonLeft
            )
            up = CGEventCreateMouseEvent(
                source, kCGEventLeftMouseUp, point, kCGMouseButtonLeft
            )
            if down is None or up is None:
                logger.error(f"Quartz: failed to create click events (pass {i})")
                return x, y

            CGEventSetIntegerValueField(down, kCGMouseEventClickState, i)
            CGEventSetIntegerValueField(up, kCGMouseEventClickState, i)
            CGEventSetLocation(down, point)

            seen = frame_now(element, 0.1)
            CGEventPost(kCGHIDEventTap, down)
            x, y = _let_go(element, seen, x, y, 0.08)
            point = CGPointMake(float(x), float(y))
            CGEventSetLocation(up, point)
            CGEventPost(kCGHIDEventTap, up)
        return x, y

    def _warp_move_right_click(self, x, y):
        """
        Full right-click sequence with ONE event source.

        In an Agent screen run the right click is made on the Agent screen
        instead (_click_on_agent_screen). It never falls through to the real
        pointer.
        """
        if self.agent_screen:
            self._click_on_agent_screen(x, y, right=True)
            return

        self._force_focus_target_app()

        point = CGPointMake(float(x), float(y))
        source = self._quartz_source()

        CGWarpMouseCursorPosition(point)
        CGAssociateMouseAndMouseCursorPosition(True)

        move = CGEventCreateMouseEvent(
            source, kCGEventMouseMoved, point, kCGMouseButtonLeft
        )
        if move is None:
            logger.error("Quartz: failed to create move event")
            return
        CGEventPost(kCGHIDEventTap, move)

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

        move = CGEventCreateMouseEvent(
            source, kCGEventMouseMoved, point, kCGMouseButtonLeft
        )
        if move:
            CGEventPost(kCGHIDEventTap, move)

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

    def _click_on_agent_screen(self, x, y, clicks=1, right=False, element=None):
        """An Agent screen run: `clicks` clicks of the left button at a point of
        the Agent screen (2 is a double click, 3 a triple click), or a right
        click, in the points all screens share, as the scan's boxes are.

        The agent's mouse in the app's live views travels to the point and
        presses there (agent_screen().mouse_to), but it is only drawn, and the
        click does not wait for it. After a Stop nothing is sent. The click
        goes to the window
        of the agent's apps at the point (_agent_screen_window_at), as events
        handed to its app: your pointer does not move and nothing comes in
        front. A menu the click opens does not get your keyboard (the part
        "the keyboard stays with you" above the class). The button is let go
        on `element` when the press moved it (_let_go). Gives that point.
        Raised, with the reason, when it was not made."""
        from ...agent_screen.mac.service import agent_screen
        if self.stop_event and self.stop_event.is_set():
            raise RuntimeError("Stopped by user")
        screen = agent_screen()
        screen.mouse_to(x, y)
        held, made = [], False
        try:
            pids = screen.pids()
            found = _agent_screen_window_at(screen.place, pids, x, y)
            if found is None:
                raise RuntimeError(f"no window of the agent's apps is at {x:.0f},{y:.0f} on the Agent screen")
            window, pid, layer, left, top = found
            to, inside = _agent_screen_drawn_by(pid, window)
            held = _agent_screen_keyboard_hold(pids | {pid, to}, pid)     # from here the agent's app is refused the keyboard
            lists = right or (to != pid and ax_attr(element, "AXRole") in ("AXPopUpButton", "AXMenuButton"))
            shown = _agent_screen_popups(pid) | _agent_screen_popups(to) if lists else set()
            # A menu or another pop-up (layer above 0) is left as it is: its app follows it already.
            if layer == 0 and not (self._agent_screen_keys.get(pid) == window
                                   and ax_attr(AXUIElementCreateApplication(pid), "AXFrontmost") is not False):
                _agent_screen_make_key(pid, window)
                self._agent_screen_keys[pid] = window
            where = _agent_screen_calls()[0]
            source = self._quartz_source()
            down, up, button = ((kCGEventRightMouseDown, kCGEventRightMouseUp, kCGMouseButtonRight) if right
                                else (kCGEventLeftMouseDown, kCGEventLeftMouseUp, kCGMouseButtonLeft))
            count = 1 if right else clicks
            # An item of an open menu is pressed through Accessibility: the menu follows your real pointer, and
            # while your hand moved it a click chose nothing (0 of 5; pressed, 5 of 5: measured 2026-12-28). Only in
            # a menu of macOS: one an app draws itself (Qt) does what was chosen and stays open, but for a click.
            # So is a button of a Save or Open window: the helper draws the window, the app a list in it (Format).
            if right or element is None:
                press = False
            elif layer > 0:
                press = (ax_attr(element, "AXRole") == "AXMenuItem"
                         and ax_attr(ax_attr(element, "AXParent"), "AXRole") == "AXMenu"
                         and not ax_attr(element, "AXChildren"))
            else:
                press = (to != pid and clicks == 1
                         and "AXPress" in (AXUIElementCopyActionNames(element, None)[1] or ()))
            if press:
                AXUIElementSetMessagingTimeout(element, 1.0 if layer > 0 else 0.3)    # one that opens a dialog or a list answers late
                if AXUIElementPerformAction(element, "AXPress") in (0, kAXErrorCannotComplete):
                    count = 0
            for click, x, y in _each_click(element, count, x, y):
                seen = None if right else frame_now(element, 0.1)
                for kind in (down, up):
                    event = CGEventCreateMouseEvent(source, kind, CGPointMake(float(x), float(y)), button)
                    if event is None:
                        raise RuntimeError("macOS made no mouse event")
                    CGEventSetIntegerValueField(event, kCGMouseEventClickState, click)
                    CGEventSetIntegerValueField(event, _FIELD_BUTTON, button)
                    CGEventSetIntegerValueField(event, _FIELD_WINDOW, inside)
                    where(event.__c_void_p__(), _Point(x - left, y - top))   # the point inside the window
                    CGEventSetFlags(event, 0)                                # no modifier key held
                    CGEventPostToPid(to, event)
                    if kind == down:
                        x, y = _let_go(element, seen, x, y, 0.03)            # a real click is held a moment
            made = True
            # The keyboard is held until the app has taken the click: it has
            # answered a question put after it, and a right click's menu shows.
            waited = time.monotonic() + _KEYBOARD_WAIT
            app = AXUIElementCreateApplication(to)
            AXUIElementSetMessagingTimeout(app, _KEYBOARD_WAIT)
            ax_attr(app, "AXRole")
            while lists and time.monotonic() < waited and not (
                    _agent_screen_popups(pid) | _agent_screen_popups(to)) - shown:
                time.sleep(0.01)
        finally:
            try:
                _agent_screen_keyboard_free(held)
            finally:
                screen.mouse_up(made)    # after a failure too, or the arrow stays down
        return x, y

    def _drag_on_agent_screen(self, x, y, to_x, to_y):
        """drag_drop on the Agent screen: the left button is pressed at
        (x, y), moved to (to_x, to_y) and let go there, as on your screen
        (drag). The events go to the window at (x, y), as a click's do: a
        window of the agent's apps, else the desktop there, whose icons are
        Finder's (_agent_screen_desktop_at). The press does not wait for the
        agent's mouse, which is only drawn, as for a click: the mouse goes on
        to the second point while the events go there. A drag that starts a
        drag and drop, as a folder dragged onto another, ends where the events
        say, not where your pointer is (measured). Your pointer does not move
        and your keyboard stays yours (the part "the keyboard stays with you").
        A Stop before the press sends nothing. Raised, with the reason, when it
        was not made."""
        from ...agent_screen.mac.service import agent_screen, _eased
        if self.stop_event and self.stop_event.is_set():
            raise RuntimeError("Stopped by user")
        screen = agent_screen()
        screen.mouse_to(x, y)
        held, made = [], False
        try:
            pids = screen.pids()
            found = _agent_screen_window_at(screen.place, pids, x, y) or _agent_screen_desktop_at(screen.place, x, y)
            if found is None:
                raise RuntimeError(f"no window of the agent's apps and no desktop is at {x:.0f},{y:.0f} "
                                   "on the Agent screen")
            window, pid, layer, left, top = found
            to, inside = _agent_screen_drawn_by(pid, window)
            held = _agent_screen_keyboard_hold(pids | {pid, to}, pid)     # from here the agent's app is refused the keyboard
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
                CGEventSetIntegerValueField(event, _FIELD_WINDOW, inside)
                where(event.__c_void_p__(), _Point(at_x - left, at_y - top))   # the point inside the window
                CGEventSetFlags(event, 0)                                      # no modifier key held
                CGEventPostToPid(to, event)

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
            made = True
            _agent_screen_read(to, _KEYBOARD_WAIT)
        finally:
            try:
                _agent_screen_keyboard_free(held)
            finally:
                screen.mouse_up(made)    # after a failure too, or the arrow stays down
        logger.info(f"Agent screen: dragged from ({x}, {y}) to ({to_x}, {to_y})")
        return {"status": "success", "action": "drag", "start": (x, y), "end": (to_x, to_y)}

    def _scroll_on_agent_screen(self, index, element_info, direction):
        """scroll on the Agent screen, as on your screen: three scrolls of
        five lines at the middle of the element, a twentieth of a second
        apart. They go as events to the window of the agent's apps there
        (_agent_screen_window_at), and do not wait for the agent's mouse,
        which is only drawn; it does not press. Your pointer does not move and
        nothing comes in front. After a Stop nothing is sent."""
        from ...agent_screen.mac.service import agent_screen
        # A positive sideways value scrolls left, as a positive one up or down scrolls up (measured in TextEdit).
        lines = {"up": (5, 0), "down": (-5, 0), "left": (0, 5), "right": (0, -5)}.get(str(direction).lower())
        if lines is None:
            return {"status": "error", "action": "scroll", "index": index,
                    "message": f"Invalid scroll direction: {direction}. Use 'up', 'down', 'left', or 'right'"}
        x, y = self._scroll_point(element_info)
        if self.stop_event and self.stop_event.is_set():
            return {"status": "stopped", "action": "scroll", "index": index, "message": "Stopped by user"}
        screen = agent_screen()
        screen.mouse_to(x, y, press=False)
        found = _agent_screen_window_at(screen.place, screen.pids(), x, y)
        if found is None:
            return {"status": "error", "action": "scroll", "index": index,
                    "message": f"no window of the agent's apps is at {x:.0f},{y:.0f} on the Agent screen"}
        window, pid, _, left, top = found
        to, inside = _agent_screen_drawn_by(pid, window)
        where, source = _agent_screen_calls()[0], self._quartz_source()
        for _ in range(3):
            event = CGEventCreateScrollWheelEvent(source, kCGScrollEventUnitLine, 2, *lines)
            if event is None:
                return {"status": "error", "action": "scroll", "index": index, "message": "macOS made no scroll event"}
            CGEventSetLocation(event, CGPointMake(float(x), float(y)))
            CGEventSetIntegerValueField(event, _FIELD_WINDOW, inside)
            where(event.__c_void_p__(), _Point(x - left, y - top))   # the point inside the window
            CGEventSetFlags(event, 0)
            CGEventPostToPid(to, event)
            time.sleep(0.05)
        _agent_screen_read(to, 3.0)
        self._note_click(index, x, y)
        logger.info(f"Agent screen: scrolled element {index} {direction} at ({x}, {y})")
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
        begun, over = time.monotonic(), None
        while True:
            front = _apps_front_to_back(place, screen.pids())    # the agent's apps there, front to back
            if front and front[0][0] == pid:
                break
            if time.monotonic() > begun + 1.0:
                return {"status": "error", "action": "switch_app", "id": app_id, "app": name,
                        "message": f"'{name}' did not come on top."}
            if (over is None and front and front[0][0] not in lent and time.monotonic() > begun + 0.15
                    and _agent_screen_read(front[0][0], 0.2)):
                # While no window of yours is in front (all minimized), macOS keeps the agent's window that was
                # in front last above the others. Its app is hidden for a moment, about 0.05 s, and lets this one by.
                # Not one that hangs: hide waits for it.
                over = NSRunningApplication.runningApplicationWithProcessIdentifier_(front[0][0])
                if over is not None:
                    over.hide()              # what it gives back says nothing
                    while (front[0][0] in [other for other, *_ in _apps_front_to_back(place, screen.pids())]
                           and time.monotonic() < begun + 0.65):
                        time.sleep(0.01)
                    AXUIElementPerformAction(window, "AXRaise")
                    over.unhide()
            time.sleep(0.02)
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
        done, to = 0, None
        for char in text:
            if self.stop_event and self.stop_event.is_set():
                break
            if pid in self.leaving:
                # Not a Stop: the step ends as one that failed, and the run goes on.
                raise RuntimeError("the user is taking this app back: the rest was not typed")
            to = to or _agent_screen_keys_to(pid, self._agent_screen_keys.get(pid))
            if char in "\n\t":
                held = _agent_screen_keyboard_hold(pids, pid)
                try:
                    _agent_screen_press(pid, *((_KEY_RETURN, "\r") if char == "\n" else (_KEY_TAB, "\t")), to=to)
                    _agent_screen_read(to, _KEYBOARD_WAIT)
                    to = None                  # it may have closed the window
                finally:
                    _agent_screen_keyboard_free(held)
            elif ord(char) >= 0x20 and char != "\x7f":
                _agent_screen_press(pid, keyboardMapping.get(char, _KEY_A), char,
                                    _SHIFT if pyautogui.isShiftCharacter(char) else 0, to)
                time.sleep(0.001)
            done += 1
        _agent_screen_read(pid, 3.0)      # a busy app is waited for, up to 3 s, as on Windows
        return done, len(text)

    def _input_on_agent_screen(self, index, element_info, value, field=None):
        """input on the Agent screen, done as on your screen: the element is
        clicked (_click_on_agent_screen), all its text is selected through
        Accessibility, and the value is pasted over it once with the app's own
        Paste menu item (a Cmd+V would not reach an app that is not in front).
        The text goes in 0.18 s after the app took the click: a page may open
        another box on the click, and the cursor goes there (0.1 s was too
        early for one that took 0.15 s). Nothing is
        read back and written again another way (see ControllerService.input).
        An empty value deletes the selection with the Delete key handed to the
        app. Your mouse and keyboard are not used, and your clipboard only for
        the paste, saved and put back.

        Nothing is written unless the click put the cursor in the element:
        the app's focused element must hold the point clicked. Otherwise the
        value would go to what had the cursor before. With `field` (see
        input) nothing is clicked."""
        from ...agent_screen.mac.service import agent_screen
        x, y = self._get_click_coords_for_element(element_info)
        value = "" if value is None else str(value)
        screen = agent_screen()
        ready = 0.0
        if field is None:
            try:
                x, y = self._click_on_agent_screen(x, y, element=element_info.get('ax_element'))
            except RuntimeError as e:
                status = "stopped" if str(e) == "Stopped by user" else "error"
                return {"status": status, "action": "input", "index": index, "message": str(e)}
            ready = time.monotonic() + 0.18 - 0.05     # _paste_text takes the 0.05 s itself
            self._note_click(index, x, y)
            found = _agent_screen_window_at(screen.place, screen.pids(), x, y)
        else:
            found = _agent_screen_front(screen.place, screen.pids())
        pid = found[1] if found else None
        item = _menu_item(pid, "V") if found and value else None
        while time.monotonic() < ready and not (self.stop_event and self.stop_event.is_set()):
            time.sleep(0.01)
        focused = (field or _cursor_at(_focused(pid), x, y)) if found else None
        if focused is None:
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
            before = _ax_text(focused)
            _agent_screen_press(pid, _KEY_DELETE, "\x7f", to=_agent_screen_keys_to(pid, found[0]))
            if not before or not _took(focused, before, "", 1.0):      # the key is in before the next tool writes
                _agent_screen_read(pid, 3.0)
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
            if item is not None:
                _after_keys(pid)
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
                    to = _agent_screen_keys_to(pid, window)
                    _agent_screen_press(pid, code, char, flags, to)
                    _agent_screen_read(to, _KEYBOARD_WAIT)
                _agent_screen_read(pid, _KEYBOARD_WAIT)
            finally:
                _agent_screen_keyboard_free(held_keyboard)
        except RuntimeError as e:
            return {"status": "error", "action": "hotkey", "shortcut": shortcut, "message": str(e)}
        if not _agent_screen_read(pid, 3.0) and _still_runs(pid):    # a busy app: waited for up to 3 s
            return {"status": "error", "action": "hotkey", "shortcut": shortcut,
                    "message": f"the app was busy and has not read '{wanted}' yet: it may arrive late. "
                               "Look before going on."}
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
        self._made_anew(element_info)
        now, visible_rect = self._live_rects(element_info)
        visibility = element_info.get('visibility', 'full')
        rect = visible_rect if visibility.startswith('partial') else now

        if element_info.get('type') in _EDITABLE_TYPES:
            return self._rect_center(rect)
        point = self._point_on_content(element_info.get('ax_element'), rect)
        return self._point_on_it(element_info, now, rect, point)

    def _made_anew(self, element_info):
        """A page can throw an element away after the scan and make it anew (a
        list that loads again). The new one takes its place here, when it is
        of the same kind and name and at the same place. RuntimeError when
        there is none: a press at the old place would land on something else.
        An app that names no more than its window there is not asked further."""
        element, kind = element_info.get('ax_element'), str(element_info.get('type'))
        if (element is None or kind.startswith("MenuItem")        # a closed menu: _menu_is_closed
                or AXUIElementCopyAttributeValue(element, "AXRole", None)[0] != kAXErrorInvalidUIElement):
            return
        at = self._rect_center(element_info.get('visible_rect') or element_info['rect'])
        for rest in (0.0, 0.03):             # a browser's first answer can be an old one
            time.sleep(rest)
            named = _named_at(element, *at, 0.3)
            if named is None or str(ax_attr(named, "AXRole")) in ("AXWindow", "AXApplication", "AXMenuBar"):
                return
            for _ in range(4):
                role = str(ax_attr(named, "AXRole") or "") if named is not None else ""
                if role[2:] == kind and build_label(named, ELEMENT_CONFIG.get(role, {})) == element_info.get('name'):
                    element_info['ax_element'] = named
                    return
                named = ax_attr(named, "AXParent") if named is not None else None
        raise RuntimeError(f"'{element_info.get('name', '')}' is not there any more: it changed after the screenshot. "
                           "Nothing was done. Look again.")

    def _point_on_it(self, element_info, now, rect, point):
        """`point`, the middle of the element, or another point of `rect` when
        the middle is not on the element itself. `now` is its whole box.
          - Another element that is pressed by itself lies there, as a button
            in the middle of a card: the nearest point that is on none. One
            of the same name is the same thing: a link in a button.
          - A link over two lines of text: its box holds both pieces, and the
            middle lies between them. The last piece begins at the left edge
            and the first one ends at the right edge (right to left: the
            other way round)."""
        kind, was, element = element_info.get('type'), element_info['rect'], element_info.get('ax_element')
        if kind not in _PRESSED or element is None:
            return point
        inside = []
        for other in self.elements_mapping.values():
            box = other['rect']
            if (other.get('type') in _PRESSED and other.get('name') != element_info.get('name') and was.left <= box.left
                    and was.top <= box.top and box.right <= was.right and box.bottom <= was.bottom and box != was):
                inside.append(box)
        dx, dy = now.left - was.left, now.top - was.top      # they moved with it since the scan

        def free(spot):
            return not any(box.left - 2 <= spot[0] - dx < box.right + 2 and box.top - 2 <= spot[1] - dy < box.bottom + 2
                           for box in inside)

        wide, high = rect.right - rect.left, rect.bottom - rect.top
        if not free(point):
            spots = [(rect.left + wide * a // 10, rect.top + high * b // 10) for a in range(1, 10) for b in (2, 5, 8)]
            return min(filter(free, spots), default=point,
                       key=lambda spot: (spot[0] - point[0]) ** 2 + (spot[1] - point[1]) ** 2)
        if kind == "Link" and high >= _TWO_LINES and _is_on(element, *point) is False:
            for spot in ((rect.left + 8, rect.bottom - 8), (rect.right - 8, rect.top + 8),
                         (rect.right - 8, rect.bottom - 8), (rect.left + 8, rect.top + 8)):
                if _is_on(element, *spot):
                    return spot
        return point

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
        Accessibility handle (an item of the menu bar), or one that no longer
        gives a frame, keeps the scan's rects."""
        rect = element_info['rect']
        visible = element_info.get('visible_rect') or rect
        ax_el = element_info.get('ax_element')
        now = frame_now(ax_el)
        if now is None:
            return rect, visible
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

    def _scroll_point(self, element_info):
        """Where a scroll on the element goes: its middle, where it is now. A
        scroll before this one can have taken it out of view. Then where the
        scan had it: the list it was in is still there."""
        element, (_, rect) = element_info.get('ax_element'), self._live_rects(element_info)
        x, y = self._rect_center(rect)
        if element is not None and not is_at(element, x, y):
            x, y = self._rect_center(element_info.get('visible_rect') or element_info['rect'])
        return x, y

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

    def wait_for_menu(self):
        """After a choice in a menu, or an Escape: waits until the menu is
        gone, 0.6 s at most. True when one was open. It blinks and fades for
        0.35 s, and takes every click and key that comes meanwhile (measured
        in Brave)."""
        pids = None
        if self.agent_screen:
            from ...agent_screen.mac.service import agent_screen
            pids = agent_screen().pids()
        late, opened = time.monotonic() + 0.6, bool(_open_menus(pids))
        while (opened and _open_menus(pids) and time.monotonic() < late
               and not (self.stop_event and self.stop_event.is_set())):
            time.sleep(0.01)
        return opened

    def wait_for_context_menu(self, late):
        """After a right click on your screen, before a key that is for its
        menu: until the menu is open, till `late` at most (a page may open one
        of its own, which is no window)."""
        while (not _open_menus() and time.monotonic() < late
               and not (self.stop_event and self.stop_event.is_set())):
            time.sleep(0.01)

    def cursor_field(self):
        """The text field that has the cursor now, where typewrite writes, or
        None."""
        if not self.agent_screen:
            field = _focused()
        else:
            from ...agent_screen.mac.service import agent_screen
            screen = agent_screen()
            front = _agent_screen_front(screen.place, screen.pids())
            field = _focused(front[1]) if front else None
        if self.clicks and not _text_field(field):
            field = _cursor_at(field, *self.clicks[-1]["point"])
        return field if _text_field(field) else None

    def was_clicked(self, field):
        """True when the last click went into the text field `field`."""
        return bool(self.clicks) and _holds(field, *self.clicks[-1]["point"])

    def nothing_new_over(self, element_info, x, y):
        """True when the element stands where the scan had it, and what takes a
        press on it there was on the screen at the scan too, or is not named:
        no tool of this step covered it."""
        element = element_info["ax_element"]
        named = _named_at(element, x, y, 0.1) if frame_now(element) == element_info["rect"] else element
        return named is None or any(named == other.get("ax_element") for i, other in self.elements_mapping.items()
                                    if other is not element_info and other.get("ax_element") is not None)

    def _menu_is_closed(self, element_info):
        """True for an item of a menu that is not open any more. A click of the
        person closes the agent's open menu, one on their own screen too (0.1 s
        later, measured), and the agent's click would go to what is behind it."""
        item = element_info.get('ax_element')
        if item is None or not str(element_info.get('type')).startswith("MenuItem"):
            return False
        x, y = self._get_click_coords_for_element(element_info)
        if is_at(item, x, y):
            return False
        time.sleep(0.05)             # a browser's first answer can be an old one
        return not is_at(item, x, y)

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

            if self._menu_is_closed(element_info):
                return {"status": "error", "action": "click", "index": index,
                        "message": f"The menu of element {index} is closed by now: any click of the user closes it. "
                                   "Nothing was clicked. Open it again. If it closes once more, open it and choose "
                                   "with the arrow keys and Enter in the same step."}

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
            self._warp_move_click(click_x, click_y, click_count=1, element=element_info.get('ax_element'))
            self._note_click(index, click_x, click_y)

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

        The old clipboard goes back 0.8 s after Cmd+V. An app reads the
        pasteboard only when it gets round to handling the
        paste, and a busy web page or Office can take longer than a fraction
        of a second, which would paste the OLD clipboard. With `field`, the
        text field pasted into, it goes back as soon as the field
        shows the text (_shows; 4,000 letters were in after 0.1 s), and a long
        text has longer for it, 5 ms a letter. If something else writes the
        clipboard in that window, it is left alone.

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
            _shows(field, before, text, 0.8 if before is None else max(0.8, len(text) * 0.005))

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
        _after_keys(pid)
        if whole:
            self._empty_field(element, pid)
        before = _ax_text(element)
        expected = text if whole else _spliced(element, before, text)

        def insert():
            if before is None or _in_page(element):
                return False
            if whole:
                self._select_all(element, pid)
            return (AXUIElementSetAttributeValue(element, "AXSelectedText", text) == 0
                    and _took(element, before, expected, 1.0))

        def paste():
            # A short line on the Agent screen is typed: 0.1 s, while Paste can do nothing in a page whose
            # field took the cursor by itself, which shows only 1.3 s later (measured in Brave).
            if pid is not None and not whole and len(text) <= 100 and "\n" not in text:
                return False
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
                self._paste_text(text, None if pid is None else press, field=element)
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
        now = _focused(pid) if element is not None else None
        if now is not None and now != element and _plain(text) in (_plain(_ax_text(now)) or ""):
            return "pasted"    # a page opened another box meanwhile: the paste went there, with the cursor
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
        """Type `text` on your screen, where the cursor is: the key presses a
        person makes, Shift too, about a ms a letter (none was lost with no
        rest at all, 2,000 letters into a page busy with each one). Each
        carries its character, on its own key where a US keyboard has one,
        else on the A key: the app gets the character itself, whatever
        keyboard is set. A line end is the
        Return key and a tab the Tab key; another control character is dropped,
        as on the Agent screen (_type_on_agent_screen). False at a Stop."""
        from pyautogui._pyautogui_osx import keyboardMapping
        source, shift = self._quartz_source(), False

        def post(code, down, flags, char=None):
            event = CGEventCreateKeyboardEvent(source, code, down)
            if event is None:
                raise RuntimeError("macOS made no key event")
            if char is not None:
                CGEventKeyboardSetUnicodeString(event, len(char.encode("utf-16-le")) // 2, char)
            CGEventSetFlags(event, flags)
            CGEventPost(kCGHIDEventTap, event)

        try:
            for char in text.replace("\r\n", "\n").replace("\r", "\n"):
                if self.stop_event and self.stop_event.is_set():
                    return False
                if char in "\n\t":
                    code, char = (_KEY_RETURN, "\r") if char == "\n" else (_KEY_TAB, "\t")
                elif ord(char) >= 0x20 and char != "\x7f":
                    code = keyboardMapping.get(char, _KEY_A)
                else:
                    continue
                if pyautogui.isShiftCharacter(char) != shift:
                    shift = not shift
                    post(_KEY_SHIFT, shift, _SHIFT if shift else 0)
                for down in (True, False):
                    post(code, down, _SHIFT if shift else 0, char)
                time.sleep(0.001)
        finally:
            if shift:
                post(_KEY_SHIFT, False, 0)
        return True

    def input(self, index, value, field=None):
        """Input text into element by index. `field`: the text field that has
        the cursor since the click on this element just before (_clicked_field
        in view.py): the text goes in there, without another click."""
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
                return self._input_on_agent_screen(index, element_info, value, field)

            if field is None:
                click_x, click_y = self._get_click_coords_for_element(element_info)
                click_x, click_y = self._warp_move_click(click_x, click_y, element=element_info.get('ax_element'))
                self._note_click(index, click_x, click_y)
                time.sleep(0.1)      # a page may open another box on the click, and the cursor goes there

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
            field = field or _cursor_at(_focused(), click_x, click_y)
            self._select_all(field, None)
            if value:
                try:
                    self._paste_text(value, field=field)
                except _ClipboardUnavailable as e:
                    return {"status": "error", "action": "input", "index": index,
                            "message": f"the clipboard is not available ({e}): nothing was written. Use typewrite."}
            else:
                before = _ax_text(field)
                pyautogui.press('backspace')
                if not before or not _took(field, before, "", 1.0):
                    time.sleep(0.1)  # the key is in before the next tool writes through Accessibility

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
            self._warp_move_click(click_x, click_y, click_count=2, element=element_info.get('ax_element'))
            self._note_click(index, click_x, click_y)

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
            self._warp_move_click(click_x, click_y, click_count=3, element=element_info.get('ax_element'))
            self._note_click(index, click_x, click_y)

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

            center_x, center_y = self._scroll_point(element_info)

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

    def _ground_point(self, x, y):
        """The point of the screen that `x` and `y` of the screenshot stand for,
        each from 0 to 1000 whatever its size: it shows the whole display the
        agent works on. Raised, with what to send instead, when they are not."""
        try:
            x, y = float(x), float(y)
        except (TypeError, ValueError):
            raise ValueError(f"A point is two numbers from 0 to 1000, got ({x}, {y})")
        if not (0 <= x <= 1000 and 0 <= y <= 1000):
            raise ValueError(f"A point goes from 0 to 1000 across the screenshot, whatever its size in pixels, got "
                             f"({x:g}, {y:g}): divide a pixel by the picture's width (or height) and multiply by 1000")
        if self.agent_screen:
            from ...agent_screen.mac.service import agent_screen
            left, top, wide, high = agent_screen().place
        else:
            screen = get_screen()
            left, top, wide, high = screen["x"], screen["y"], screen["width"], screen["height"]
        # 1000 is the last point of the screen, not the one past it
        return left + min(round(x * wide / 1000), wide - 1), top + min(round(y * high / 1000), high - 1)

    def ground_click(self, x, y, button="left", clicks=1):
        """Click at a point of the screenshot (_ground_point), for what has no
        element: `clicks` times with the left button, or once with the right."""
        said = {"action": "ground_click", "x": x, "y": y}
        try:
            at_x, at_y = self._ground_point(x, y)
            if str(button).strip().lower() == "right":
                button, clicks = "right", 1
                self._warp_move_right_click(at_x, at_y)
            else:
                button, clicks = "left", max(1, min(int(clicks), 10))
                self._warp_move_click(at_x, at_y, click_count=clicks)
            self._note_click("", at_x, at_y)
            logger.info(f"Clicked at ({at_x}, {at_y}): {button}, {clicks}")
            return {"status": "success", **said, "button": button, "clicks": clicks}

        except Exception as e:
            logger.error(f"Error clicking at ({x}, {y}) of the screenshot: {str(e)}")
            return {"status": "stopped" if str(e) == "Stopped by user" else "error", **said, "message": str(e)}

    def ground_drag(self, from_x, from_y, to_x, to_y):
        """Hold the left button at one point of the screenshot (_ground_point)
        and let it go at another, for what has no element."""
        said = {"action": "ground_drag", "from_x": from_x, "from_y": from_y, "to_x": to_x, "to_y": to_y}
        try:
            start, end = self._ground_point(from_x, from_y), self._ground_point(to_x, to_y)
            if self.agent_screen:
                result = self._drag_on_agent_screen(*start, *end)
            else:
                self._force_focus_target_app()
                result = self.drag(*start, *end)
            if result.get("status") != "success":
                raise RuntimeError(result.get("message"))
            self._note_click("", *start)
            self._note_click("", *end)
            return {"status": "success", **said}

        except Exception as e:
            logger.error(f"Error dragging from ({from_x}, {from_y}) to ({to_x}, {to_y}) of the screenshot: {str(e)}")
            return {"status": "stopped" if str(e) == "Stopped by user" else "error", **said, "message": str(e)}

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
            # indentation (see _paste_text), a long one too, as a canvas is
            # slower than the keys, and other text is typed.
            field = _focused()
            if _text_field(field):
                how = self._write_text(field, text, whole=False)
            elif '\n' in text or len(text) > 100:
                self._paste_text(text)
                how = "pasted"
            else:
                how = "typed" if self._type_keys(text) else "stopped"
            if how == "stopped":
                logger.info("typewrite interrupted by stop_event")
                return {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}

            logger.info(f"typewrite: {how} '{text}' ({len(text)} chars)")
            return {"status": "success", "action": "typewrite", "text": text,
                    "message": "verify yourself using visual"}

        except Exception as e:
            logger.error(f"typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}