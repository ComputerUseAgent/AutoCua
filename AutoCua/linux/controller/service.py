# AutoCua/linux/controller/service.py
# Linux version — every pointer action goes through the XDG RemoteDesktop
# portal (tool/mouse_keyboard.rs). On Wayland that is the only unprivileged way
# to reach a native window: the AT-SPI event generator, pynput and pyautogui
# all inject through XWayland, which native windows never see (measured on
# GNOME 50 — see mouse_keyboard.rs). An element the scanner resolved to an
# AT-SPI ref can ALSO be activated through its Action interface, which needs
# neither consent nor a pointer: that is the path for partially visible
# elements (the macOS scanner's AXPress rule) and the fallback when the
# portal session is unavailable.
#
# In an Agent screen run, left_click, right_click, input, scroll, typewrite,
# ground_click and ground_drag (and hotkey, in hotkey/service.py) act on the
# Agent screen instead, with its own pointer and keyboard: see "Agent screen"
# below. push_screen hands that
# screen to the user for one thing they do there themselves: their own mouse
# and keys reach it from the app's page (see "push_screen" below).
#
# No tool rests when its work is done, on both screens: it answers, and the
# next one starts, as on the Mac. An element is asked itself where it is and
# what is in it (see "The live look" below).

import logging
import os
import select
import socket
import struct
import threading
import time
from collections import deque

from ..tree.element import (enable_screen_reader_flag, _get_fast, _bus_path_of,
                            get_screen, Gio, GLib, Rect, TYPE_MAP, CLIP_ROLES,
                            BROWSER_DOCUMENT_ROLES, _ATSPI_COORD, _COORD_SCREEN)
from .tool.mouse_keyboard import (get_input, keysym_for, PortalInputError,
                                  BTN_LEFT, BTN_RIGHT, BUTTON_HOLD, CLICK_GAP,
                                  KEY_HOLD, PASTE_TIMEOUT, CLIPBOARD_MIMES)

logger = logging.getLogger(__name__)

# Wheel notches per scroll action. One notch scrolls ~3 lines in GTK and a
# few dozen pixels in Chromium — five is a modest, visible nudge, the same
# intent as the macOS scanner's 3x5 line events.
SCROLL_NOTCHES = 5

# A drag (ground_drag), on the person's screen and on the Agent screen alike:
# the left button goes down at the first point and rests, the pointer goes to
# the second point in even moves, and rests there before the button comes up.
# The first rest lets the app under the press take it before anything moves.
# The last one lets what is dragged be dropped: in a drag and drop the target
# answers for each point whether it takes the drop, and a button that comes up
# before the answer for the last point drops nothing.
DRAG_MOVES = 20          # the moves between the press and the release
DRAG_HOLD = 0.1          # seconds the button is down before the first move
DRAG_TRAVEL = 0.35       # seconds the moves take in all: as long as the agent's mouse of the live views takes
DRAG_DROP_REST = 0.15    # seconds at the second point before the button comes up


def _drag_points(x1, y1, x2, y2):
    """The points a drag's moves go to, in order: DRAG_MOVES of them, evenly
    spread from the first point to the second, the last one the second point
    itself."""
    return [(round(x1 + (x2 - x1) * move / DRAG_MOVES), round(y1 + (y2 - y1) * move / DRAG_MOVES))
            for move in range(1, DRAG_MOVES + 1)]

# AT-SPI action names that mean "activate this control", in preference
# order. GTK publishes "click" / "press" / "activate"; Gecko "jump" on links
# and "click" elsewhere; Chromium answers GetName(i) with "doDefault".
_ACTIVATE_ACTIONS = ("click", "press", "activate", "dodefault", "jump",
                     "clickancestor")

_A11Y_ACTION_IFACE = "org.a11y.atspi.Action"

# Below this many characters a value is typed, from there on it is pasted: a
# paste is in the field after 7 to 66 ms at any length, up to 4,200 characters
# measured, and typed keys are 1 ms a character plus the app's own time for
# each. A short value goes by keys: a field that looks at each key (a code
# box, a list that filters) gets them.
KEYSTROKE_FASTER_BELOW = 12

# Terminals: a value is typed there key by key, never pasted: ctrl+v is no
# paste in them.
SLOW_TYPING_APPS = [
    "terminal",
    "ptyxis",
    "konsole",
    "xterm",
    "alacritty",
    "kitty",
    "tilix",
]


# ----------------------------------------------------------------------
# The live look: what an element tells of itself right now
# ----------------------------------------------------------------------
# No tool rests for a fixed time after its work. What it works on is asked
# instead, over the accessibility bus the scan reads: where an element is now,
# what takes a press at its place, which field has the cursor, what text is in
# it. One question takes about 1 ms. An app tells where the cursor went 1 to
# 8 ms after a click, that an element moved or was covered after 10 to 45 ms,
# and that text is in after 7 to 80 ms (measured in GTK 3, GTK 4 and Electron
# windows on the Agent screen). An element is named here by its address: its
# app's name on the bus and its path.

_A11Y = "org.a11y.atspi."
_A11Y_FOCUSED, _A11Y_EDITABLE, _A11Y_READ_ONLY = 1 << 12, 1 << 7, 1 << 43
_A11Y_MODAL, _A11Y_SHOWING, _A11Y_EXPANDED = 1 << 16, 1 << 25, 1 << 10
_A11Y_GONE = 1 << 6      # Firefox goes on saying of a part that it closed that it is on show, and this
_A11Y_LINES = 1 << 17    # a text of several lines
_A11Y_CONTROLS = 3       # the relation of a field to what it opens
_A11Y_OPENS, _A11Y_POPUP = 1 << 9 | 1 << 37, 1 << 42     # a field that can open something: expandable, suggestions; a popup
_A11Y_TAKE_KEYS = ("terminal", "table cell")     # typed into, though they say they are no text field
_CURSOR_STAYS = 0.03     # seconds a field has the cursor before text goes in: a page can hand it on at once
_CURSOR_OPENS = 0.2      # seconds what a click opens gets to take the cursor (a list, a calendar with a field of its own)
_TEXT_QUIET = 0.3        # seconds without a change: a field that shows the text in its own way has it
_TEXT_LONG = 20000       # characters: of a longer text only the length is asked
_LIST_NEAR = 15          # pixels at most between a text field and the list that the browser opened for it
_SMALL = 100             # pixels high at most: a row, a label or a button, not a page or a window, which hold what covers it too
_FOLLOWED = ("Button", "PushButton", "ToggleButton", "CheckBox", "RadioButton")      # a held button goes with these: no app drags them
_ON_RELEASE = _FOLLOWED + ("Link",)      # these do what they are for when the button is let go on them
_APP_WORKS = 3.0         # seconds at most that an app at work is waited for: the tool before is not all in yet then
_a11y_hangs = {}         # apps that did not answer for that long: their name on the bus -> until when they are not asked
_a11y_late = 0.0         # when an app last answered late (after 0.1 s): it was at work until then
_a11y_stop = None        # the run's Stop: no app is waited for after it


def _ask(ref, interface, method, args=None, patience=_APP_WORKS):
    """What the app of the element `ref` answers to one question about it,
    None when it has no answer. An app at work answers when it is done: it is
    waited for, `patience` seconds at most. One that has not answered for
    _APP_WORKS seconds hangs, and is not asked again for a second."""
    global _a11y_late
    fast = _get_fast()
    if ref is None or not ref[0] or fast is None or _hangs(ref) or (_a11y_stop and _a11y_stop.is_set()):
        return None
    asked = time.monotonic()
    while True:
        try:
            said = fast.conn.call_sync(ref[0], ref[1], interface, method, args, None, Gio.DBusCallFlags.NONE,
                                       int(min(patience, 0.3) * 1000), None).unpack()
            if time.monotonic() - asked > 0.1:
                _a11y_late = time.monotonic()
            return said[0] if said else None
        except GLib.Error as why:
            if not why.matches(Gio.io_error_quark(), Gio.IOErrorEnum.TIMED_OUT) or (_a11y_stop and _a11y_stop.is_set()):
                return None
            if time.monotonic() - asked >= patience:
                if patience >= _APP_WORKS:
                    _a11y_hangs[ref[0]] = time.monotonic() + 1.0
                return None


def _hangs(ref):
    """Whether the app of the element does not answer at all."""
    return ref is not None and _a11y_hangs.get(ref[0], 0.0) > time.monotonic()


class _Work:
    """Whether an app is at work, as /proc tells it. A browser answers for a
    page at once, also while the page is at work on a click, with what was
    there before: each page is a process of its own. So of each process of an
    app the time is looked at that its main thread ran, or waited to run. At
    work it is 95 % of the time and more, in a page that is quiet or animated
    under 20 % (measured in Electron). One look takes 0.1 ms."""

    def __init__(self):
        self.pids = {}                   # an app's name on the bus -> (when they were looked up, its processes)
        self.ran = {}                    # a process -> [(when, seconds it ran by then)], the first about 0.05 s old
        self.always = set()              # those at work all the time: no tool waits for them

    def _processes(self, app):
        when, found = self.pids.get(app, (0.0, []))
        if time.monotonic() - when < 0.2:
            return found
        try:
            todo, found = [_get_fast().conn.call_sync(
                "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID",
                GLib.Variant("(s)", (app,)), None, Gio.DBusCallFlags.NONE, 1000, None).unpack()[0]], []
        except (GLib.Error, AttributeError):
            todo, found = [], []         # it has closed, or there is no accessibility bus
        while todo:
            pid = todo.pop()
            found.append(pid)
            try:
                for thread in os.listdir(f"/proc/{pid}/task"):
                    with open(f"/proc/{pid}/task/{thread}/children") as f:
                        todo += map(int, f.read().split())
            except OSError:
                continue
        self.pids[app] = (time.monotonic(), found)
        return found

    def look(self, apps, anew=False):
        """True when a process of one of the `apps` was at work for the last
        0.05 s. `anew`, before a step: only what they did since the step
        before is looked at. One that was at work for 80 % of that time or
        more is so all the time (a heavy game), and no sign of anything."""
        busy = False
        for pid in {pid for app in apps for pid in self._processes(app)}:
            try:
                with open(f"/proc/{pid}/schedstat") as f:
                    ran, waited = map(int, f.read().split()[:2])
            except (OSError, ValueError):
                continue
            now = time.monotonic()
            looks = self.ran.setdefault(pid, [])
            looks.append((now, (ran + waited) / 1e9))
            if anew:
                then, had = looks[0]
                if now - then > 0.5:
                    (self.always.add if looks[-1][1] - had > 0.8 * (now - then) else self.always.discard)(pid)
                del looks[:-1]
            while len(looks) > 2 and now - looks[1][0] >= 0.05:
                del looks[0]
            then, had = looks[0]
            busy = busy or 0.05 <= now - then < 0.5 and looks[-1][1] - had > 0.9 * (now - then) and pid not in self.always
        return busy


def _property(ref, interface, name, patience=_APP_WORKS):
    return _ask(ref, "org.freedesktop.DBus.Properties", "Get", GLib.Variant("(ss)", (_A11Y + interface, name)), patience)


def _ref_of(element_info):
    """The address of an element of the scan, None for one that has none."""
    ref = element_info.get("acc_element")
    if ref is not None and not isinstance(ref, tuple):
        try:
            ref = _bus_path_of(ref)
        except Exception:
            return None
    return ref if ref and ref[0] and ref[1] else None


def _on_show(ref):
    """Whether a window or a part of one is on show now."""
    return _states_of(ref) & (_A11Y_SHOWING | _A11Y_GONE) == _A11Y_SHOWING


def _is_gtk4(ref):
    """Whether the element is a GTK 4 app's (its paths are its own). It says
    of every field that it has a popup, its right click menu, and it goes on
    naming parts that are hidden or scrolled out as what is at a point."""
    return not ref[1].startswith("/org/a11y/")


def _box_of(ref, patience=_APP_WORKS):
    """The box of an element now, in its app's own numbers: x, y, width and
    height. None when it has none."""
    box = _ask(ref, _A11Y + "Component", "GetExtents", _COORD_SCREEN, patience)
    return box if box and box[2] > 0 and box[3] > 0 else None


def _holds(box, x, y):
    """Whether the point (x, y) is in the box, both in the app's numbers."""
    return box is not None and box[0] <= x < box[0] + box[2] and box[1] <= y < box[1] + box[3]


def _states_of(ref, patience=_APP_WORKS):
    said = _ask(ref, _A11Y + "Accessible", "GetState", None, patience)
    return said[0] | said[1] << 32 if said else 0


def _text_in(ref, depth=0, patience=_APP_WORKS):
    """The text in a field now, None when it tells none; the length alone of
    one longer than _TEXT_LONG. A chat box keeps each paragraph as an element
    of its own, one sign (U+FFFC) in its own text: theirs is taken for it."""
    length = _property(ref, "Text", "CharacterCount", patience)
    if length is None or length > _TEXT_LONG:
        return length
    text = _ask(ref, _A11Y + "Text", "GetText", GLib.Variant("(ii)", (0, -1)), patience)
    if not text or "\ufffc" not in text or depth > 4:
        return text
    whole, at = "", 0
    for child in (_ask(ref, _A11Y + "Accessible", "GetChildren", None, patience) or ())[:100]:
        part = _text_in(tuple(child), depth + 1, patience)
        part = part if isinstance(part, str) else ""
        if part and text.startswith(part, at):
            whole, at = whole + part, at + len(part)     # a piece of its own text
            continue
        sign = text.find("\ufffc", at)
        if sign < 0:
            break
        whole, at = whole + text[at:sign] + part + "\n", sign + 1
    return whole + text[at:]


