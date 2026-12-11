# AutoCua/mac/controller/service.py
# macOS version — all mouse interactions via Quartz with proven approach:
#   - kCGEventSourceStatePrivate (not CombinedSessionState)
#   - CGWarpMouseCursorPosition for cursor placement
#   - CGEventSetLocation on all down/up events
# Keyboard/scroll still use pyautogui (works fine on macOS)

import ctypes
import logging
import subprocess
import sys
import time
import objc
import pyautogui
import Quartz
from Quartz import (
    CGEventCreateMouseEvent, CGEventPost, CGEventSourceCreate,
    CGEventSetIntegerValueField, CGEventSetLocation,
    CGEventSetFlags, CGEventPostToPid,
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
)
from ApplicationServices import (AXIsProcessTrusted, AXUIElementPerformAction, AXUIElementCopyActionNames,
                                 AXUIElementCreateApplication, AXUIElementSetMessagingTimeout)
from Cocoa import (NSWorkspace, NSApplicationActivateIgnoringOtherApps, NSData,
                   NSPasteboard, NSPasteboardItem, NSPasteboardTypeString)
from ..tree.element import get_screen, _find_topmost_app_on_screen, find_app, ax_attr, get_frame, Rect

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


# ---- Agent screen: the click on the agent's own display (_click_on_agent_screen).
# macOS has one pointer, and it stays with you, on your screen. So a click on
# the Agent screen is not made with it: its events are handed straight to the
# app of the agent whose window is at the point, by its process id
# (CGEventPostToPid). Nothing comes in front and your pointer does not move.
# It stands on two parts of macOS that Apple does not document, looked up by
# name: event field 51 with CGEventSetWindowLocation (the window an event is
# for, and the point inside it), and SLPSPostEventRecordTo (a window is made
# key inside its app). It is the way the Agent screen's Rust tools clicked
# before they were taken out (5347616, mac/controller/tool/agent_screen_tools.rs).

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


