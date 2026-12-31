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

import logging
import select
import socket
import struct
import threading
import time
from collections import deque

from ..tree.element import (enable_screen_reader_flag, _get_fast, _bus_path_of,
                            get_screen, Gio, GLib)
from .tool.mouse_keyboard import (get_input, keysym_for, PortalInputError,
                                  BTN_LEFT, BTN_RIGHT, BUTTON_HOLD, CLICK_GAP,
                                  KEY_HOLD, TYPE_INTERVAL, PASTE_TIMEOUT,
                                  CLIPBOARD_MIMES)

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

# Below this many characters the keyboard finishes sooner than a paste, so a
# short value is typed. Measured in GNOME Text Editor on a GNOME 50 Wayland
# desktop: a paste costs a flat ~0.75 s at any length (one clipboard hand-off
# plus fixed settles), keystrokes 0.221 s + 43.7 ms per character. The two
# curves meet at 12.1 characters — 12 chars measured dead even, 14 already
# favours the paste.
KEYSTROKE_FASTER_BELOW = 12

# Apps that need slow character-by-character typing (the macOS controller's
# Terminal / iTerm2 rule, for the terminals GNOME and friends ship).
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
_AGENT_SCREEN_CLICK_TAKEN = 0.18     # input: seconds after the click before the text goes in (a page may open another box on the click)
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
    has for the person's (click, scroll, chord, tap, type_text, paste_text): one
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

    def click(self, x, y, button=_X_LEFT_BUTTON, count=1):
        """Move to (x, y) of the Agent screen, in its pixels, as the scan's
        boxes are, and click `count` times (2 = double, 3 = triple), at the
        paces PortalInput.click has. The window there gets the keyboard
        (give_keyboard)."""
        self._fake(_X_MOTION, 0, x, y)
        # The window there, of the root's own: the top one at the point. None over the wallpaper.
        window = struct.unpack_from("<I", self._ask(_x_request(_X_QUERY_POINTER, 0, struct.pack("<I", self.root))), 12)[0]
        if window:
            self.give_keyboard(window)
        global _agent_screen_seen
        _agent_screen_seen = frozenset(self._app_windows())      # what was on show when the click chose its window
        time.sleep(0.05)
        for i in range(max(1, count)):
            self._fake(_X_BUTTON_PRESS, button)
            time.sleep(BUTTON_HOLD)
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

    def _give_keys(self, coming):
        """Gives the keysyms of `coming` that have no key a key each, as many
        as there are keys for: a key that makes nothing is told to make the
        character, plain and with Shift, and keeps it, so the next text finds
        it there. When no key makes nothing any more, the keys given before
        are given again. The apps hear of it from X, and get a moment for it."""
        def given(makes):
            # A key given before: it makes one character no keyboard here has a key of its own for, and nothing else.
            return ((0xa0 <= makes[0] <= 0xff or _X_UNICODE <= makes[0] <= _X_UNICODE + 0x10ffff)
                    and all(other in (makes[0], 0) for other in makes))
        free = [at for at, makes in enumerate(self.keys) if not any(makes)]
        if not free:
            free = [at for at, makes in enumerate(self.keys) if given(makes)]
            time.sleep(_AGENT_SCREEN_NEW_KEY_REST)       # what was typed with them is read first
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

    def chord(self, modifiers, keysym):
        """Hold `modifiers` (keysyms), tap `keysym`, release in reverse, at
        the paces PortalInput.chord has. Shift is held too when the key makes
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
        rest = 0.02 if modifiers else 0.0
        for held in down:
            self._fake(_X_KEY_PRESS, held)
            time.sleep(rest)
        self._fake(_X_KEY_PRESS, key)
        time.sleep(KEY_HOLD)
        self._fake(_X_KEY_RELEASE, key)
        for held in reversed(down):
            time.sleep(rest)
            self._fake(_X_KEY_RELEASE, held)
        self.settle()

    def tap(self, keysym):
        self.chord((), keysym)

    def type_text(self, text, interval=TYPE_INTERVAL, stop=None):
        """One key press a character, one every `interval` seconds, as
        PortalInput.type_text types on the person's screen. A character the
        keyboard has no key for gets one first (_give_keys). False when
        `stop` (a threading.Event) fired part-way."""
        keysyms = [keysym for keysym in map(_x_keysym, text) if keysym]
        pause = max(0.0, interval - KEY_HOLD)
        for at, keysym in enumerate(keysyms):
            if stop is not None and stop.is_set():
                return False
            if self._key(keysym) is None:
                self._give_keys(keysyms[at:])
            self.tap(keysym)
            time.sleep(pause)
        return True

    # -- the clipboard

    def paste_text(self, text):
        """Insert `text` at the cursor verbatim, as PortalInput.paste_text
        does on the person's screen: the text is put on the Agent screen's
        own clipboard (a window of this connection that is never shown holds
        it), ctrl+v is pressed, and the app's questions for it are answered
        until it has collected the text. The clipboard is let go again after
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
            self.chord([keysym_for("ctrl")], keysym_for("v"))
            self._serve(text, data, clipboard, targets, kinds)
        finally:
            # The window goes, and the clipboard with it, whatever came of the paste.
            try:
                self._send(_x_request(_X_DESTROY_WINDOW, 0, struct.pack("<I", holder)))
                self.settle()
            except RuntimeError:
                pass

    def _serve(self, text, data, clipboard, targets, kinds):
        """Answers the questions for the clipboard's text until the app has
        collected it. An app asks first what it is offered as (TARGETS), then
        for the text as one of those; a kind it is not offered as is refused.
        Once the text is collected, questions are answered a little longer:
        the app may ask for it as a second kind."""
        names = dict(zip(kinds, CLIPBOARD_MIMES))
        until, collected = time.monotonic() + PASTE_TIMEOUT, False
        while True:
            event = self._event(until)
            if event is None or event[0] & 0x7f == _X_SELECTION_CLEAR:
                break                    # time is up, or another program took the clipboard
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