class _Writing:
    """A text on its way into a field, as the field tells it. `field` is None
    when it is not known where the text goes: nothing is asked or waited for
    then. `whole`: nothing else is to be in the field (input), else the text
    comes to what is in it (typewrite)."""

    def __init__(self, field, text, whole=False):
        self.field, self.text, self.whole = field, text, whole
        self.before = self.last = _text_in(field) if field else None
        self.changed = time.monotonic()                  # when the field was last seen to change

    def landed(self):
        """shown(), for a paste on its way: the app is not waited for, since
        it can be waiting itself, for an answer about the clipboard."""
        return self.shown(0.3)

    def shown(self, patience=_APP_WORKS):
        """True once the field shows the text. Only its letters and digits
        count, when it has some, and no capitals: a field writes a phone
        number or a name its own way. A password field shows a dot for each
        character."""
        if self.before is None:
            return False
        now, had = _text_in(self.field, 0, patience), self.before
        if now != self.last:
            self.last, self.changed = now, time.monotonic()
        if now is None:
            return False
        if isinstance(now, int) or isinstance(had, int):                 # a very long text: its length alone
            now, had = (said if isinstance(said, int) else len(said) for said in (now, had))
            return now >= len(self.text) + (0 if self.whole else had)

        letters = any(map(str.isalnum, self.text))

        def plain(text):
            return "".join(sign for sign in text.casefold() if (sign.isalnum() if letters else not sign.isspace()))

        def dots(text):
            return len(text) if all(sign in "\u2022\u25cf\u2219*" for sign in text) else None

        wanted, shown = plain(self.text), plain(now)
        if self.whole:
            return shown == wanted or bool(now) and dots(now) == len(self.text)
        return (not wanted or shown.count(wanted) > plain(had).count(wanted)
                or bool(now) and dots(had) is not None and dots(now) == dots(had) + len(self.text))

    def wait(self, pasted, stop, at_work):
        """Holds until the field shows the text. One that never does (an
        address becomes a chip, a drawn page keeps its text to itself) has it
        once it has not changed for _TEXT_QUIET seconds; half of that for
        typed keys, which the app takes in their order, whatever comes next.
        The time the app is at work (`at_work()`) does not count, _APP_WORKS
        seconds at most."""
        late = time.monotonic() + _APP_WORKS
        while self.before is not None and not self.shown():
            now = time.monotonic()
            if stop is not None and stop.is_set():
                break
            if now < late and at_work():
                self.changed = now
            elif now - self.changed > (_TEXT_QUIET if pasted else _TEXT_QUIET / 2):
                break
            time.sleep(0.005)


class _CursorWatch:
    """Which element got the focus last in each app: every app says so on the
    accessibility bus once somebody listens for it. One thread listens, and
    sleeps until an app says something."""

    def __init__(self, conn):
        self.conn = conn
        self.said = {}                   # an app's name on the bus -> (when it said so, the element's path)
        ready = threading.Event()
        threading.Thread(target=self._listen, args=(ready,), daemon=True).start()
        ready.wait(1.0)

    def _listen(self, ready):
        context = GLib.MainContext()
        context.push_thread_default()
        self.conn.signal_subscribe(None, _A11Y + "Event.Object", "StateChanged", None, "focused",
                                   Gio.DBusSignalFlags.NONE, self._hear)
        _ask((_A11Y + "Registry", "/org/a11y/atspi/registry"), _A11Y + "Registry", "RegisterEvent",
             GLib.Variant("(s)", ("object:state-changed:focused",)), 1.0)
        ready.set()
        while True:
            context.iteration(True)

    def _hear(self, _conn, app, path, _interface, _signal, said):
        if said.get_child_value(1).get_int32():          # 1: it got the focus, 0: it lost it
            self.said[app] = (time.monotonic(), path)


_cursor_watch = None


def _focus_said():
    """What each app said last has its focus (_CursorWatch.said). The watch is
    made when this is first asked, one for the process."""
    global _cursor_watch
    fast = _get_fast()
    if fast is None:
        return {}
    if _cursor_watch is None or _cursor_watch.conn is not fast.conn:
        _cursor_watch = _CursorWatch(fast.conn)
    return _cursor_watch.said


# ----------------------------------------------------------------------
# Agent screen: the agent's own pointer and keyboard there
# ----------------------------------------------------------------------
# In an Agent screen run the agent works on a screen of its own
# (agent_screen/linux/service.py): an X server (Xvfb) with a pointer, a
# keyboard and a clipboard of its own. A click there is a real press of that
# pointer's button, a scroll real notches of its wheel, and typed text real
# presses of that keyboard's keys, made through X's own test input (the XTEST
# extension): an app gets what it gets from a person's hand. The person's
# pointer, keyboard and clipboard are another server's, reached only through
# the portal (get_input), and nothing here can touch them.
#
# No window manager runs on the Agent screen, so nobody gives a window the
# keyboard when it is clicked, or when it opens in front of the others. The
# click does (give_keyboard), as a window manager would: the keys after a
# click go where the click went, also when another window had taken the
# keyboard for itself. And a hotkey and a typewrite first do what a window
# manager would have done since (keyboard_to_front): a window that has opened
# in front since the keyboard was last given gets it, so a dialog that has
# just opened gets the Enter meant for it, not the window under it that was
# clicked last.
#
# X's requests are written by hand, as agent_screen/linux/Linux_CUA.rs writes
# its own: the few used here need no X library.

_AGENT_SCREEN_X_WAIT = 10.0          # seconds the Agent screen gets to answer a request
_AGENT_SCREEN_NEW_KEY_REST = 0.1     # seconds the apps get to hear that a key makes a new character, before it is pressed
_AGENT_SCREEN_KEYBOARD_REST = 0.05   # hotkey, typewrite: seconds a window just given the keyboard gets to hear of it
_AGENT_SCREEN_LOST = "the Agent screen was lost to the agent's mouse and keyboard"
# The app windows that were on show on the Agent screen when the keyboard was
# last given there, by a click or for a hotkey or a typewrite: one that is in
# front and not among them has opened since (keyboard_to_front).
_agent_screen_seen = frozenset()

# X's requests used there, by their numbers in its protocol, and XTEST's own
# for one event of the pointer or the keyboard (XTestFakeInput).
_X_CREATE_WINDOW, _X_GET_WINDOW_ATTRIBUTES, _X_DESTROY_WINDOW = 1, 3, 4
_X_QUERY_TREE, _X_INTERN_ATOM, _X_CHANGE_PROPERTY = 15, 16, 18
_X_SET_SELECTION_OWNER, _X_GET_SELECTION_OWNER, _X_SEND_EVENT = 22, 23, 25
_X_QUERY_POINTER, _X_SET_INPUT_FOCUS, _X_GET_INPUT_FOCUS = 38, 42, 43
_X_QUERY_EXTENSION, _X_CHANGE_KEYBOARD_MAPPING, _X_GET_KEYBOARD_MAPPING = 98, 100, 101
_XTEST_FAKE_INPUT = 2
# The events XTEST makes, and the clipboard's.
_X_KEY_PRESS, _X_KEY_RELEASE, _X_BUTTON_PRESS, _X_BUTTON_RELEASE, _X_MOTION = 2, 3, 4, 5, 6
_X_SELECTION_CLEAR, _X_SELECTION_REQUEST, _X_SELECTION_NOTIFY = 29, 30, 31
_X_GENERIC_EVENT = 35                # the one event that is longer than 32 bytes
_X_LEFT_BUTTON, _X_RIGHT_BUTTON = 1, 3
# The wheel is four more buttons to X: one press and release of one is one notch.
_X_WHEEL_UP, _X_WHEEL_DOWN, _X_WHEEL_LEFT, _X_WHEEL_RIGHT = 4, 5, 6, 7
_X_ATOM = 4                          # X's own number for the type of a list of names
_X_UNICODE = 0x01000000              # a character X has no older number for is this plus its Unicode number


class _XRefused(RuntimeError):
    """X answered a request with an error (a window that closed in between)."""