def _agent_screen_window_at(place, pids, x, y):
    """The window a click at (x, y) is for: the front-most window of the
    agent's apps (`pids`) that holds the point, from macOS's own list, front
    to back. A window of another app over it does not count: the events go to
    the app by its process id. The strip each app owns along the top of the
    Agent screen (its piece of the menu bar) is not a window to click in.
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
        return int(about[kCGWindowNumber]), pid, layer, left, top
    return None


def _agent_screen_make_key(pid, window):
    """Make a window key inside its own app, before a click on it. Three
    records go to the app: "you are in focus, with this window", then a mouse
    down and up for that window that land nowhere: without those two the first
    real click only wakes the window and is lost. The app then believes it is
    active. macOS does not: nothing comes in front, no window is raised, and
    your typing still goes to your own app."""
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
    time.sleep(0.05)                             # the app takes them in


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
# held only until the app has taken the click: about a tenth of a second. And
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


def _agent_screen_keyboard_hold(agent_pids):
    """Before a click on the Agent screen: keep the keyboard with your own apps
    (the part above). Gives the apps put on the list, for
    _agent_screen_keyboard_free. An app of the agent is never put on it. Raised
    when macOS took none of yours: the click is then not made."""
    keyboard, front, pid_of, put_on, _, listed = _agent_screen_keyboard_calls()
    if listed():
        return []                # the list is in use: it is not ours to change
    yours = []
    for who in (lambda serial: keyboard(ctypes.byref(serial), ctypes.byref(ctypes.c_uint32())),
                lambda serial: front(ctypes.byref(serial))):
        serial, pid = _Serial(), ctypes.c_int32()
        if (who(serial) == 0 and pid_of(ctypes.byref(serial), ctypes.byref(pid)) == 0
                and pid.value not in agent_pids and (serial.high, serial.low) not in yours):
            yours.append((serial.high, serial.low))
    if not yours:
        return []                # no app of yours is in front: there is no typing to keep
    _agent_screen_keyboard_watch(yours)
    held = [serial for serial in yours if put_on(ctypes.byref(_Serial(*serial))) == 0]
    if not held:
        _agent_screen_keyboard_watch([])
        raise RuntimeError("macOS did not keep the keyboard with your own app, so the click was not made")
    return held


def _agent_screen_keyboard_free(held):
    """After the click: your apps come off the list, and it is empty as before."""
    if held:
        take_off = _agent_screen_keyboard_calls()[4]
        for serial in held:
            take_off(ctypes.byref(_Serial(*serial)))
        _agent_screen_keyboard_watch([])


def _agent_screen_popups(pid):
    """The menus and other pop-ups an app shows now: the ids of its windows
    above the layer of normal windows."""
    listed = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID) or []
    return {int(about[kCGWindowNumber]) for about in listed
            if int(about.get(kCGWindowOwnerPID, -1)) == pid and int(about.get(kCGWindowLayer, 0)) > 0}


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

    def _warp_move_click(self, x, y, click_count=1):
        """
        Full click sequence with ONE event source (proven working approach):
        force-focus target app → warp cursor → move event → click down/up.

        In an Agent screen run the click is made on the Agent screen instead
        (_click_on_agent_screen): the same point and count, the agent's mouse
        there first. It never falls through to the real pointer.
        """
        if self.agent_screen:
            self._click_on_agent_screen(x, y, click_count)
            return

        self._force_focus_target_app()

        point = CGPointMake(float(x), float(y))
        source = self._quartz_source()

        # Warp cursor physically
        CGWarpMouseCursorPosition(point)
        CGAssociateMouseAndMouseCursorPosition(True)
        time.sleep(0.5)

        # Move event (same source)
        move = CGEventCreateMouseEvent(
            source, kCGEventMouseMoved, point, kCGMouseButtonLeft
        )
        if move is None:
            logger.error("Quartz: failed to create move event")
            return
        CGEventPost(kCGHIDEventTap, move)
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

    def _click_on_agent_screen(self, x, y, clicks=1, right=False):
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
        reason, when it was not made."""
        from ...agent_screen.mac.service import agent_screen
        screen = agent_screen()
        pressed = time.monotonic() + screen.mouse_to(x, y)
        held = []
        try:
            while time.monotonic() < pressed:
                if self.stop_event and self.stop_event.is_set():
                    raise RuntimeError("Stopped by user")
                time.sleep(0.02)
            pids = screen.pids()
            found = _agent_screen_window_at(screen.place, pids, x, y)
            if found is None:
                raise RuntimeError(f"no window of the agent's apps is at {x:.0f},{y:.0f} on the Agent screen")
            window, pid, layer, left, top = found
            held = _agent_screen_keyboard_hold(pids)     # from here the agent's app is refused the keyboard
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
                screen.mouse_up()    # after a failure or a Stop too, or the arrow stays down

    # ------------------------------------------------------------------
    # Click coordinate calculation
    # ------------------------------------------------------------------

    def _get_click_coords_for_element(self, element_info):
        """The element's geometric center. That is the click point.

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
        visibility = element_info.get('visibility', 'full')
        if visibility.startswith('partial'):
            rect = element_info.get('visible_rect') or element_info['rect']
        else:
            rect = element_info['rect']

        if element_info.get('type') in _EDITABLE_TYPES:
            return self._rect_center(rect)
        return self._point_on_content(element_info.get('ax_element'), rect)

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

    def _paste_text(self, text):
        """Insert `text` verbatim at the focused caret via the clipboard (Cmd+V).

        The insertion path for `input` (every value) and for multi-line
        `typewrite` content, same as Windows. The whole string lands at once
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
        of a second, which would paste the OLD clipboard. If something else
        writes the clipboard in that window, it is left alone.

        Raises _ClipboardUnavailable, before any key is sent, if the value
        can't be put on the pasteboard; the user's clipboard is put back first.
        """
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
            pyautogui.hotkey('command', 'v')
            time.sleep(max(0.8, len(text) * 0.005))

            # Put the user's clipboard back, unless something else wrote to it
            # meanwhile (the user copied something during the paste).
            try:
                if pb.changeCount() == ours:
                    _restore_pasteboard(pb, saved)
            except Exception:
                pass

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

            # An Agent screen run: input is not hooked to the Agent screen yet.
            # It never falls through to the person's pointer, keyboard and
            # clipboard below.
            if self.agent_screen:
                return {"status": "error", "action": "input", "index": index,
                        "message": "input does not work on the Agent screen yet"}

            click_x, click_y = self._get_click_coords_for_element(element_info)
            self._warp_move_click(click_x, click_y, click_count=1)
            self._note_click(index, click_x, click_y)
            time.sleep(0.1)

            # Select all and delete existing content (Cmd+A on macOS)
            pyautogui.hotkey('command', 'a')
            time.sleep(0.05)
            pyautogui.press('backspace')
            time.sleep(0.05)

            # The value is INSERTED whole through the clipboard (Cmd+V into the
            # focused element), single-line and multi-line alike, same as
            # Windows. One paste replaces ~40 ms per keystroke, every character
            # arrives verbatim, and auto-indenting editors don't compound the
            # indentation already in `value` (see _paste_text). This replaced
            # the per-app "slow typing" list: Terminal and iTerm2 both bind
            # Cmd+V. Keystrokes remain only as the fallback when the clipboard
            # itself can't be used, and only for single-line values: typed,
            # every newline would be a Return, which is what pasting avoids.
            value = "" if value is None else str(value)
            pasted = False
            if value:
                if self.stop_event and self.stop_event.is_set():
                    return {"status": "stopped", "action": "input", "message": "Stopped by user"}
                try:
                    self._paste_text(value)
                    pasted = True
                except _ClipboardUnavailable as e:
                    if '\n' in value:
                        raise
                    logger.info(f"clipboard unavailable ({e}); typing the value instead")
                    for char in value:
                        if self.stop_event and self.stop_event.is_set():
                            return {"status": "stopped", "action": "input", "message": "Stopped by user"}
                        pyautogui.write(char, interval=0.04)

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
            elif direction.lower() == "left":
                for _ in range(scroll_amount):
                    pyautogui.hscroll(-scroll_clicks, x=center_x, y=center_y)
                    time.sleep(0.05)
            elif direction.lower() == "right":
                for _ in range(scroll_amount):
                    pyautogui.hscroll(scroll_clicks, x=center_x, y=center_y)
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
            # An Agent screen run: typewrite is not hooked to the Agent screen
            # yet. It never falls through to the person's keyboard below.
            if self.agent_screen:
                return {"status": "error", "action": "typewrite",
                        "message": "typewrite does not work on the Agent screen yet"}

            # Multi-line: paste verbatim so auto-indenting editors don't compound
            # the indentation (see _paste_text). Replaces any active selection,
            # which is exactly what the line-edit workflow expects.
            if '\n' in text:
                if self.stop_event and self.stop_event.is_set():
                    logger.info("typewrite interrupted by stop_event")
                    return {"status": "stopped", "action": "typewrite",
                            "message": "Stopped by user"}
                self._paste_text(text)
            else:
                for char in text:
                    if self.stop_event and self.stop_event.is_set():
                        logger.info("typewrite interrupted by stop_event")
                        return {"status": "stopped", "action": "typewrite",
                                "message": "Stopped by user"}
                    pyautogui.write(char, interval=0.04)
            time.sleep(0.22)

            logger.info(f"Canvas input: typed '{text}' ({len(text)} chars)")
            return {"status": "success", "action": "typewrite", "text": text,
                    "message": "verify yourself using visual"}

        except Exception as e:
            logger.error(f"typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}