def _agent_screen_rest(seconds, stop):
    """Rests for `seconds`, in short steps: False when the run (`stop`, its
    threading.Event) was stopped first."""
    until = time.monotonic() + seconds
    while True:
        if stop is not None and stop.is_set():
            return False
        left = until - time.monotonic()
        if left <= 0:
            return True
        time.sleep(min(left, 0.02))


def _agent_screen_click(x, y, count=1, right=False, stop=None):
    """One click of left_click, right_click or input on the Agent screen: the
    agent's mouse of the app's live views travels to the point and goes down
    (AgentScreen.mouse_to says how long that takes, half a second, as on the
    Mac and Windows), the click goes out while it is down, and it comes up
    again, after a failure or a Stop too. False when the run was stopped
    before the click went out: nothing was sent then."""
    from ...agent_screen.linux.service import agent_screen
    screen = agent_screen()
    wait = screen.mouse_to(x, y)
    try:
        if not _agent_screen_rest(wait, stop):
            return False
        with _AgentScreenInput() as inp:
            inp.click(x, y, button=_X_RIGHT_BUTTON if right else _X_LEFT_BUTTON, count=count)
        return True
    finally:
        screen.mouse_up()


def _agent_screen_drag(x1, y1, x2, y2, stop=None):
    """One drag of ground_drag on the Agent screen: the agent's mouse of the
    app's live views travels to the first point and goes down, as for a click
    (_agent_screen_click). The Agent screen's own pointer presses there, and
    the two go on to the second point together, where the button comes up
    (_AgentScreenInput.drag). The agent's mouse comes up again after a
    failure or a Stop too. False when the run was stopped before the press
    went out: nothing was sent then."""
    from ...agent_screen.linux.service import agent_screen
    screen = agent_screen()
    wait = screen.mouse_to(x1, y1)
    try:
        if not _agent_screen_rest(wait, stop):
            return False
        with _AgentScreenInput() as inp:
            inp.drag(x1, y1, x2, y2, along=lambda: screen.mouse_drag_to(x2, y2))
        return True
    finally:
        screen.mouse_up()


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
            self.inp.type_text(text, 0)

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
        # An Agent screen run: left_click, right_click, input, scroll,
        # typewrite, ground_click and ground_drag work on the Agent screen
        # (agent_screen/linux/service.py), each by its Agent screen branch,
        # with the Agent screen's own pointer and keyboard (_AgentScreenInput
        # above). Off by default: the person's
        # own screen.
        # The controller view sets it from the run's `control`.
        self.agent_screen = False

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
    # Click coordinate calculation
    # ------------------------------------------------------------------

    def _get_click_coords_for_element(self, element_info):
        """The element's geometric center. That is the click point.

        Pure arithmetic on the rect the scanner already resolved — logical
        screen coordinates, offset-corrected — which is also what the
        annotated screenshot shows the model, so the click lands where the
        model was told the element is. Partially visible elements click the
        center of `visible_rect`, so the point is on the part actually on
        screen rather than the middle of a clipped box.
        """
        visibility = element_info.get('visibility', 'full')
        if visibility.startswith('partial'):
            rect = element_info.get('visible_rect') or element_info['rect']
        else:
            rect = element_info['rect']

        return (rect.left + (rect.right - rect.left) // 2,
                rect.top + (rect.bottom - rect.top) // 2)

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
        at the element's click point, `count` times. The agent's mouse in the
        app's live views travels to the point and presses, and the click goes
        out while it is down: a press of the Agent screen's own pointer
        (_agent_screen_click). The person's pointer does not move. A Stop
        meanwhile sends nothing."""
        x, y = self._get_click_coords_for_element(element_info)
        try:
            if not _agent_screen_click(int(x), int(y), count, right, self.stop_event):
                return {"status": "stopped", "action": action, "message": "Stopped by user"}
        except RuntimeError as e:
            logger.error(f"Agent screen: {action} failed for element {index}: {e}")
            return {"status": "error", "action": action, "index": index, "message": str(e)}
        time.sleep(1.0)

        logger.info(f"Agent screen: {action} element {index} at ({x}, {y})")
        return {"status": "success", "action": action, "index": index,
                "element_name": element_info.get('name', 'Unknown')}

    def _input_on_agent_screen(self, index, element_info, value):
        """An Agent screen run: input there, done as on the person's screen:
        the element is clicked, all its text is selected and deleted (ctrl+a,
        backspace), and the value goes in: pasted whole through the Agent
        screen's own clipboard, or typed key by key, by the rule of
        _type_value. A paste the app does not collect is typed. The person's
        pointer, keyboard and clipboard are not used (_AgentScreenInput)."""
        stopped = {"status": "stopped", "action": "input", "message": "Stopped by user"}
        x, y = self._get_click_coords_for_element(element_info)
        is_slow_app = any(app in self.application_name.lower()
                          for app in SLOW_TYPING_APPS)
        paste = '\n' in value or (not is_slow_app and (
            len(value) >= KEYSTROKE_FASTER_BELOW or not value.isascii()))
        try:
            if (not _agent_screen_click(int(x), int(y), 1, False, self.stop_event)
                    or not _agent_screen_rest(_AGENT_SCREEN_CLICK_TAKEN, self.stop_event)):
                return stopped
            with _AgentScreenInput() as inp:
                # Select all and delete existing content, as on the person's screen
                inp.chord([keysym_for("ctrl")], keysym_for("a"))
                time.sleep(0.05)
                inp.tap(keysym_for("backspace"))
                time.sleep(0.05)
                if self.stop_event and self.stop_event.is_set():
                    return stopped
                pasted = False
                if value and paste:
                    try:
                        inp.paste_text(value)
                        pasted = True
                    except RuntimeError as e:
                        logger.info(f"Agent screen: the paste did not go in ({e}); typing the value instead")
                if not pasted and not inp.type_text(value, interval=0.05 if is_slow_app else 0.04,
                                                    stop=self.stop_event):
                    return stopped
        except RuntimeError as e:
            logger.error(f"Agent screen: input failed for element {index}: {e}")
            return {"status": "error", "action": "input", "index": index, "message": str(e)}

        logger.info(f"Agent screen: {'pasted' if pasted else 'typed'} '{value}' into element {index}")
        # As on the person's screen: a paste has landed whole, keystrokes
        # need the per-character settle.
        time.sleep(0.5 if pasted else max(0.5, len(value) * 0.02))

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
        time.sleep(0.5)

        return {"status": "success", "action": "scroll", "index": index,
                "direction": direction, "element_name": element_info.get('name', 'Unknown')}

    def _typewrite_on_agent_screen(self, text):
        """An Agent screen run: typewrite there, done as on the person's
        screen: the text goes in where the cursor is, in the window that has
        the keyboard on the Agent screen (the one clicked last, or one that
        has opened in front since: keyboard_to_front, as for a hotkey). It is
        pasted whole through the Agent screen's own clipboard, or typed key
        by key, by the rule of _type_value. A paste the app does not collect
        is typed. The person's keyboard and clipboard are not used
        (_AgentScreenInput). After a Stop nothing more is sent."""
        stopped = {"status": "stopped", "action": "typewrite", "message": "Stopped by user"}
        is_slow_app = any(app in self.application_name.lower()
                          for app in SLOW_TYPING_APPS)
        paste = '\n' in text or (not is_slow_app and (
            len(text) >= KEYSTROKE_FASTER_BELOW or not text.isascii()))
        try:
            if self.stop_event and self.stop_event.is_set():
                logger.info("Agent screen: typewrite interrupted by stop_event")
                return stopped
            with _AgentScreenInput() as inp:
                if not inp.keyboard_to_front():
                    raise RuntimeError("no app has a window open on the Agent screen to type in: open one first")
                pasted = False
                if text and paste:
                    try:
                        inp.paste_text(text)
                        pasted = True
                    except RuntimeError as e:
                        logger.info(f"Agent screen: the paste did not go in ({e}); typing the text instead")
                if not pasted and not inp.type_text(text, interval=0.05 if is_slow_app else 0.04,
                                                    stop=self.stop_event):
                    logger.info("Agent screen: typewrite interrupted by stop_event")
                    return stopped
        except RuntimeError as e:
            logger.error(f"Agent screen: typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}
        time.sleep(0.22)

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
                    time.sleep(1.0)
                    logger.info(f"Activated element {index} (partial) via {why}")
                    return {"status": "success", "action": action, "index": index,
                            "element_name": name}
                logger.info(f"AT-SPI activation unavailable for element {index} ({why}), "
                            f"falling back to a pointer click")

            click_x, click_y = self._get_click_coords_for_element(element_info)
            try:
                get_input().click(click_x, click_y, button=BTN_LEFT, count=count)
            except PortalInputError as e:
                # No portal session (consent refused, no portal): an accessible
                # control can still be activated without a pointer.
                why = "not attempted (multi-click)"
                if count == 1:
                    ok, why = self._atspi_activate(element_info)
                    if ok:
                        time.sleep(1.0)
                        logger.info(f"Activated element {index} via {why} (portal: {e})")
                        return {"status": "success", "action": action, "index": index,
                                "element_name": name}
                logger.error(f"Pointer click failed for element {index}: {e}")
                return {"status": "error", "action": action, "index": index,
                        "message": f"{e} AT-SPI fallback: {why}."}
            time.sleep(1.0)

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
                get_input().click(click_x, click_y, button=BTN_RIGHT, count=1)
            except PortalInputError as e:
                logger.error(f"Right click failed for element {index}: {e}")
                return {"status": "error", "action": "right_click", "index": index,
                        "message": str(e)}
            time.sleep(1.0)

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
            if self.agent_screen:
                if not _agent_screen_click(at_x, at_y, clicks, right, self.stop_event):
                    return {"status": "stopped", **said, "message": "Stopped by user"}
            else:
                get_input().click(at_x, at_y, button=BTN_RIGHT if right else BTN_LEFT, count=clicks)
            logger.info(f"ground_click at ({at_x}, {at_y})")
            time.sleep(1.0)     # the same rest as after an element's click: what it set off has shown by the next look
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
            if self.agent_screen:
                if not _agent_screen_drag(*start, *end, self.stop_event):
                    return {"status": "stopped", **said, "message": "Stopped by user"}
            else:
                self._drag(*start, *end)
            logger.info(f"ground_drag from {start} to {end}")
            time.sleep(1.0)     # as after a click: what the drag set off has shown by the next look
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
            rect = element_info.get('visible_rect') or element_info['rect']

            center_x = rect.left + (rect.right - rect.left) // 2
            center_y = rect.top + (rect.bottom - rect.top) // 2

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
            time.sleep(0.5)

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
    #      ctrl+v (paste_text). The whole string lands at once — a field
    #      fills in well under a second instead of 40 ms per character —
    #      and auto-indenting editors (CodeMirror, Monaco) don't compound
    #      the indentation each Return would trigger.
    # BOTH typing tools insert. `input` targets an element it just clicked
    # and cleared; `typewrite` goes to whatever holds focus — and that is
    # the busier path, because the model's habit is left_click on a field
    # followed by typewrite rather than input (measured over a real run).
    # Leaving typewrite on keystrokes would have left the slow path in
    # charge of most typing.
    # Keystrokes are kept where they win or where a paste cannot land: a
    # SHORT ascii value (KEYSTROKE_FASTER_BELOW), a TERMINAL (ctrl+v is not
    # paste there — the SLOW_TYPING_APPS list), a session with no clipboard,
    # and a widget that never collects the paste. The last two fall back on
    # their own, so nothing regresses.

    def _type_value(self, value, action, insert=False):
        """Type or paste `value` into whatever has focus. Returns (result,
        pasted): result is None on success or the dict to return (stopped /
        error); pasted says the clipboard did the work, keystrokes otherwise.
        `insert` offers the clipboard for single-line text too (both typing
        tools pass it), subject to the length and terminal rules below; a
        multi-line value always takes the clipboard."""
        inp = get_input()
        is_slow_app = any(app in self.application_name.lower()
                          for app in SLOW_TYPING_APPS)
        # A multi-line value ALWAYS inserts: typing its Returns would make an
        # editor auto-indent and a terminal execute each line. Otherwise insert
        # only where it beats the keyboard — never in a terminal, and not for a
        # short value the keyboard finishes sooner. Non-ASCII always inserts
        # whatever its length: the keystroke path silently drops characters the
        # active layout has no key for (measured: ä ñ ö ü on a GB layout).
        paste_wins = insert and not is_slow_app and (
            len(value) >= KEYSTROKE_FASTER_BELOW or not value.isascii())
        if value and ('\n' in value or paste_wins):
            if self.stop_event and self.stop_event.is_set():
                return {"status": "stopped", "action": action, "message": "Stopped by user"}, False
            try:
                inp.paste_text(value)
                return None, True
            except PortalInputError as e:
                logger.info(f"paste unavailable ({e}); typing the value instead")
        interval = 0.05 if is_slow_app else 0.04
        if not inp.type_text(value, interval=interval, stop=self.stop_event):
            return {"status": "stopped", "action": action, "message": "Stopped by user"}, False
        return None, False

    def input(self, index, value):
        """Input text into element by index: click it, clear it, then insert
        the value whole through the clipboard (keystrokes only where a paste
        cannot land - see _type_value)."""
        try:
            index = str(index)
            element_info, err = self._lookup(index, "input")
            if err:
                return err
            value = "" if value is None else str(value)

            # An Agent screen run: the same input there (_input_on_agent_screen).
            # It never falls through to the person's pointer and keyboard below.
            if self.agent_screen:
                return self._input_on_agent_screen(index, element_info, value)

            click_x, click_y = self._get_click_coords_for_element(element_info)
            inp = get_input()
            inp.click(click_x, click_y, button=BTN_LEFT, count=1)
            time.sleep(0.1)

            # Select all and delete existing content (ctrl+a on Linux)
            inp.chord([keysym_for("ctrl")], keysym_for("a"))
            time.sleep(0.05)
            inp.tap(keysym_for("backspace"))
            time.sleep(0.05)

            halted, pasted = self._type_value(value, "input", insert=True)
            if halted:
                return halted

            logger.info(f"{'Pasted' if pasted else 'Typed'} '{value}' into element {index}")

            # A paste has already landed whole (paste_text waits for the app
            # to collect it); only keystrokes need the per-character settle.
            wait_time = 0.5 if pasted else max(0.5, len(value) * 0.02)
            time.sleep(wait_time)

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
        _type_value)."""
        try:
            text = "" if text is None else str(text)

            # An Agent screen run: the same typing there (_typewrite_on_agent_screen).
            # It never falls through to the person's keyboard below.
            if self.agent_screen:
                return self._typewrite_on_agent_screen(text)

            halted, _ = self._type_value(text, "typewrite", insert=True)
            if halted:
                logger.info("typewrite interrupted by stop_event")
                return halted
            time.sleep(0.22)

            logger.info(f"Canvas input: typed '{text}' ({len(text)} chars)")
            return {"status": "success", "action": "typewrite", "text": text,
                    "message": "verify yourself using visual"}

        except PortalInputError as e:
            logger.error(f"typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}
        except Exception as e:
            logger.error(f"typewrite failed: {e}")
            return {"status": "error", "action": "typewrite", "message": str(e)}