def _x_request(code, detail=0, body=b""):
    """One request of X's protocol, its numbers low byte first: its number,
    one byte of its own, its length in 4-byte words, and its body, filled up
    to a whole word."""
    body += b"\0" * (-len(body) % 4)
    return struct.pack("<BBH", code, detail, 1 + len(body) // 4) + body


def _x_keysym(character):
    """What a character is to X's keyboard (its keysym): a line end is the
    Return key and a tab the Tab key, so the app does with them what it does
    with a real press. None for another control character: a keyboard makes
    one only with Ctrl."""
    number = ord(character)
    if character == "\n":
        return keysym_for("enter")
    if character == "\t":
        return keysym_for("tab")
    if 0x20 <= number <= 0x7e or 0xa0 <= number <= 0xff:
        return number
    if number <= 0x9f:
        return None
    return _X_UNICODE + number


class _AgentScreenInput:
    """The Agent screen's own pointer and keyboard, by the names PortalInput
    has for the person's (click, scroll, chord, type_text, paste_text): one
    connection to its X server, open for one action (`with` closes it).
    RuntimeError, in words, when the Agent screen does not do it."""

    def __init__(self):
        from ...agent_screen.linux.service import agent_screen
        # What a program needs to open on the Agent screen: its display and
        # the file that holds its key (`write_key` in Linux_CUA.rs: one entry
        # of X's authority format, the key's kind and the key its last two fields).
        environment = agent_screen().environment()
        try:
            with open(environment["XAUTHORITY"], "rb") as f:
                entry = f.read()
            fields, at = [], 2
            for _ in range(4):
                length = int.from_bytes(entry[at:at + 2], "big")
                fields.append(entry[at + 2:at + 2 + length])
                at += 2 + length
            kind, key = fields[2], fields[3]
            number = int(environment["DISPLAY"].lstrip(":"))
            self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        except (OSError, ValueError, IndexError) as why:
            raise RuntimeError(f"{_AGENT_SCREEN_LOST}: {why}") from None
        self.sent = 0                    # how many requests went out: X numbers its answers by them
        self.events = deque()            # events that came while an answer was waited for
        try:
            self.sock.settimeout(_AGENT_SCREEN_X_WAIT)
            try:
                self.sock.connect(f"/tmp/.X11-unix/X{number}")
            except OSError as why:
                raise RuntimeError(f"{_AGENT_SCREEN_LOST}: {why}") from None
            # Hello: numbers low byte first ('l'), protocol 11.0, and the key.
            self._write(struct.pack("<BxHHHH2x", ord("l"), 11, 0, len(kind), len(key))
                        + kind + b"\0" * (-len(kind) % 4) + key + b"\0" * (-len(key) % 4))
            head = self._read(8)
            said = self._read(struct.unpack_from("<H", head, 6)[0] * 4)
            if head[0] != 1:
                raise RuntimeError("the Agent screen did not let the agent's mouse and keyboard in: "
                                   + said[:head[1]].decode(errors="replace").strip())
            # What it said of itself. The root window, the one under all others,
            # is the first of its first screen, after its name and its picture formats.
            vendor = struct.unpack_from("<H", said, 16)[0]
            self.root = struct.unpack_from("<I", said, 32 + vendor + (-vendor % 4) + said[21] * 8)[0]
            # The ids this connection gives what it makes: `base` with some of `mask`'s bits.
            self.base, self.mask = struct.unpack_from("<II", said, 4)
            self.longest = struct.unpack_from("<H", said, 18)[0] * 4     # the longest request it takes, in bytes
            self.first_key, self.last_key = said[26], said[27]          # its keys are numbered from, to
            found = self._ask(_x_request(_X_QUERY_EXTENSION, 0, struct.pack("<H2x", 5) + b"XTEST"))
            if found[8] != 1:
                raise RuntimeError("the Agent screen's X server has no test input (XTEST): "
                                   "nothing can be clicked or typed there")
            self.xtest = found[9]        # XTEST's number among its requests
            self._read_keys()
        except BaseException:
            self.sock.close()
            raise

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.sock.close()

    # -- the connection

    def _write(self, data):
        try:
            self.sock.sendall(data)
        except OSError as why:
            raise RuntimeError(f"{_AGENT_SCREEN_LOST}: {why}") from None

    def _read(self, size):
        data = b""
        try:
            while len(data) < size:
                more = self.sock.recv(size - len(data))
                if not more:
                    raise OSError("it closed the connection")
                data += more
        except OSError as why:
            raise RuntimeError(f"{_AGENT_SCREEN_LOST}: {why}") from None
        return data

    def _send(self, request):
        """Sends one request. Gives the number X answers it by."""
        self._write(request)
        self.sent = (self.sent + 1) & 0xFFFF
        return self.sent

    def _next(self, until):
        """The next thing X sends, whole, when it comes before `until`: an
        answer, an error or an event. None when nothing came."""
        try:
            if not select.select([self.sock], [], [], max(0.0, until - time.monotonic()))[0]:
                return None
        except OSError as why:
            raise RuntimeError(f"{_AGENT_SCREEN_LOST}: {why}") from None
        packet = self._read(32)
        if packet[0] == 1 or packet[0] & 0x7f == _X_GENERIC_EVENT:
            packet += self._read(struct.unpack_from("<I", packet, 4)[0] * 4)
        return packet

    def _ask(self, request):
        """Sends one request and gives its answer. Events that come before it
        are kept for _event; an error of an earlier request, which needed no
        answer, is passed over (a window that closed in between). _XRefused
        when X answers this one with an error."""
        asked = self._send(request)
        until = time.monotonic() + _AGENT_SCREEN_X_WAIT
        while True:
            packet = self._next(until)
            if packet is None:
                raise RuntimeError("the Agent screen did not answer the agent's mouse and keyboard")
            if packet[0] > 1:
                self.events.append(packet[:32])
            elif struct.unpack_from("<H", packet, 2)[0] == asked:
                if packet[0] == 1:
                    return packet
                raise _XRefused(f"the Agent screen refused the agent's mouse and keyboard: "
                                f"X's error {packet[1]} on request {packet[10]}")

    def _event(self, until):
        """The next event, when one comes before `until`, else None."""
        if self.events:
            return self.events.popleft()
        while True:
            packet = self._next(until)
            if packet is None or packet[0] > 1:
                return packet[:32] if packet else None

    def settle(self):
        """Waits until X has done every request sent so far."""
        self._ask(_x_request(_X_GET_INPUT_FOCUS))

    def _atom(self, name):
        """The number X knows a name by (an atom)."""
        name = name.encode()
        return struct.unpack_from("<I", self._ask(_x_request(_X_INTERN_ATOM, 0, struct.pack("<H2x", len(name)) + name)), 8)[0]

    def _fake(self, kind, which, x=0, y=0):
        """One event of the Agent screen's own pointer or keyboard, made as if
        it came from them (XTEST): a key or a button going down or up
        (`which`), or the pointer going to x, y."""
        def place(at):
            return max(0, min(32767, int(at)))
        # The event's kind and which one, no wait before it, the root window, and the point.
        self._send(_x_request(self.xtest, _XTEST_FAKE_INPUT, struct.pack(
            "<BB2xII8xhh8x", kind, which, 0, self.root if kind == _X_MOTION else 0, place(x), place(y))))

    # -- the keyboard's window

    def _state_of(self, window):
        """What X says of a window (GetWindowAttributes), None when it closed in between."""
        try:
            return self._ask(_x_request(_X_GET_WINDOW_ATTRIBUTES, 0, struct.pack("<I", window)))
        except _XRefused:
            return None

    def _app_windows(self):
        """The apps' windows on show on the Agent screen, bottom one first, as
        the scan lists them (`list_windows` in Linux_CUA.rs): the root's own
        that are on show and drawn, without the menus and tips of an app
        (X's override-redirect)."""
        tree = self._ask(_x_request(_X_QUERY_TREE, 0, struct.pack("<I", self.root)))
        found = []
        for window in struct.unpack_from(f"<{struct.unpack_from('<H', tree, 16)[0]}I", tree, 32):
            state = self._state_of(window)
            # On show (2), drawn (class 1, not 2: input only), and no menu or tip.
            if state is not None and state[26] == 2 and state[12] == 1 and state[27] == 0:
                found.append(window)
        return found

    def _keyboard_holder(self, among):
        """The one of `among` (windows of the root's own) that has the
        keyboard, itself or by a window inside it. None when none of them
        has: nobody does, or the window under the pointer does (as at the
        start)."""
        holder = struct.unpack_from("<I", self._ask(_x_request(_X_GET_INPUT_FOCUS)), 8)[0]
        for _ in range(32):
            if holder in among:
                return holder
            # Nobody (0), the window under the pointer (1), or the root: nothing is above.
            if holder <= 1 or holder == self.root:
                return None
            try:
                holder = struct.unpack_from("<I", self._ask(_x_request(_X_QUERY_TREE, 0, struct.pack("<I", holder))), 12)[0]
            except _XRefused:
                return None
        return None

    def give_keyboard(self, window):
        """Gives the window `window` (one of the root's own) the keyboard, as
        a window manager gives it to the window clicked: none runs on the
        Agent screen. Left as they are: a menu or a tip (X's
        override-redirect), whose app keeps the keyboard for it, and a window
        that has the keyboard already, itself or by a window inside it. When
        the window closes, the keyboard goes to the window under the pointer,
        as at the start. True when the keyboard was given: the window did not
        have it."""
        state = self._state_of(window)
        if state is None or state[27] == 1 or state[26] != 2:
            return False                 # it closed in between, a menu or tip, or not on show
        if self._keyboard_holder((window,)) == window:
            return False
        # 1: back to the window under the pointer when this one goes. 0: now.
        self._send(_x_request(_X_SET_INPUT_FOCUS, 1, struct.pack("<II", window, 0)))
        return True

    def keyboard_to_front(self):
        """Before a hotkey's keys or a typewrite's text go out: what a window
        manager would have done with the keyboard since it was last given.
        The window in front (the top one of the apps' windows) gets it when
        no window has it, and when it has opened since: a dialog over the
        window that was clicked. Else the keyboard stays where the last click
        put it, also under a window that was in front already then. A window
        that gets it now has a moment to hear of it. False when no app has a
        window open there."""
        global _agent_screen_seen
        windows = self._app_windows()
        if not windows:
            return False
        front, holder = windows[-1], self._keyboard_holder(windows)
        if holder is None or (front != holder and front not in _agent_screen_seen):
            if self.give_keyboard(front):
                self.settle()
                time.sleep(_AGENT_SCREEN_KEYBOARD_REST)
        _agent_screen_seen = frozenset(windows)
        return True

    # -- the pointer

    def click(self, x, y, button=_X_LEFT_BUTTON, count=1, rest=None, let_go=None):
        """Move to (x, y) of the Agent screen, in its pixels, as the scan's
        boxes are, and click `count` times (2 = double, 3 = triple), at the
        paces PortalInput.click has. The window there gets the keyboard
        (give_keyboard). For a click on an element, `rest(x, y)` is the rest
        before the press, and gives the point to go to when the element is
        there by now (_rest_there), and `let_go(x, y)` holds the press and
        gives the point to let go at when that is another one (_let_go)."""
        self._fake(_X_MOTION, 0, x, y)
        # The window there, of the root's own: the top one at the point. None over the wallpaper.
        window = struct.unpack_from("<I", self._ask(_x_request(_X_QUERY_POINTER, 0, struct.pack("<I", self.root))), 12)[0]
        if window:
            self.give_keyboard(window)
        global _agent_screen_seen
        _agent_screen_seen = frozenset(self._app_windows())      # what was on show when the click chose its window
        while to := (rest(x, y) if rest else time.sleep(0.05)):
            x, y = to
            self._fake(_X_MOTION, 0, x, y)
        for i in range(max(1, count)):
            self._fake(_X_BUTTON_PRESS, button)
            try:
                to = let_go(x, y) if let_go else time.sleep(BUTTON_HOLD)
                if to:
                    self._fake(_X_MOTION, 0, *to)
            finally:
                self._fake(_X_BUTTON_RELEASE, button)
            if i + 1 < count:
                time.sleep(CLICK_GAP)
        self.settle()

    def drag(self, x1, y1, x2, y2, along=None):
        """Hold the left button down at (x1, y1) of the Agent screen, in its
        pixels, move to (x2, y2) and let go there, at a drag's paces
        (DRAG_HOLD and the others). The window at the first point gets the
        keyboard, as for a click. `along()` is called once the button is
        down: it sends the agent's mouse of the live views on to the second
        point and gives the seconds that takes, and the moves are spread over
        them. Once the button is down its release always follows, after a
        failure too."""
        self._fake(_X_MOTION, 0, x1, y1)
        window = struct.unpack_from("<I", self._ask(_x_request(_X_QUERY_POINTER, 0, struct.pack("<I", self.root))), 12)[0]
        if window:
            self.give_keyboard(window)
        global _agent_screen_seen
        _agent_screen_seen = frozenset(self._app_windows())      # what was on show when the press chose its window
        time.sleep(0.05)
        self._fake(_X_BUTTON_PRESS, _X_LEFT_BUTTON)
        try:
            time.sleep(DRAG_HOLD)
            seconds = along() if along else DRAG_TRAVEL
            for x, y in _drag_points(x1, y1, x2, y2):
                time.sleep(seconds / DRAG_MOVES)
                self._fake(_X_MOTION, 0, x, y)
            time.sleep(DRAG_DROP_REST)
        finally:
            # A press alone leaves the button held down. X is waited for here:
            # after a failure the connection ends at once, and a request X
            # has not done by then is lost.
            self._fake(_X_BUTTON_RELEASE, _X_LEFT_BUTTON)
            self.settle()

    def point(self, x, y):
        """Only move to (x, y) of the Agent screen, in its pixels."""
        self._fake(_X_MOTION, 0, x, y)
        self.settle()

    def scroll(self, x, y, notches, horizontal=False):
        """Move to (x, y) of the Agent screen, in its pixels, and turn the
        wheel there: `notches` notches down or right, up or left when the
        number is negative, at the paces PortalInput.scroll has. The window
        under the pointer gets them. No window gets the keyboard for it: it
        stays where it is."""
        self._fake(_X_MOTION, 0, x, y)
        time.sleep(0.05)
        if horizontal:
            button = _X_WHEEL_RIGHT if notches > 0 else _X_WHEEL_LEFT
        else:
            button = _X_WHEEL_DOWN if notches > 0 else _X_WHEEL_UP
        for _ in range(abs(int(notches))):
            self._fake(_X_BUTTON_PRESS, button)
            self._fake(_X_BUTTON_RELEASE, button)
            time.sleep(0.03)
        self.settle()

    # -- the keyboard

    def _read_keys(self):
        """What each key makes (keysyms): `levels` a key (plain, with Shift,
        and more), from key `first_key` on. 0: nothing."""
        count = self.last_key - self.first_key + 1
        said = self._ask(_x_request(_X_GET_KEYBOARD_MAPPING, 0, struct.pack("<BB2x", self.first_key, count)))
        self.levels = said[1]
        makes = struct.unpack_from(f"<{count * self.levels}I", said, 32)
        self.keys = [makes[at * self.levels:(at + 1) * self.levels] for at in range(count)]

    def _key(self, keysym):
        """(the key that makes `keysym`, whether Shift is held for it): the
        first key that makes it plain, else the first that makes it with
        Shift. None for no key."""
        for level in range(min(self.levels, 2)):
            for at, makes in enumerate(self.keys):
                if makes[level] == keysym:
                    return self.first_key + at, level == 1
        return None

    def _give_keys(self, coming, typed=0):
        """Gives the keysyms of `coming` that have no key a key each, as many
        as there are keys for: a key that makes nothing is told to make the
        character, plain and with Shift, and keeps it, so the next text finds
        it there. When no key makes nothing any more, the keys given before
        are given again. The apps hear of it from X, and get a moment for it,
        and 5 ms for each of the `typed` characters that went out just before."""
        def given(makes):
            # A key given before: it makes one character no keyboard here has a key of its own for, and nothing else.
            return ((0xa0 <= makes[0] <= 0xff or _X_UNICODE <= makes[0] <= _X_UNICODE + 0x10ffff)
                    and all(other in (makes[0], 0) for other in makes))
        free = [at for at, makes in enumerate(self.keys) if not any(makes)]
        if not free:
            free = [at for at, makes in enumerate(self.keys) if given(makes)]
            time.sleep(_AGENT_SCREEN_NEW_KEY_REST + typed * 0.005)       # what was typed with them is read first
        if not free:
            raise RuntimeError("the Agent screen's keyboard has no key left for a character it has no key for")
        wanted = []
        for keysym in coming:
            if len(wanted) < len(free) and keysym not in wanted and self._key(keysym) is None:
                wanted.append(keysym)
        for at, keysym in zip(free, wanted):
            # One key, two characters of it: the same plain and with Shift.
            self._send(_x_request(_X_CHANGE_KEYBOARD_MAPPING, 1, struct.pack("<BB2xII", self.first_key + at, 2, keysym, keysym)))
        self._read_keys()                                # as X has it now
        time.sleep(_AGENT_SCREEN_NEW_KEY_REST)

    def chord(self, modifiers, keysym, at_once=False):
        """Hold `modifiers` (keysyms), tap `keysym`, release in reverse, at
        the paces PortalInput.chord has; `at_once` without a rest between, for
        a field that takes them in their order (what the typing tools press).
        Shift is held too when the key makes
        `keysym` only with Shift, and a key the keyboard does not have gets
        one (_give_keys). A held key goes down once, also when it is named
        twice or Shift is held already ("ctrl+shift+plus"), and the key
        tapped is not held too. No key goes down when a held one has no key."""
        if self._key(keysym) is None:
            self._give_keys([keysym])
        found = self._key(keysym)
        if found is None:
            raise RuntimeError(f"the Agent screen's keyboard has no key for {keysym:#x}")
        key, shift = found
        down = []
        for held in list(modifiers) + ([keysym_for("shift")] if shift else []):
            found = self._key(held)
            if found is None:
                raise RuntimeError(f"the Agent screen's keyboard has no key for {held:#x}")
            if found[0] != key and found[0] not in down:
                down.append(found[0])
        rest = 0.02 if modifiers and not at_once else 0.0
        for held in down:
            self._fake(_X_KEY_PRESS, held)
            time.sleep(rest)
        self._fake(_X_KEY_PRESS, key)
        time.sleep(0.0 if at_once else KEY_HOLD)
        self._fake(_X_KEY_RELEASE, key)
        for held in reversed(down):
            time.sleep(rest)
            self._fake(_X_KEY_RELEASE, held)
        self.settle()

    def type_text(self, text, stop=None):
        """One key press a character, one right after the other: X keeps them
        in their order, and the app takes them at its own pace. Nothing of
        450 letters was lost in GTK 3, GTK 4 and Electron, in a field busy
        for 4 ms a letter either. Shift is held over the characters that need
        it. A character the keyboard has no key for gets one first
        (_give_keys). False when `stop` (a threading.Event) fired part-way."""
        keysyms = [keysym for keysym in map(_x_keysym, text) if keysym]
        shift, held = self._key(keysym_for("shift")), False
        try:
            for at, keysym in enumerate(keysyms):
                if at % 50 == 0:
                    self.settle()        # no more than 50 are on their way when a Stop comes
                    if stop is not None and stop.is_set():
                        return False
                if self._key(keysym) is None:
                    self._give_keys(keysyms[at:], at)
                key, shifted = self._key(keysym) or (None, False)
                if key is None:
                    raise RuntimeError(f"the Agent screen's keyboard has no key for {keysym:#x}")
                if shifted != held and shift:
                    held = shifted
                    self._fake(_X_KEY_PRESS if held else _X_KEY_RELEASE, shift[0])
                self._fake(_X_KEY_PRESS, key)
                self._fake(_X_KEY_RELEASE, key)
        finally:
            if held:
                self._fake(_X_KEY_RELEASE, shift[0])
            self.settle()
        return True

    # -- the clipboard

    def paste_text(self, text, landed=None):
        """Insert `text` at the cursor verbatim, as PortalInput.paste_text
        does on the person's screen: the text is put on the Agent screen's
        own clipboard (a window of this connection that is never shown holds
        it), ctrl+v is pressed, and the app's questions for it are answered
        until it has collected the text and `landed()` says that it is in
        (_Writing.landed). The clipboard is let go again after
        it: the Agent screen's clipboard only carries the text, and the
        person's is another server's. RuntimeError when no app collected it
        in PASTE_TIMEOUT."""
        data = text.encode("utf-8")
        # One request holds the whole text. Longer than that (262 KB) it is not pasted.
        if 24 + len(data) + 3 > self.longest:
            raise RuntimeError("the text is too long for the Agent screen's clipboard")
        clipboard, targets = self._atom("CLIPBOARD"), self._atom("TARGETS")
        kinds = [self._atom(kind) for kind in CLIPBOARD_MIMES]
        # The window that holds the clipboard: one pixel outside the screen, input only (2), never on show.
        holder = self.base | (self.mask & -self.mask)
        self._send(_x_request(_X_CREATE_WINDOW, 0, struct.pack("<IIhhHHHHII", holder, self.root, -1, -1, 1, 1, 0, 2, 0, 0)))
        try:
            self._send(_x_request(_X_SET_SELECTION_OWNER, 0, struct.pack("<III", holder, clipboard, 0)))
            owner = self._ask(_x_request(_X_GET_SELECTION_OWNER, 0, struct.pack("<I", clipboard)))
            if struct.unpack_from("<I", owner, 8)[0] != holder:
                raise RuntimeError("the Agent screen's clipboard did not take the text")
            self.chord([keysym_for("ctrl")], keysym_for("v"), at_once=True)
            self._serve(text, data, clipboard, targets, kinds, landed)
        finally:
            # The window goes, and the clipboard with it, whatever came of the paste.
            try:
                self._send(_x_request(_X_DESTROY_WINDOW, 0, struct.pack("<I", holder)))
                self.settle()
            except RuntimeError:
                pass

    def _serve(self, text, data, clipboard, targets, kinds, landed):
        """Answers the questions for the clipboard's text until the app has
        collected it. An app asks first what it is offered as (TARGETS), then
        for the text as one of those; a kind it is not offered as is refused.
        Once the text is collected, `landed()` is asked every 5 ms whether it
        is in. While it says no, or without it, questions are answered a
        little longer: the app may ask for it as a second kind."""
        names = dict(zip(kinds, CLIPBOARD_MIMES))
        until, collected = time.monotonic() + PASTE_TIMEOUT, False
        while True:
            event = self._event(min(until, time.monotonic() + 0.005) if collected and landed else until)
            if event is None and collected and landed and time.monotonic() < until and not landed():
                continue
            if event is None or event[0] & 0x7f == _X_SELECTION_CLEAR:
                break                    # it is in, time is up, or another program took the clipboard
            if event[0] & 0x7f != _X_SELECTION_REQUEST:
                continue
            when, _owner, asker, selection, target, named = struct.unpack_from("<6I", event, 4)
            named = named or target      # a program of old names no property: the target's own name is taken then
            given = named
            if selection != clipboard:
                given = 0
            elif target == targets:
                self._send(self._property(asker, named, _X_ATOM, 32, struct.pack(f"<{len(kinds) + 1}I", targets, *kinds)))
            elif target in names:
                if names[target] == "STRING":
                    # Latin-1: a character it does not have is a question mark.
                    self._send(self._property(asker, named, target, 8, text.encode("latin-1", "replace")))
                elif names[target] == "TEXT":
                    # "Text, as you have it": as UTF-8.
                    self._send(self._property(asker, named, kinds[CLIPBOARD_MIMES.index("UTF8_STRING")], 8, data))
                else:
                    self._send(self._property(asker, named, target, 8, data))
                if not collected:
                    collected = True
                    # As on the person's screen (PortalInput.paste_text): the text needs a moment to land.
                    until = time.monotonic() + max(len(data), 300) / 1000.0
            else:
                given = 0                # a kind the text is not offered as
            # The answer: the property the text is in, or 0 for "refused".
            notify = struct.pack("<B3x5I8x", _X_SELECTION_NOTIFY, when, asker, selection, target, given)
            self._send(_x_request(_X_SEND_EVENT, 0, struct.pack("<II", asker, 0) + notify))
        if not collected:
            raise RuntimeError("the app in front never collected the pasted text (nothing takes a paste there?)")

    @staticmethod
    def _property(window, name, kind, bits, data):
        """The request that writes a property of a window: its type, the bits
        of one unit of it (8 or 32), and its bytes."""
        return _x_request(_X_CHANGE_PROPERTY, 0, struct.pack("<IIIB3xI", window, name, kind, bits, len(data) // (bits // 8)) + data)


def _agent_screen_click(x, y, count=1, right=False, stop=None, rest=None, let_go=None):
    """One click of left_click, right_click, input or ground_click on the
    Agent screen. The agent's mouse of the app's live views goes to the point
    and presses there too. It is only drawn, and the click does not wait for
    it, as on the Mac: it goes out at once. False when the run was stopped
    first: nothing was sent then."""
    if stop is not None and stop.is_set():
        return False
    from ...agent_screen.linux.service import agent_screen
    screen, clicked = agent_screen(), False
    screen.mouse_to(x, y)
    try:
        with _AgentScreenInput() as inp:
            inp.click(x, y, _X_RIGHT_BUTTON if right else _X_LEFT_BUTTON, count, rest, let_go)
        clicked = True
        return True
    finally:
        screen.mouse_up(clicked)


def _agent_screen_drag(x1, y1, x2, y2, stop=None):
    """One drag of ground_drag on the Agent screen. The press goes out at
    once, as a click does (_agent_screen_click), and the Agent screen's own
    pointer and the agent's mouse of the app's live views go on to the second
    point together, where the button comes up (_AgentScreenInput.drag). The
    agent's mouse comes up again after a failure too. False when the run was
    stopped first: nothing was sent then."""
    if stop is not None and stop.is_set():
        return False
    from ...agent_screen.linux.service import agent_screen
    screen, dragged = agent_screen(), False
    screen.mouse_to(x1, y1)
    try:
        with _AgentScreenInput() as inp:
            inp.drag(x1, y1, x2, y2, along=lambda: screen.mouse_drag_to(x2, y2))
        dragged = True
        return True
    finally:
        screen.mouse_up(dragged)


def _agent_screen_scroll(x, y, notches, horizontal=False, stop=None):
    """One scroll of the scroll tool on the Agent screen: the wheel of the
    Agent screen's own pointer is turned at the point, `notches` notches. The
    agent's mouse of the app's live views goes there too. It is only drawn
    and does not press, and the wheel does not wait for it, as on the Mac.
    False when the run was stopped first: nothing was sent then."""
    if stop is not None and stop.is_set():
        return False
    from ...agent_screen.linux.service import agent_screen
    agent_screen().mouse_to(x, y, press=False)
    with _AgentScreenInput() as inp:
        inp.scroll(x, y, notches, horizontal=horizontal)
    return True


# -- push_screen: the Agent screen with the user
#
# push_screen (ControllerView.push_screen, view.py) hands the Agent screen to
# the user for one thing they do there with their own hands. An app that runs
# there cannot come onto their own screen, and their own screen cannot be
# switched to it as on Windows: the two are different display servers. So the
# app's page shows them the Agent screen's film, as big as their screen
# (ui/container/screen/live_view.js screenHands), and what their mouse and
# keyboard do on that picture is done here, on the Agent screen, with its own
# pointer and keyboard: the page sends it (/api/agent_screen/hands,
# ui/service.py) and `_agent_screen_hand` takes it, while the screen is with
# them and only then. Their own pointer and keyboard are never taken: they
# work in the app's window as in any other.

_agent_screen_hands = None               # while the user has the Agent screen: their _AgentScreenHands
_agent_screen_hands_lock = threading.Lock()
# The page's mouse buttons (0 left, 1 middle, 2 right) by X's numbers.
_AGENT_SCREEN_HAND_BUTTONS = {0: _X_LEFT_BUTTON, 1: 2, 2: _X_RIGHT_BUTTON}
# The page's names for the keys that make no character (KeyboardEvent.key),
# by the names a hotkey has for them (keysym_for). F1 to F24 are read as they
# are, and a space is "space" when it is pressed with Ctrl or Alt.
_AGENT_SCREEN_HAND_KEYS = {
    "Enter": "enter", "Tab": "tab", "Backspace": "backspace", "Delete": "delete", "Escape": "escape",
    "ArrowUp": "up", "ArrowDown": "down", "ArrowLeft": "left", "ArrowRight": "right",
    "Home": "home", "End": "end", "PageUp": "pageup", "PageDown": "pagedown", "Insert": "insert",
    "ContextMenu": "menu", " ": "space",
}
_AGENT_SCREEN_HAND_HELD = ("ctrl", "shift", "alt")   # the keys the page says are held with a press
_AGENT_SCREEN_HAND_NOTCHES = 10          # the most notches one turn of their wheel is taken as
_AGENT_SCREEN_HAND_TYPED = 200           # the longest text of their keys that is typed key by key; a longer one is pasted
_AGENT_SCREEN_HAND_TEXT = 100_000        # the longest text of their clipboard that is pasted, in characters


class _NotDone(RuntimeError):
    """push_screen could not hand the Agent screen over: why, in words."""


class _AgentScreenHands:
    """The user's own mouse and keyboard on the Agent screen, while it is with
    them: one connection to its X server, open for the whole visit, and what
    they hold down there. `take` does what the page sends; `close` lets go of
    what is still held and ends the connection."""

    def __init__(self, screen):
        self.inp = _AgentScreenInput()
        self.wide, self.high = screen.screen["width"], screen.screen["height"]
        self.down = {}                   # the buttons they hold down: X's number -> the keys held with it

    def close(self):
        try:
            for button in list(self.down):
                self.inp._fake(_X_BUTTON_RELEASE, button)
                self._let_go(self.down.pop(button))
            self.inp.settle()
        except RuntimeError:
            pass                         # the Agent screen has ended: nothing is held any more
        finally:
            self.inp.sock.close()

    def _point(self, x, y):
        """The point of the Agent screen, in its pixels, that the page names by
        its shares of the picture's width and height (0 to 1)."""
        return (round(min(max(float(x), 0.0), 1.0) * (self.wide - 1)),
                round(min(max(float(y), 0.0), 1.0) * (self.high - 1)))

    def _hold(self, held):
        """Presses the keys the page says are held with a press of a button
        or a turn of the wheel (Ctrl, Shift, Alt). Gives the keys that went
        down, for _let_go."""
        keys = []
        for name in _AGENT_SCREEN_HAND_HELD:
            if name in held:
                found = self.inp._key(keysym_for(name))
                if found and found[0] not in keys and not any(found[0] in others for others in self.down.values()):
                    keys.append(found[0])
        for key in keys:
            self.inp._fake(_X_KEY_PRESS, key)
        return keys

    def _let_go(self, keys):
        for key in reversed(keys):
            self.inp._fake(_X_KEY_RELEASE, key)

    def _press(self, key, code, held):
        """One press of a key of theirs that writes nothing by itself: Enter,
        an arrow, F5, or any key pressed with Ctrl or Alt. It is pressed with
        what they hold, as a hotkey is. A letter is the one their keyboard
        writes with that key (Ctrl+Z is Ctrl+Z on every Latin keyboard,
        wherever its Z is); where it writes a letter of another alphabet, it
        is the key's own Latin letter, as apps read a shortcut there. The
        window in front there has the keyboard, as for a hotkey."""
        held = [name for name in _AGENT_SCREEN_HAND_HELD if name in held]
        name = _AGENT_SCREEN_HAND_KEYS.get(key)
        if name is None and len(key) > 1 and key[0] == "F" and key[1:].isdigit():
            name = key.lower()
        if name is None:
            if len(key) != 1:
                return                   # Shift or Ctrl by itself, or a key no keyboard here has
            if key.isascii():
                name = key.lower()
            elif len(code) == 4 and code.startswith("Key"):
                name = code[3].lower()
            elif len(code) == 6 and code.startswith("Digit"):
                name = code[5]
            else:
                name = key
        keysym = keysym_for(name)
        if keysym is not None and self.inp.keyboard_to_front():
            self.inp.chord([keysym_for(each) for each in held], keysym)

    def _type(self, text):
        """What their keys wrote. The page collects it in a text box, so a
        character their keyboard puts together from two keys (a dead key), or
        an input method writes, comes whole. It is typed as typewrite types:
        the Agent screen's keyboard makes those very characters, whatever
        keys their own keyboard needs for them."""
        if len(text) > _AGENT_SCREEN_HAND_TYPED:
            self._paste(text)
        elif text and self.inp.keyboard_to_front():
            self.inp.type_text(text)

    def _paste(self, text):
        """The text of their own clipboard, which they pasted with Ctrl+V:
        the Agent screen has a clipboard of its own, so the text is carried
        over to it and pasted there, as the input tool pastes."""
        if text and len(text) <= _AGENT_SCREEN_HAND_TEXT and self.inp.keyboard_to_front():
            self.inp.paste_text(text)

    def take(self, events):
        """Does what the user's mouse and keyboard did on the page's picture
        of the Agent screen, in the order the page sends it:
          ["move", x, y]                         the pointer went to a point
          ["down", x, y, button, held]           a button went down there
          ["up", x, y, button]                   and came up
          ["wheel", x, y, right, down, held]     the wheel turned, in notches
          ["type", text]                         their keys wrote this
          ["key", key, code, held]               a key that writes nothing was pressed, or one with Ctrl or Alt
                                                 (one a press, a held key again and again)
          ["text", text]                         they pasted their own clipboard's text
        x and y are shares of the picture (0 to 1), button the page's number
        (0 left, 1 middle, 2 right), held the keys held with it ("ctrl",
        "shift", "alt"), key and code the page's own (KeyboardEvent). A click
        gives the window it lands in the keyboard, as the agent's click does.
        Whatever is not such an event is passed over, and so is one the
        Agent screen did not do (a window that closed under their hand, a
        paste that nothing took), while the Agent screen still answers."""
        global _agent_screen_seen
        inp = self.inp
        for event in events if isinstance(events, list) else ():
            try:
                kind = event[0]
                if kind == "move":
                    inp._fake(_X_MOTION, 0, *self._point(event[1], event[2]))
                elif kind == "down":
                    button, point, held = _AGENT_SCREEN_HAND_BUTTONS[event[3]], self._point(event[1], event[2]), list(event[4])
                    if button in self.down:      # its release never came: it comes up first
                        inp._fake(_X_BUTTON_RELEASE, button)
                        self._let_go(self.down.pop(button))
                    inp._fake(_X_MOTION, 0, *point)
                    window = struct.unpack_from("<I", inp._ask(_x_request(_X_QUERY_POINTER, 0, struct.pack("<I", inp.root))), 12)[0]
                    if window and inp.give_keyboard(window):
                        inp.settle()
                        time.sleep(_AGENT_SCREEN_KEYBOARD_REST)
                    _agent_screen_seen = frozenset(inp._app_windows())
                    self.down[button] = self._hold(held)
                    inp._fake(_X_BUTTON_PRESS, button)
                elif kind == "up":
                    button = _AGENT_SCREEN_HAND_BUTTONS[event[3]]
                    if button in self.down:
                        try:
                            inp._fake(_X_MOTION, 0, *self._point(event[1], event[2]))
                        finally:                 # it comes up, also where the page named no point for it
                            inp._fake(_X_BUTTON_RELEASE, button)
                            self._let_go(self.down.pop(button))
                elif kind == "wheel":
                    most = _AGENT_SCREEN_HAND_NOTCHES
                    point, held = self._point(event[1], event[2]), list(event[5])
                    right, down = (max(-most, min(most, int(turn))) for turn in (event[3], event[4]))
                    inp._fake(_X_MOTION, 0, *point)
                    keys = self._hold(held)
                    for turn, back, on in ((down, _X_WHEEL_UP, _X_WHEEL_DOWN), (right, _X_WHEEL_LEFT, _X_WHEEL_RIGHT)):
                        for _ in range(abs(turn)):
                            inp._fake(_X_BUTTON_PRESS, on if turn > 0 else back)
                            inp._fake(_X_BUTTON_RELEASE, on if turn > 0 else back)
                    self._let_go(keys)
                elif kind == "type":             # (+ "": a text, or it is no event of the page's)
                    self._type(event[1] + "")
                elif kind == "key":
                    self._press(event[1] + "", event[2] + "", list(event[3]))
                elif kind == "text":
                    self._paste(event[1] + "")
            except (IndexError, KeyError, TypeError, ValueError, OverflowError):
                continue                 # not an event of the page's
            except RuntimeError as why:
                inp.settle()             # the Agent screen is lost when this fails too: that goes up
                logger.info(f"push_screen: the Agent screen did not do what the user did there: {why}")
        inp.settle()


def _agent_screen_hand(events):
    """What the user's own mouse and keyboard did on the app's picture of the
    Agent screen (the page sends it, ui/service.py /api/agent_screen/hands):
    done on the Agent screen, in that order (_AgentScreenHands.take). False
    when the Agent screen is not with them (no push_screen holds it, or it
    was lost): nothing is done then, so the page drives it at no other
    time."""
    with _agent_screen_hands_lock:
        hands = _agent_screen_hands
        if hands is None:
            return False
        try:
            hands.take(events)
        except RuntimeError as why:
            logger.warning(f"push_screen: the user's mouse and keyboard did not reach the Agent screen: {why}")
            return False
        return True


def _agent_screen_push_way():
    """What push_screen's question tells the user will happen on Yes: Windows' own sentence."""
    return "Take the screen, and click the white button at the bottom there once you are done."


def _agent_screen_push(ask, question):
    """push_screen, after the user's Yes: the Agent screen is with them. The
    app's page shows it to them, as big as their screen, and their mouse and
    keyboard work there (_agent_screen_hand) until they click the white
    button at its bottom: `ask`, the app's question box (ui/service.py
    ask_in_page), is asked `question` once more with the one option Done,
    which is that button, and holds till then. The film shows no agent's
    mouse meanwhile (AgentScreen.hand_over). Gives ask's answer: (1, "Done"),
    None once the run is stopped, or "paused" when they left the chat.
    However it ends, what they still held down there is let go and the
    screen is the agent's again. Raises _NotDone when it could not be handed
    over: nothing was shown then."""
    global _agent_screen_hands
    from ...agent_screen.linux.service import running
    screen = running()
    if screen is None:
        raise _NotDone("the Agent screen is not on")
    try:
        hands = _AgentScreenHands(screen)
    except RuntimeError as why:
        raise _NotDone(str(why)) from None
    with _agent_screen_hands_lock:
        _agent_screen_hands = hands
    screen.hand_over(True)
    logger.info("push_screen: the Agent screen is with the user")
    try:
        return ask("push_screen", question, ["Done"])
    finally:
        with _agent_screen_hands_lock:
            _agent_screen_hands = None
        screen.hand_over(False)
        hands.close()


class ControllerService:
    def __init__(self, stop_event=None):
        """Initialize the Controller Service"""
        self.elements_mapping = {}
        self.application_name = ""
        self.stop_event = stop_event
        global _a11y_stop
        _a11y_stop = stop_event
        # An Agent screen run: left_click, right_click, input, scroll,
        # typewrite, ground_click and ground_drag work on the Agent screen
        # (agent_screen/linux/service.py), each by its Agent screen branch,
        # with the Agent screen's own pointer and keyboard (_AgentScreenInput
        # above). Off by default: the person's
        # own screen.
        # The controller view sets it from the run's `control`.
        self.agent_screen = False
        self._click = None       # the last click: the element's info (None for a point) and its point on the screen
        self._pointed = None     # where the mouse was sent to for the next press, and when (point_at)
        self._seen = None        # the box of the element as the button went down on it (_let_go)
        self._field = None       # the text field of a page that had the cursor then (_rest_there)
        self._missed = False     # the last click did not land on its element (_let_go)
        self._moves = 0          # how often the mouse rested before this press (_rest_there)
        self._lists = {}         # the windows of browsers and their parts: whether each is a list of theirs (_browser_list)
        self._shut = (None, None, 0.0)   # such a list that is closing, its page, and when it is told again (shut_list)
        self._holders = {}       # an element's address -> what holds it and that one's role, asked once a step (_above)
        self._windows = set()    # the windows on show when the step began (look_anew)
        self._screen = []        # the same of the Agent screen, by X
        self._work = _Work()     # whether the apps are at work (at_work)
        self._late = 0.0         # the late answer at_work told of last (_a11y_late)
        self._apps = None        # the names on the bus of the scan's apps, once they are asked for (_cursor_now)

        # The accessibility bus is where every element comes from and what
        # the Action interface rides on — make sure the desktop publishes.
        if enable_screen_reader_flag():
            logger.info("Accessibility bus OK")
        else:
            logger.warning(
                "Accessibility is not enabled on this desktop — element trees will "
                "be empty and nothing can be clicked by element. Check that "
                "at-spi2-core is installed and org.a11y.Bus is running.")

    def release_all_inputs(self):
        """Emergency release all hardware inputs (keyboard + mouse) the portal
        session is still holding. Never opens a session just to do it."""
        inp = get_input(create=False)
        if inp is None:
            return
        try:
            inp.release_all()
            logger.info("Emergency release: all portal inputs released")
        except Exception as e:
            logger.error(f"Emergency release failed: {e}")

    # ------------------------------------------------------------------
    # AT-SPI Action — activate an element without a pointer
    # ------------------------------------------------------------------

    def _atspi_activate(self, element_info):
        """Activate an element through its AT-SPI Action interface.

        Returns (ok, why). The scanner keeps a ref on every element it
        publishes — an Atspi.Accessible from the per-node walk or a
        (bus, path) pair from the bulk reader — and both resolve to one raw
        D-Bus address here; an element with none (None) cannot be activated
        this way. GetActions lists what the widget offers; the first name in
        _ACTIVATE_ACTIONS that it has is performed."""
        ref = element_info.get("acc_element")
        if ref is None:
            return False, "no accessibility ref"
        fast = _get_fast()
        if fast is None:
            return False, "accessibility bus unavailable"
        try:
            bus, path = ref if isinstance(ref, tuple) else _bus_path_of(ref)
        except Exception as e:
            return False, f"no bus path ({e})"
        if not bus or not path:
            return False, "no object path"
        try:
            actions = fast.conn.call_sync(
                bus, path, _A11Y_ACTION_IFACE, "GetActions", None, None,
                Gio.DBusCallFlags.NONE, 2000, None).unpack()[0]
        except GLib.Error as e:
            return False, f"no Action interface ({e.message})"
        names = [str(a[0]).lower() for a in (actions or [])]
        # Chromium (Chrome, Electron) lists its actions with EMPTY names —
        # measured: GetActions -> [('', '', ''), ('', '', '')] while
        # GetName(0) answers "doDefault" — and gnome-shell's tiles carry no
        # names at all. Fill the blanks through GetName; a list that stays
        # anonymous is taken as "action 0 is the default", which is what ATK
        # promises for the first action.
        for i, n in enumerate(names):
            if n:
                continue
            try:
                names[i] = str(fast.conn.call_sync(
                    bus, path, _A11Y_ACTION_IFACE, "GetName",
                    GLib.Variant("(i)", (i,)), None,
                    Gio.DBusCallFlags.NONE, 2000, None).unpack()[0]).lower()
            except GLib.Error:
                pass
        index, wanted = None, None
        for candidate in _ACTIVATE_ACTIONS:
            if candidate in names:
                index, wanted = names.index(candidate), candidate
                break
        if index is None and names and not any(names):
            index, wanted = 0, "default action"
        if index is None:
            return False, f"no activate action (has: {', '.join(n for n in names if n) or 'none'})"
        try:
            ok = fast.conn.call_sync(
                bus, path, _A11Y_ACTION_IFACE, "DoAction",
                GLib.Variant("(i)", (index,)), None,
                Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]
        except GLib.Error as e:
            return False, f"DoAction failed ({e.message})"
        return bool(ok), f"AT-SPI action '{wanted}'"

    # ------------------------------------------------------------------
    # The live look: where an element is, what lies over it, what has the cursor
    # ------------------------------------------------------------------

    def look_anew(self, later):
        """Before the first tool of a step: what was asked for the step before
        is forgotten, and the windows on show now are kept, so that one which
        a tool of this step opens is told from them. `later`: the elements
        its later tools work on."""
        self._holders, self._pointed, self._shut = {}, None, (None, None, 0.0)
        self._work.look(self._apps_now(), anew=True)
        self._windows = {window for info in later for window in self._windows_of(_ref_of(info))}
        self._screen = self._agent_screen_windows() if later and self.agent_screen else []
        _focus_said()                    # the apps are listened to from now on

    def _apps_now(self):
        """The apps of this scan, by their names on the accessibility bus."""
        if self._apps is None:
            self._apps = {ref[0] for ref in map(_ref_of, self.elements_mapping.values()) if ref}
        return self._apps

    def at_work(self, element_info=None):
        """True while the app of the element, or of the one clicked last, is
        at work: what the tool before did is not all in then. It answered
        late just now (_ask), or its processes tell it (_Work). With no
        element known, every app of the scan is looked at."""
        clicked = self._click[0] if self._click else None
        refs = [ref for ref in map(_ref_of, filter(None, (element_info, clicked))) if ref]
        if element_info is None and refs:
            _ask(refs[0], _A11Y + "Accessible", "GetRoleName")       # any question will do
        late, self._late = _a11y_late > self._late, _a11y_late
        return self._work.look({ref[0] for ref in refs} or self._apps_now()) or late

    @staticmethod
    def hangs(element_info):
        """True when the app of the element does not answer at all."""
        return _hangs(_ref_of(element_info))

    @staticmethod
    def _agent_screen_windows():
        from ...agent_screen.linux.service import agent_screen
        return agent_screen().windows()

    def _above(self, ref):
        """What holds the element `ref`, the nearest first, up to its window:
        (address, role) each. Asked once a step."""
        found = []
        while len(found) < 80:
            if ref not in self._holders:
                up = _property(ref, "Accessible", "Parent")
                up = tuple(up) if up and up[0] and not up[1].endswith("/null") else None
                role = _ask(up, _A11Y + "Accessible", "GetRoleName")
                if _hangs(ref):
                    break                # no answer: it is asked again
                self._holders[ref] = (up, role)
            ref, role = self._holders[ref]
            if ref is None or role in (None, "application", "desktop frame"):
                break
            found.append((ref, role))
        return found

    def _windows_of(self, ref):
        """The windows and dialogs of the app of `ref` now."""
        above = self._above(ref) if ref else ()
        app = self._holders[above[-1][0]][0] if above else None
        return [tuple(window) for window in _ask(app, _A11Y + "Accessible", "GetChildren") or ()]

    @staticmethod
    def address(element_info):
        return _ref_of(element_info)

    @staticmethod
    def middle(rect):
        return rect.left + (rect.right - rect.left) // 2, rect.top + (rect.bottom - rect.top) // 2

    @staticmethod
    def _apart(element_info):
        """How far the screen's numbers are from the app's own: the place of
        its window, as the scan had it."""
        rect, then = element_info['rect'], element_info['acc_box']
        return rect.left - int(then[0]), rect.top - int(then[1])

    def place_now(self, element_info, part=False):
        """(its box now in its app's own numbers, its rect on the screen now).
        The scan gave the rect where it was then, and a tool before this one,
        or the page itself, can have moved it since: the box is asked again,
        and the rect goes with it, cut to what is in view, None when nothing
        is. One that stands keeps the scan's rect, `part` its part in view.
        An element that tells no box (None) keeps the scan's rect too."""
        rect = (element_info.get('visible_rect') if part else None) or element_info['rect']
        ref, then = _ref_of(element_info), element_info.get('acc_box')
        now = _box_of(ref) if then else None
        if now is None or tuple(now) == tuple(then):
            return now, rect
        left, top, right, bottom = now[0], now[1], now[0] + now[2], now[1] + now[3]
        above = self._above(ref)
        for at, (holder, role) in enumerate(above):
            # What it scrolls in, the page and the window cut it
            # (GTK 4 calls all that holds something "generic", what scrolls too)
            box = (_box_of(holder) if role in CLIP_ROLES or role in BROWSER_DOCUMENT_ROLES or role == "generic"
                   or at == len(above) - 1 else None)
            if box:
                left, top = max(left, box[0]), max(top, box[1])
                right, bottom = min(right, box[0] + box[2]), min(bottom, box[1] + box[3])
        if right <= left or bottom <= top:
            return now, None
        dx, dy = self._apart(element_info)
        logger.info(f"Element '{element_info.get('name', '')}' moved by ({now[0] - then[0]}, {now[1] - then[1]}) since the scan")
        return now, Rect(int(left + dx), int(top + dy), int(right + dx), int(bottom + dy))

    def _asked_at(self, element_info, x, y):
        """Who is asked what is at the point (x, y) of the screen, and the
        point in its app's numbers. A browser is asked for its page, another
        app for its window: they know what lies on top."""
        above = self._above(_ref_of(element_info))
        asked = next((ref for ref, role in reversed(above) if role in BROWSER_DOCUMENT_ROLES), above[-1][0] if above else None)
        dx, dy = self._apart(element_info)
        return asked, GLib.Variant("(iiu)", (int(x - dx), int(y - dy), int(_ATSPI_COORD)))

    def _named_at(self, element_info, x, y):
        """What the app names as the thing at the point (x, y) of the screen,
        the innermost one, or None."""
        dx, dy = self._apart(element_info)
        asked, point = self._asked_at(element_info, x, y)
        named = asked
        for _ in range(40):              # GTK 3 names one level at a time
            inner = _ask(named, _A11Y + "Component", "GetAccessibleAtPoint", point)
            if not inner or not inner[0] or inner[1].endswith("/null") or tuple(inner) == named:
                break
            inner = tuple(inner)
            if self._above(inner)[:1] == [(named, "panel")]:
                # GTK 3 names the lowest of the parts that lie on each other (an overlay is a "panel"): the topmost on show
                for part in map(tuple, reversed(_ask(named, _A11Y + "Accessible", "GetChildren") or ())):
                    if part == inner:
                        break
                    if _states_of(part) & _A11Y_SHOWING and _holds(_box_of(part), x - dx, y - dy):
                        inner = part
                        break
            named = inner
        return named if named != asked else None

    def _is_at(self, element_info, x, y):
        """(whether the app names the element, or a part of it, as what is at
        the point, what it names there). What shares a row or a label with it
        counts too: a page names the text of a checkbox, or the button of a
        text. And the element is there when GTK 4 names a part in its place
        that is hidden by now (a notice that is gone): one whose holder's box
        does not have the point any more."""
        ref, named = _ref_of(element_info), self._named_at(element_info, x, y)
        if named is None:
            return False, None
        up, holders = [named] + [holder for holder, _ in self._above(named)], [holder for holder, _ in self._above(ref)]

        def small(thing):
            return (_box_of(thing) or (0, 0, 0, _SMALL + 1))[3] <= _SMALL

        its = ref in up or bool(holders) and (holders[0] in up and small(holders[0]) or named in holders and small(named))
        if not its and _is_gtk4(ref):
            dx, dy = self._apart(element_info)
            for thing in up:
                if thing in holders:
                    break
                box = _box_of(thing)
                its = its or box is not None and not _holds(box, x - dx, y - dy)
        return its, named

    def what_takes(self, element_info, x, y):
        """What takes a press at the point (x, y) of the screen, the click
        point of the element: its address when it is the element, else what
        its app names in its place, None when it names nothing. A window that
        opened since the step began takes it first: a dialog that holds the
        app (modal), and on the Agent screen any that came over the point, by
        switch_app too. On the person's own screen no program is told where a
        window is."""
        for window in self._windows_of(_ref_of(element_info)):
            if window not in self._windows and _states_of(window) & _A11Y_MODAL and _states_of(window) & _A11Y_SHOWING:
                return window
        if self.agent_screen:
            then, now = ({window["id"]: window["popup"] for window in windows
                          if window["x"] <= x < window["x"] + window["width"]
                          and window["y"] <= y < window["y"] + window["height"]}
                         for windows in (self._screen, self._agent_screen_windows()))
            top, had = next(reversed(now), None), next(reversed(then), None)
            if top is not None and (top not in then or top != had and had in now):
                return top
        its, named = self._is_at(element_info, x, y)
        return self._list_over(element_info, x, y) or _ref_of(element_info) if its else named

    def _list_over(self, element_info, x, y, field=None):
        """The list that is open over the point (x, y) of the screen in a
        page, None for none: search suggestions, a choice. Chrome goes on
        naming what lies under it where the point is on the words of an
        option. It is the list that the field with the cursor opened (it is
        expanded, and tells what it controls), or that has the focus in it;
        with `field` the list of that one."""
        ref = _ref_of(element_info)
        above, path = self._above(ref), _focus_said().get(ref[0], (0.0, None))[1]
        if not (field or path) or not any(role in BROWSER_DOCUMENT_ROLES for _, role in above):
            return None
        focused = field or (ref[0], path)
        around = [(focused, _ask(focused, _A11Y + "Accessible", "GetRoleName"))] + self._above(focused)
        lists = [holder for holder, role in around if role == "list box"][:1]
        if _states_of(focused) & _A11Y_EXPANDED:
            lists += [tuple(one) for kind, ones in _ask(focused, _A11Y + "Accessible", "GetRelationSet") or ()
                      if kind == _A11Y_CONTROLS for one in ones]
        dx, dy = self._apart(element_info)
        mine = [ref] + [holder for holder, _ in above]
        return next((one for one in lists if one not in mine and _states_of(one) & _A11Y_SHOWING
                     and _holds(_box_of(one), x - dx, y - dy)), None)

    def _browser_list(self, ref=None):
        """(the list that a browser opened by itself, the text field with the
        cursor that it belongs to), (None, None) for none: what was written
        there before, an address, an account. The page knows nothing of it
        and goes on naming what lies under it. Chrome has it in a window of
        its own, Firefox in a part of its window. `ref`: an element of the
        page, to find it from when no field says that it has the cursor (None
        then): Firefox gives the focus to the entry that the mouse is on."""
        field = self._cursor_now()[0]
        ref = field or ref
        above = self._above(ref) if ref else []
        if any(role in BROWSER_DOCUMENT_ROLES for _, role in above):
            parts = [tuple(part) for part in _ask(above[-1][0], _A11Y + "Accessible", "GetChildren") or ()]
            for thing in self._windows_of(ref) + parts:
                if thing not in self._lists:
                    if thing in parts:
                        said = _ask(thing, _A11Y + "Accessible", "GetAttributes")
                    else:
                        first = _ask(thing, _A11Y + "Accessible", "GetChildAtIndex", GLib.Variant("(i)", (0,)))
                        said = _ask(first, _A11Y + "Accessible", "GetRoleName")
                    if said is None:
                        continue             # a window just made, with nothing in it yet: it is asked again
                    self._lists[thing] = said == "list box" or isinstance(said, dict) and said.get("id") == "PopupAutoComplete"
                if self._lists[thing] and _on_show(thing):
                    return thing, field
        return None, None

    def list_comes(self):
        """True when the cursor is in a page of Firefox: it opens its list
        0.05 s after the last letter, when the tool that wrote it is done."""
        field = self._cursor_now()[0]
        above = self._above(field) if field else []
        return (any(role in BROWSER_DOCUMENT_ROLES for _, role in above)
                and _property(self._holders[above[-1][0]][0], "Application", "ToolkitName") == "Gecko")

    def shut_list(self, element_info=None, point=None):
        """Closes the list that a browser opened by itself (_browser_list),
        before the element is pressed: where it lies over it, the press would
        choose an entry of it, and the text after it would go into the field
        before. And wherever it lies, Firefox takes the click for closing it,
        and the page gets none. The element gets the focus for that, as with
        Tab, but with no key that the page sees. When it takes none, or for a
        press on a point, the page itself gets it. `point`: a point of the
        screen that the agent chose with the list on show: when it is on the
        list, an entry is wanted, and the list stays. Firefox tells where its
        list is, right under the field or above it. Chrome does not, and lets
        a click beside its list through. True as long as it is open."""
        now, (shut, page, again) = time.monotonic(), self._shut
        if shut and _on_show(shut):
            if now > again:
                _ask(page, _A11Y + "Component", "GrabFocus")
                self._shut = (shut, page, now + 0.1)
            return True
        self._shut = (None, None, 0.0)
        ref = _ref_of(element_info) if element_info else None
        above = self._above(ref) if ref else []
        if element_info and not any(role in BROWSER_DOCUMENT_ROLES for _, role in above):
            return False
        shut, field = self._browser_list(ref)
        if shut is None or field == ref:
            return False
        if point:
            box, its, one = _box_of(shut), _box_of(field), self._one_of(field[0])
            dx, dy = self._apart(one) if one else (0, 0)
            if not (box and its and one) or _holds(box, point[0] - dx, point[1] - dy) or min(
                    abs(box[1] - its[1] - its[3]), abs(box[1] + box[3] - its[1])) > _LIST_NEAR:
                return False
        page = next(holder for holder, role in self._above(field or ref) if role in BROWSER_DOCUMENT_ROLES)
        _ask(ref or page, _A11Y + "Component", "GrabFocus")
        self._shut = (shut, page, now + 0.1)
        return True

    def nothing_new_over(self, element_info, x, y):
        """True when what takes a press on the element was on the screen at
        the scan too, or is not named: no tool of this step covered it."""
        takes = self.what_takes(element_info, x, y)
        return takes is None or any(takes == _ref_of(other) for other in self.elements_mapping.values()
                                    if other is not element_info)

    def made_anew(self, element_info):
        """For an element that its app threw away since the scan: a page can
        make it anew, as a list does that loads again. The new one takes its
        place here, when what is at that place now is of the same kind and
        has its name or its box. True then, None when the app names nothing
        there, else False: something else is there."""
        x, y = self.middle(element_info.get('visible_rect') or element_info['rect'])
        named = self._named_at(element_info, x, y)
        if named is None:
            return None
        for ref in [named] + [holder for holder, _ in self._above(named)][:4]:
            if TYPE_MAP.get(_ask(ref, _A11Y + "Accessible", "GetRoleName")) == element_info.get('type') and (
                    _property(ref, "Accessible", "Name") == element_info.get('name')
                    or tuple(_box_of(ref) or ()) == tuple(element_info['acc_box'])):
                element_info['acc_element'] = ref
                return True
        return False

    def _cursor_now(self):
        """(the text field that has the cursor now, its states, since when),
        (None, 0, 0.0) for none: the element that an app of this scan said
        last has the focus, or the one clicked last."""
        apps = self._apps_now()
        said = max(((when, app, path) for app, (when, path) in list(_focus_said().items()) if app in apps),
                   default=(0.0, None, None))
        clicked = _ref_of(self._click[0]) if self._click and self._click[0] else None
        for ref, since in ((said[1:], said[0]), (clicked, 0.0)):
            states = _states_of(ref) if ref and ref[0] else 0
            if states & _A11Y_FOCUSED and (
                    states & _A11Y_EDITABLE and not states & _A11Y_READ_ONLY
                    or _ask(ref, _A11Y + "Accessible", "GetRoleName") in _A11Y_TAKE_KEYS):
                return ref, states, since
        return None, 0, 0.0

    def cursor_field(self):
        """The text field that has the cursor now, where typewrite writes, or
        None: its address."""
        return self._cursor_now()[0]

    def _one_of(self, app):
        """An element of the scan that belongs to the app: all of them have
        its window's place (_apart)."""
        return next((info for info in self.elements_mapping.values()
                     if info.get('acc_box') and (_ref_of(info) or ("",))[0] == app), None)

    def was_clicked(self, field):
        """True when the last click went into the text field `field`."""
        if not self._click:
            return False
        info, x, y = self._click
        if info is not None and _ref_of(info) == field:
            return True
        if info is None or not info.get('acc_box'):      # a point
            info = self._one_of(field[0])
        dx, dy = self._apart(info) if info else (0, 0)
        return info is not None and _holds(_box_of(field), x - dx, y - dy)

    def wait_for_cursor(self, had, since, patience, clicked=True):
        """After the click or the key made at `since`: until a text field has
        the cursor, `patience` seconds after it at most. `had` is the one that
        had it before. It is the field clicked, or another one than before:
        what a click or a key opens takes the cursor when it is there, and
        until then text would go into the field it was in. A field that was
        clicked and can open something itself gets _CURSOR_OPENS for that.
        After a key it can be the field from before too, once that time is
        over. The time an app is at work does not count, _APP_WORKS seconds
        at most (at_work). On the Agent screen a window that opens in front
        gets the keyboard first (keyboard_to_front). Gives the field, None
        when none has the cursor."""
        if self.agent_screen:
            with _AgentScreenInput() as inp:
                return self._cursor_comes(had, since, patience, clicked, inp.keyboard_to_front)
        return self._cursor_comes(had, since, patience, clicked)

    def _cursor_comes(self, had, since, patience, clicked, to_front=lambda: None):
        late = time.monotonic() + _APP_WORKS
        if self.at_work():
            since = time.monotonic()
        while True:
            to_front()
            field, states, got = self._cursor_now()
            now = time.monotonic()
            its = field is not None and clicked and self.was_clicked(field)
            opens = states & _A11Y_OPENS or states & _A11Y_POPUP and not _is_gtk4(field)
            if field is not None and now - got >= _CURSOR_STAYS and (
                    now - since >= _CURSOR_OPENS and (its or not clicked)
                    or (its and not opens) or (field != had and not its)):
                return field
            if self.stop_event and self.stop_event.is_set():
                return field
            if now < late and self.at_work():
                since = now
            elif now - since >= patience:
                return field
            time.sleep(0.005)

    def wait_for_list(self, since, arrow):
        """Before Enter, Up or Down right after text that was in at `since`:
        until what follows the text a moment later is there, a list that opens
        (suggestions, what was written there before), a search that filters.
        An arrow before it goes nowhere, and Enter then takes the text as it
        is. A field in a page tells that its list is open: before an arrow
        0.5 s are waited for it at most, before Enter 0.2 s, and none when the
        field says that it opens nothing. Other fields do not tell: 0.2 s (a
        search field of GTK searches 0.15 s after the last letter), and 0.3 s
        when no field is known (the search of the GNOME overview). No list
        belongs to a terminal and to a text of several lines, and a browser's
        own field takes Enter at once."""
        field, states, _ = self._cursor_now()
        if field and (states & _A11Y_LINES or _ask(field, _A11Y + "Accessible", "GetRoleName") in _A11Y_TAKE_KEYS):
            return
        above = self._above(field) if field else []
        page = any(role in BROWSER_DOCUMENT_ROLES for _, role in above)
        if page:
            patience = 0.5 if arrow else 0.2 if states & (_A11Y_OPENS | _A11Y_POPUP) else 0.0
        elif above and _property(self._holders[above[-1][0]][0], "Application", "ToolkitName") in ("Chromium", "Gecko"):
            patience = 0.2 if arrow else 0.0
        else:
            patience = 0.2 if field else 0.3
        late = time.monotonic() + _APP_WORKS
        while time.monotonic() < min(since + patience, late) and not (self.stop_event and self.stop_event.is_set()):
            if self.at_work():
                since = time.monotonic()
            elif page and (_states_of(field) & _A11Y_EXPANDED or self._browser_list()[0]):
                break
            time.sleep(0.01)

    # ------------------------------------------------------------------
    # A press on an element: the mouse is there first, and the button is let go where the element is by then
    # ------------------------------------------------------------------

    def point_at(self, x, y):
        """Sends the mouse to the point (x, y) of the screen, where a tool is
        about to press, while the element there is still looked at (watchdog):
        the press then follows the last look (_rest_there). A failure is told
        by the press itself."""
        try:
            if self.agent_screen:
                with _AgentScreenInput() as inp:
                    inp.point(x, y)
            else:
                get_input(create=False).move(x, y)
            self._pointed = (x, y, time.monotonic())
        except Exception as e:
            logger.info(f"The mouse is not at ({x}, {y}) yet: {e}")

    def _rest_there(self, element_info, x, y):
        """The mouse has come to (x, y) for a press on the element: it rests
        there for 0.05 s, less when it was sent there before (point_at). A list
        that the browser opened is closed first, 0.3 s at most. Gives
        the point to go to when the element is somewhere else by the end of
        it, twice at most: a page can still be on the move. None: press now."""
        there, self._pointed = self._pointed, None
        since = there[2] if there and there[:2] == (x, y) else time.monotonic()
        ref = _ref_of(element_info)
        roles = [role for _, role in self._above(ref)]       # asked for now: _let_go needs it with the button down
        # An entry of a list is in it, not under it: the page can show the next list in its place at once (_not_landed)
        self._field = (self.cursor_field() if "list box" not in roles
                       and any(role in BROWSER_DOCUMENT_ROLES for role in roles) else None)
        late = time.monotonic() + 0.3
        while element_info.get('acc_box') and self.shut_list(element_info) and time.monotonic() < late:
            since = time.monotonic()
            time.sleep(0.01)
        time.sleep(max(0.0, since + 0.05 - time.monotonic()))
        self._seen, self._moves = _box_of(ref), self._moves + 1
        if self._seen and element_info.get('acc_box') and self._moves < 3:
            dx, dy = self._apart(element_info)
            rect = None if _holds(self._seen, x - dx, y - dy) else self.place_now(
                element_info, element_info.get('visibility', 'full').startswith('partial'))[1]
            if rect and self.middle(rect) != (x, y):
                return self.middle(rect)
        self._click = (element_info, x, y)
        return None

    def _let_go(self, element_info, x, y):
        """Holds a press on the element at (x, y) for BUTTON_HOLD seconds.
        Gives the point to let go at when a button moved away under the mouse
        since then, else None. The press itself can do that: the field the
        cursor leaves shows an error line, and the button below it goes down.
        Let go beside the button, it is no click. Only a button that has the
        focus now is followed, since the press was on it: a link, a file or a
        row would be dragged. An app at work is asked for 0.05 s each: the
        button is not held for it.

        What comes in the last moment before the press can take it. That is
        told (_missed, _not_landed): the element is not under the mouse any
        more and has no focus."""
        if self._seen is None or not element_info.get('acc_box'):
            time.sleep(BUTTON_HOLD)
            return None
        time.sleep(BUTTON_HOLD - 0.02)
        asked, point = self._asked_at(element_info, x, y)
        _ask(asked, _A11Y + "Component", "GetAccessibleAtPoint", point, 0.05)      # a browser brings its places up to date
        time.sleep(0.02)
        ref, kind = _ref_of(element_info), element_info.get('type')
        seen, now, (dx, dy) = self._seen, _box_of(ref, 0.05), self._apart(element_info)
        states = _states_of(ref, 0.05) if now else 0
        if not states or _holds(now, x - dx, y - dy):
            return None
        if states & _A11Y_FOCUSED and kind in _FOLLOWED:
            return x + now[0] - seen[0], y + now[1] - seen[1]
        self._missed = kind in _ON_RELEASE or bool(states & _A11Y_EDITABLE and not states & _A11Y_FOCUSED)
        return None

    def _press(self, element_info, x, y, button=BTN_LEFT, count=1):
        """The person's screen: `count` clicks on the element at (x, y),
        through the portal. A right click is not followed (_let_go): its menu
        is open with the press, and the button would be let go on it."""
        inp, self._missed, self._field, self._moves = get_input(), False, None, 0
        inp.move(x, y)
        while to := self._rest_there(element_info, x, y):
            x, y = to
            inp.move(x, y)
        if count > 1:
            return inp.click(x, y, button=button, count=count)
        inp.button(button, True)
        try:
            to = self._let_go(element_info, x, y) if button == BTN_LEFT else time.sleep(BUTTON_HOLD)
            if to:
                inp.move(*to)
        except PortalInputError as e:
            logger.info(f"The mouse did not follow the element: {e}")
        finally:
            inp.button(button, False)

    def _press_on_agent_screen(self, element_info, x, y, count=1, right=False):
        """The same on the Agent screen (_agent_screen_click). False after a
        Stop: nothing was sent."""
        self._missed, self._field, self._moves = False, None, 0
        return _agent_screen_click(int(x), int(y), count, right, self.stop_event,
                                   lambda x, y: self._rest_there(element_info, x, y),
                                   None if right or count > 1 else lambda x, y: self._let_go(element_info, x, y))

    def _not_landed(self, index, action, more=""):
        """The error of a click that something else may have got: its element
        moved away (_let_go), or the field that had the cursor before opened
        its list over it in that moment. None when it landed."""
        info, x, y = self._click or (None, 0, 0)
        if not self._missed and not (info and self._field and self._list_over(info, x, y, self._field)):
            return None
        return {"status": "error", "action": action, "index": index,
                "message": f"Element {index} moved away or was covered in the very moment of the click, and what came "
                           f"there may have got it.{more} Look at the screen first."}

    def left_behind(self, had, field):
        """True when the last click was on a text field that did not get the
        cursor: it is in `field`, another one, where it was before (`had`).
        Text would go in there."""
        ref = _ref_of(self._click[0]) if self._click and self._click[0] else None
        if (field is None or field != had or ref is None or field == ref or self.was_clicked(field)
                or self.stop_event and self.stop_event.is_set()):
            return False
        states = _states_of(ref)
        return bool(states & _A11Y_EDITABLE and not states & _A11Y_READ_ONLY
                    and ref not in [holder for holder, _ in self._above(field)]
                    and field not in [holder for holder, _ in self._above(ref)])

    def _cursor_in(self, index, had):
        """input: (the text field that has the cursor after the click on the
        element, None), or (None, the error) when the click did not land or
        the cursor stayed in the field it was in, `had`, for a second."""
        lost = self._not_landed(index, "input", " Nothing was written.")
        if lost:
            return None, lost
        clicked = time.monotonic()
        field = self.wait_for_cursor(had, clicked, _CURSOR_OPENS)
        if self.left_behind(had, field):
            field = self.wait_for_cursor(had, clicked, 1.0)
            if self.left_behind(had, field):
                return None, {"status": "error", "action": "input", "index": index,
                              "message": f"Element {index} did not take the cursor: it is still in the field it was in "
                                         "before. Nothing was written. Look at the screen first."}
        return field, None

    # ------------------------------------------------------------------
    # Click coordinate calculation
    # ------------------------------------------------------------------

    def _get_click_coords_for_element(self, element_info):
        """The element's geometric center. That is the click point.

        The center of where it is now (place_now): the rect the scan gave
        it, in logical screen coordinates, which is what the annotated
        screenshot shows the model, moved with the element when it moved
        since. Partially visible elements click the center of `visible_rect`,
        so the point is on the part actually on screen rather than the
        middle of a clipped box. One that is out of view by now is clicked
        where the scan had it.
        """
        part = element_info.get('visibility', 'full').startswith('partial')
        return self.middle(self.place_now(element_info, part)[1]
                            or (element_info.get('visible_rect') if part else None) or element_info['rect'])

    def _scroll_point(self, element_info):
        """Where a scroll on the element goes: the middle of its part in view,
        where it is now. A scroll before this one can have taken it out of
        view. Then where the scan had it: the list it was in is still there."""
        scanned = element_info.get('visible_rect') or element_info['rect']
        rect = self.place_now(element_info, part=True)[1] or scanned
        if rect != scanned and not self._is_at(element_info, *self.middle(rect))[0]:
            rect = scanned
        return self.middle(rect)

    def _lookup(self, index, action):
        """(element_info, None) or (None, error_dict): the index and
        visibility checks every element action starts with."""
        if index not in self.elements_mapping:
            return None, {"status": "error", "action": action, "index": index,
                          "message": f"Element index {index} not found"}
        element_info = self.elements_mapping[index]
        if element_info.get('visibility', 'full') == 'hidden':
            clipped_by = element_info.get('clipped_by', 'unknown container')
            return None, {"status": "error", "action": action, "index": index,
                          "message": f"Element is hidden (clipped by '{clipped_by}'). "
                                     f"Scroll to make it visible first."}
        return element_info, None

    # ------------------------------------------------------------------
    # Agent screen: left_click, right_click, input, scroll and typewrite on the agent's own display
    # ------------------------------------------------------------------

    def _click_on_agent_screen(self, index, element_info, count, action, right=False):
        """An Agent screen run: left_click there (right_click with `right`),
        at the element's click point, `count` times: a press of the Agent
        screen's own pointer (_agent_screen_click). The person's pointer does
        not move. After a Stop nothing is sent."""
        x, y = self._get_click_coords_for_element(element_info)
        try:
            if not self._press_on_agent_screen(element_info, x, y, count, right):
                return {"status": "stopped", "action": action, "message": "Stopped by user"}
        except RuntimeError as e:
            logger.error(f"Agent screen: {action} failed for element {index}: {e}")
            return {"status": "error", "action": action, "index": index, "message": str(e)}
        lost = self._not_landed(index, action)
        if lost:
            return lost

        logger.info(f"Agent screen: {action} element {index} at ({x}, {y})")
        return {"status": "success", "action": action, "index": index,
                "element_name": element_info.get('name', 'Unknown')}

    def _input_on_agent_screen(self, index, element_info, value, field=None):
        """An Agent screen run: input there, done as on the person's screen:
        the element is clicked (not when `field` has the cursor from a click
        on it already), all its text is selected and deleted (ctrl+a,
        backspace), and the value goes in: pasted whole through the Agent
        screen's own clipboard, or typed key by key, by the rule of
        _pastes. A paste the app does not collect is typed. The person's
        pointer, keyboard and clipboard are not used (_AgentScreenInput)."""
        stopped = {"status": "stopped", "action": "input", "message": "Stopped by user"}
        try:
            if field is None:
                had = self.cursor_field()
                x, y = self._get_click_coords_for_element(element_info)
                if not self._press_on_agent_screen(element_info, x, y):
                    return stopped
                field, lost = self._cursor_in(index, had)
                if lost:
                    return lost
            with _AgentScreenInput() as inp:
                writing = _Writing(field, value, whole=True)
                # Select all and delete existing content, as on the person's screen
                inp.chord([keysym_for("ctrl")], keysym_for("a"), at_once=True)
                inp.chord((), keysym_for("backspace"), at_once=True)
                if self.stop_event and self.stop_event.is_set():
                    return stopped
                pasted = False
                if self._pastes(value):
                    try:
                        inp.paste_text(value, writing.landed)
                        pasted = True
                    except RuntimeError as e:
                        logger.info(f"Agent screen: the paste did not go in ({e}); typing the value instead")
                if not pasted and not inp.type_text(value, stop=self.stop_event):
                    return stopped
            writing.wait(pasted, self.stop_event, self.at_work)
        except RuntimeError as e:
            logger.error(f"Agent screen: input failed for element {index}: {e}")
            return {"status": "error", "action": "input", "index": index, "message": str(e)}

        logger.info(f"Agent screen: {'pasted' if pasted else 'typed'} '{value}' into element {index}")

        return {
            "status": "success",
            "action": "input",
            "index": index,
            "value": value,
            "element_name": element_info.get('name', 'Unknown'),
            "message": "verify yourself using Raw Vision"
        }

    def _scroll_on_agent_screen(self, index, element_info, direction, x, y, notches, horizontal):
        """An Agent screen run: scroll there, as on the person's screen: the
        wheel is turned `notches` notches at the middle of the element (x, y),
        on the Agent screen's own pointer (_agent_screen_scroll), so what lies
        under that point there scrolls. The person's pointer does not move.
        After a Stop nothing is sent."""
        try:
            if not _agent_screen_scroll(int(x), int(y), notches, horizontal, self.stop_event):
                return {"status": "stopped", "action": "scroll", "message": "Stopped by user"}
        except RuntimeError as e:
            logger.error(f"Agent screen: scroll failed for element {index}: {e}")
            return {"status": "error", "action": "scroll", "index": index, "message": str(e)}

        logger.info(f"Agent screen: scrolled element {index} {direction} at ({x}, {y})")

        return {"status": "success", "action": "scroll", "index": index,
                "direction": direction, "element_name": element_info.get('name', 'Unknown')}

    def _typewrite_on_agent_screen(self, text):
        """An Agent screen run: typewrite there, done as on the person's
        screen: the text goes in where the cursor is, in the window that has
        the keyboard on the Agent screen (the one clicked last, or one that
        has opened in front since: keyboard_to_front, as for a hotkey). It is
        pasted whole through the Agent screen's own clipboard, or typed key
        by key, by the rule of _pastes. A paste the app does not collect
        is typed. The person's keyboard and clipboard are not used
        (_AgentScreenInput). After a Stop nothing more is sent."""
        stopped = {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}
        try:
            if self.stop_event and self.stop_event.is_set():
                logger.info("Agent screen: typewrite interrupted by stop_event")
                return stopped
            with _AgentScreenInput() as inp:
                if not inp.keyboard_to_front():
                    raise RuntimeError("no app has a window open on the Agent screen to type in: open one first")
                writing, pasted = _Writing(self.cursor_field(), text), False
                if self._pastes(text):
                    try:
                        inp.paste_text(text, writing.landed)
                        pasted = True
                    except RuntimeError as e:
                        logger.info(f"Agent screen: the paste did not go in ({e}); typing the text instead")
                if not pasted and not inp.type_text(text, stop=self.stop_event):
                    logger.info("Agent screen: typewrite interrupted by stop_event")
                    return stopped
            writing.wait(pasted, self.stop_event, self.at_work)
        except RuntimeError as e:
            logger.error(f"Agent screen: typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}

        logger.info(f"Agent screen: typewrite {'pasted' if pasted else 'typed'} '{text}' ({len(text)} chars)")
        return {"status": "success", "action": "typewrite", "text": text,
                "message": "verify yourself using visual"}

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def set_elements(self, elements_mapping, application_name=""):
        """Set the elements mapping from scanner"""
        self.elements_mapping = elements_mapping
        self.application_name = application_name
        self._apps = None
        logger.info(f"Controller received {len(self.elements_mapping)} elements for '{application_name}'")

    def _click_element(self, index, count, action):
        """Left-click an element `count` times: pointer through the portal,
        AT-SPI Action for the partially visible (the macOS AXPress rule) and
        as the fallback when the portal cannot be used."""
        try:
            index = str(index)
            element_info, err = self._lookup(index, action)
            if err:
                return err
            name = element_info.get('name', 'Unknown')

            # An Agent screen run: the click is made on the Agent screen, a
            # partly shown element's too (_click_on_agent_screen). It never
            # falls through to the person's pointer below.
            if self.agent_screen:
                return self._click_on_agent_screen(index, element_info, count, action)

            if count == 1 and element_info.get('visibility', 'full').startswith('partial'):
                ok, why = self._atspi_activate(element_info)
                if ok:
                    self._click = (element_info, *self.middle(element_info['rect']))
                    logger.info(f"Activated element {index} (partial) via {why}")
                    return {"status": "success", "action": action, "index": index,
                            "element_name": name}
                logger.info(f"AT-SPI activation unavailable for element {index} ({why}), "
                            f"falling back to a pointer click")

            click_x, click_y = self._get_click_coords_for_element(element_info)
            try:
                self._press(element_info, click_x, click_y, BTN_LEFT, count)
            except PortalInputError as e:
                # No portal session (consent refused, no portal): an accessible
                # control can still be activated without a pointer.
                why = "not attempted (multi-click)"
                if count == 1:
                    ok, why = self._atspi_activate(element_info)
                    if ok:
                        self._click = (element_info, click_x, click_y)
                        logger.info(f"Activated element {index} via {why} (portal: {e})")
                        return {"status": "success", "action": action, "index": index,
                                "element_name": name}
                logger.error(f"Pointer click failed for element {index}: {e}")
                return {"status": "error", "action": action, "index": index,
                        "message": f"{e} AT-SPI fallback: {why}."}
            lost = self._not_landed(index, action)
            if lost:
                return lost

            logger.info(f"{action} element {index} at ({click_x}, {click_y})")
            return {"status": "success", "action": action, "index": index,
                    "element_name": name}

        except Exception as e:
            logger.error(f"Error in {action} on element {index}: {str(e)}")
            return {"status": "error", "action": action, "index": index, "message": str(e)}

    def click(self, index):
        """Click on element by index"""
        return self._click_element(index, 1, "click")

    def double_click(self, index):
        """Double-click on element by index"""
        return self._click_element(index, 2, "double_click")

    def triple_click(self, index):
        """Triple-click on element by index (select entire line)."""
        return self._click_element(index, 3, "triple_click")

    def right_click(self, index):
        """Right-click on element by index"""
        try:
            index = str(index)
            element_info, err = self._lookup(index, "right_click")
            if err:
                return err

            # An Agent screen run: the right click is made on the Agent screen
            # (_click_on_agent_screen). It never falls through to the person's
            # pointer below.
            if self.agent_screen:
                return self._click_on_agent_screen(index, element_info, 1, "right_click", right=True)

            click_x, click_y = self._get_click_coords_for_element(element_info)
            try:
                self._press(element_info, click_x, click_y, BTN_RIGHT)
            except PortalInputError as e:
                logger.error(f"Right click failed for element {index}: {e}")
                return {"status": "error", "action": "right_click", "index": index,
                        "message": str(e)}
            lost = self._not_landed(index, "right_click")
            if lost:
                return lost

            logger.info(f"Right-clicked element {index} at ({click_x}, {click_y})")
            return {"status": "success", "action": "right_click", "index": index,
                    "element_name": element_info.get('name', 'Unknown')}

        except Exception as e:
            logger.error(f"Error right-clicking element {index}: {str(e)}")
            return {"status": "error", "action": "right_click", "index": index, "message": str(e)}

    # ---- The two tools for what has no element: ground_click and ground_drag.
    # A point of the screenshot is clicked or dragged as it is: no element is
    # looked up, so nothing of one is checked or followed.

    def _ground_point(self, x, y):
        """A point of the screenshot, given from 0 to 1000 across it whatever
        its size in pixels, as the point of the screen it shows, in the units
        a scan's boxes have: of the Agent screen there, else of the person's
        whole desktop, every monitor, which the scan's picture is of.
        ValueError, in words for the model, for what is no such point."""
        try:
            x, y = float(x), float(y)
        except (TypeError, ValueError):
            raise ValueError(f"A point is two numbers from 0 to 1000, got ({x}, {y})")
        if not (0 <= x <= 1000 and 0 <= y <= 1000):
            raise ValueError(f"A point goes from 0 to 1000 across the screenshot, whatever its size in pixels, got "
                             f"({x:g}, {y:g}): divide a pixel by the picture's width (or height) and multiply by 1000")
        if self.agent_screen:
            from ...agent_screen.linux.service import agent_screen
            place = agent_screen().screen
        else:
            place = get_screen()
        left, top, wide, high = place["x"], place["y"], place["width"], place["height"]
        # 1000 is the last point of the screen, not the one past it
        return left + min(round(x * wide / 1000), wide - 1), top + min(round(y * high / 1000), high - 1)

    def _make_way(self, x, y):
        """Before a press on a point: the list that a browser opened by itself
        is closed, 0.3 s at most (shut_list)."""
        late = time.monotonic() + 0.3
        while self.shut_list(point=(x, y)) and time.monotonic() < late:
            time.sleep(0.01)

    def ground_click(self, x, y, button="left", clicks=1):
        """ground_click: a click at a point of the screenshot, for what has
        no element: the left button one to three times, or the right one
        once. The point goes from 0 to 1000 (_ground_point). On the person's
        screen it is the pointer click an element gets (click, right_click),
        through the portal. On the Agent screen it is that screen's own
        pointer, with the agent's mouse of the live views
        (_agent_screen_click). To write there, the agent uses typewrite right
        after."""
        said = {"action": "ground_click", "x": x, "y": y}
        try:
            at_x, at_y = self._ground_point(x, y)
            right = str(button).strip().lower() == "right"
            clicks = 1 if right else max(1, min(int(clicks or 1), 3))
            self._make_way(at_x, at_y)
            if self.agent_screen:
                if not _agent_screen_click(at_x, at_y, clicks, right, self.stop_event):
                    return {"status": "stopped", **said, "message": "Stopped by user"}
            else:
                get_input().click(at_x, at_y, button=BTN_RIGHT if right else BTN_LEFT, count=clicks)
            self._click = (None, at_x, at_y)
            logger.info(f"ground_click at ({at_x}, {at_y})")
            return {"status": "success", **said, "button": "right" if right else "left", "clicks": clicks}
        except Exception as e:
            logger.error(f"Error in ground_click at ({x}, {y}): {str(e)}")
            return {"status": "error", **said, "message": str(e)}

    def ground_drag(self, from_x, from_y, to_x, to_y):
        """ground_drag: the left button held down at one point of the
        screenshot, moved to another and let go there. Both points go from 0
        to 1000 (_ground_point). On the person's screen it is the pointer's
        drag, through the portal (_drag). On the Agent screen it is that
        screen's own pointer, with the agent's mouse of the live views
        (_agent_screen_drag)."""
        said = {"action": "ground_drag", "from_x": from_x, "from_y": from_y, "to_x": to_x, "to_y": to_y}
        try:
            start, end = self._ground_point(from_x, from_y), self._ground_point(to_x, to_y)
            self._make_way(*start)
            if self.agent_screen:
                if not _agent_screen_drag(*start, *end, self.stop_event):
                    return {"status": "stopped", **said, "message": "Stopped by user"}
            else:
                self._drag(*start, *end)
            logger.info(f"ground_drag from {start} to {end}")
            return {"status": "success", **said}
        except Exception as e:
            logger.error(f"Error in ground_drag from ({from_x}, {from_y}) to ({to_x}, {to_y}): {str(e)}")
            return {"status": "error", **said, "message": str(e)}

    def _drag(self, x1, y1, x2, y2):
        """The person's screen: the pointer's left button down at (x1, y1),
        moved to (x2, y2) and let go there, through the portal, at a drag's
        paces (DRAG_HOLD and the others). Once the button is down it comes up
        again, after a failure too."""
        inp = get_input()
        inp.move(x1, y1)
        time.sleep(0.05)
        inp.button(BTN_LEFT, True)
        try:
            time.sleep(DRAG_HOLD)
            for x, y in _drag_points(x1, y1, x2, y2):
                time.sleep(DRAG_TRAVEL / DRAG_MOVES)
                inp.move(x, y)
            time.sleep(DRAG_DROP_REST)
        except BaseException:
            inp.release_all()            # a press alone leaves the button held down; this one never raises
            raise
        inp.button(BTN_LEFT, False)

    def scroll(self, index, direction):
        """Scroll an element in a specified direction"""
        try:
            index = str(index)

            if index not in self.elements_mapping:
                return {"status": "error", "action": "scroll", "index": index,
                        "message": f"Element index {index} not found"}

            element_info = self.elements_mapping[index]
            center_x, center_y = self._scroll_point(element_info)

            d = (direction or "").lower()
            if d not in ("up", "down", "left", "right"):
                return {"status": "error", "action": "scroll", "index": index,
                        "message": f"Invalid scroll direction: {direction}. Use 'up', 'down', 'left', or 'right'"}

            # Discrete wheel notches at the element's centre: the pointer moves
            # there first so the widget under it receives the wheel.
            notches = SCROLL_NOTCHES if d in ("down", "right") else -SCROLL_NOTCHES

            # An Agent screen run: the wheel is turned on the Agent screen
            # (_scroll_on_agent_screen). It never falls through to the person's
            # pointer below.
            if self.agent_screen:
                return self._scroll_on_agent_screen(index, element_info, direction, center_x, center_y,
                                                    notches, d in ("left", "right"))

            try:
                get_input().scroll(center_x, center_y, notches,
                                   horizontal=d in ("left", "right"))
            except PortalInputError as e:
                logger.error(f"Scroll failed for element {index}: {e}")
                return {"status": "error", "action": "scroll", "index": index,
                        "message": str(e)}

            logger.info(f"Scrolled element {index} {direction} at position ({center_x}, {center_y})")

            return {"status": "success", "action": "scroll", "index": index,
                    "direction": direction, "element_name": element_info.get('name', 'Unknown')}

        except Exception as e:
            logger.error(f"Error scrolling element {index}: {str(e)}")
            return {"status": "error", "action": "scroll", "index": index, "message": str(e)}

    # ------------------------------------------------------------------
    # Typing — the macOS controller's two paths, on the portal keyboard
    # ------------------------------------------------------------------
    #   1. keystrokes: one key event per character (tool/mouse_keyboard.rs
    #      type_text) — what terminals and key-watching widgets need, and
    #      the only route left when a paste cannot land;
    #   2. insertion: the value goes through the portal clipboard and one
    #      ctrl+v (paste_text). The whole string lands at once, and
    #      auto-indenting editors (CodeMirror, Monaco) don't compound the
    #      indentation each Return would trigger.
    # Either way the tool is done once the field itself shows the text
    # (_Writing), and nothing rests before or after it.
    # BOTH typing tools insert. `input` targets an element it just clicked
    # and cleared; `typewrite` goes to whatever holds focus — and that is
    # the busier path, because the model's habit is left_click on a field
    # followed by typewrite rather than input (measured over a real run).
    # Leaving typewrite on keystrokes would have left the slow path in
    # charge of most typing.
    # Keystrokes are kept for a SHORT ascii value (KEYSTROKE_FASTER_BELOW),
    # and where a paste cannot land: a TERMINAL (ctrl+v is not paste there:
    # the SLOW_TYPING_APPS list), a session with no clipboard, and a widget
    # that never collects the paste. The last two fall back on their own.

    def _pastes(self, value):
        """Whether `value` is pasted, or typed key by key, on both screens. A
        multi-line value is pasted: typing its Returns would make an editor
        auto-indent. So is a long one, and one that is not ASCII, whatever
        its length: the keystroke path silently drops characters the active
        layout has no key for (measured: ä ñ ö ü on a GB layout). Never in a
        terminal."""
        return bool(value) and not any(app in self.application_name.lower() for app in SLOW_TYPING_APPS) and (
            '\n' in value or len(value) >= KEYSTROKE_FASTER_BELOW or not value.isascii())

    def _type_value(self, value, action, writing):
        """Type or paste `value` (_pastes) into whatever has focus, until
        `writing` (_Writing) says that it is in. Returns (result, pasted):
        result is None on success or the dict to return (stopped); pasted
        says the clipboard did the work, keystrokes otherwise."""
        inp = get_input()
        stopped = {"status": "stopped", "action": action, "message": "Stopped by user"}
        if self._pastes(value):
            if self.stop_event and self.stop_event.is_set():
                return stopped, False
            try:
                inp.paste_text(value, writing.landed)
                writing.wait(True, self.stop_event, self.at_work)
                return None, True
            except PortalInputError as e:
                logger.info(f"paste unavailable ({e}); typing the value instead")
        if not inp.type_text(value, stop=self.stop_event):
            return stopped, False
        writing.wait(False, self.stop_event, self.at_work)
        return None, False

    def input(self, index, value, field=None):
        """Input text into element by index: click it, clear it, then insert
        the value whole through the clipboard (keystrokes only where a paste
        cannot land - see _pastes). `field`: the text field that has the
        cursor since the left_click right before this on the same element:
        it is not clicked again."""
        try:
            index = str(index)
            element_info, err = self._lookup(index, "input")
            if err:
                return err
            value = "" if value is None else str(value)

            # An Agent screen run: the same input there (_input_on_agent_screen).
            # It never falls through to the person's pointer and keyboard below.
            if self.agent_screen:
                return self._input_on_agent_screen(index, element_info, value, field)

            inp = get_input()
            if field is None:
                had = self.cursor_field()
                click_x, click_y = self._get_click_coords_for_element(element_info)
                self._press(element_info, click_x, click_y)
                field, lost = self._cursor_in(index, had)
                if lost:
                    return lost
            writing = _Writing(field, value, whole=True)

            # Select all and delete existing content (ctrl+a on Linux), the keys right after each other
            ctrl, a, backspace = map(keysym_for, ("ctrl", "a", "backspace"))
            try:
                for key, down in ((ctrl, True), (a, True), (a, False), (ctrl, False), (backspace, True), (backspace, False)):
                    inp.key(key, down)
            except PortalInputError:
                inp.release_all()        # no key stays down
                raise

            halted, pasted = self._type_value(value, "input", writing)
            if halted:
                return halted

            logger.info(f"{'Pasted' if pasted else 'Typed'} '{value}' into element {index}")

            return {
                "status": "success",
                "action": "input",
                "index": index,
                "value": value,
                "element_name": element_info.get('name', 'Unknown'),
                "message": "verify yourself using Raw Vision"
            }

        except PortalInputError as e:
            logger.error(f"Error inputting to element {index}: {e}")
            return {"status": "error", "action": "input", "index": index, "message": str(e)}
        except Exception as e:
            logger.error(f"Error inputting to element {index}: {str(e)}")
            return {"status": "error", "action": "input", "index": index, "message": str(e)}

    def typewrite(self, text):
        """Insert text at whatever holds focus (no element targeting): the
        value goes in whole through the clipboard, falling back to
        keystrokes in a terminal or wherever a paste cannot land (see
        _pastes)."""
        try:
            text = "" if text is None else str(text)

            # An Agent screen run: the same typing there (_typewrite_on_agent_screen).
            # It never falls through to the person's keyboard below.
            if self.agent_screen:
                return self._typewrite_on_agent_screen(text)

            halted, _ = self._type_value(text, "typewrite", _Writing(self.cursor_field(), text))
            if halted:
                logger.info("typewrite interrupted by stop_event")
                return halted

            logger.info(f"Canvas input: typed '{text}' ({len(text)} chars)")
            return {"status": "success", "action": "typewrite", "text": text,
                    "message": "verify yourself using visual"}

        except PortalInputError as e:
            logger.error(f"typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}
        except Exception as e:
            logger.error(f"typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}
