"""AutoCua SB on Windows: the second desktop the computer-use agent works on
when the chat box's picker says AutoCua SB (ui/chat_input/sb_toggle.js).

This file only makes the sandbox and keeps it. The second desktop is kept by
the app itself: Win_CUA.rs beside this file is a part of the app's Rust module
(AutoCua.agent_native.cua_sandbox). This file starts it once, starts a program
on it (`launch`), gives its pictures (`shot`, and `film` for the app's big
live view, with the agent's mouse drawn into it) and passes an order on to it
(`ask`). No program is built or started for it: until 2026-11-27 one was,
Win_CUA.exe in the temp folder, and an antivirus took it for a threat. The
desktop is made on the first AutoCua SB run and lives as long as this app:
when the app ends, Windows ends every app on the second desktop with it. Stop
stops the agent, not the sandbox.

What a tool does on the second desktop is not here. The tools of the Windows
controller hold that, under their check for AutoCua SB (windows/controller:
service.py, hotkey/service.py, tool/open_app.py). What their orders do there
is windows/controller/tool/sandbox_tools.rs, which Win_CUA.rs takes in when
the module is built, and the scan is the Windows scanner's (SandboxScanner in
windows/tree/element.py).
"""
import io
import json
import threading
import time

from PIL import Image

try:
    # The extension is already loaded and fresh: the app built and imported it
    # at its start (computer/__init__.py).
    from ...agent_native import cua_sandbox as _desktop
    _desktop.order   # the line a tool's order goes over: a build from before 2026-12-04 has none
except (ImportError, AttributeError) as _error:
    # The extension is loaded but was built before this code: it has no
    # cua_sandbox part, or an older one. An app that was open during an update
    # keeps the one it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: its "
        "'cua_sandbox' part (AutoCua SB's second desktop) is missing or older. "
        "Close every AutoCua window and start again.") from _error


# The film: the second desktop for the app's big live view (ui/service.py,
# /api/sandbox/live), as the Mac's sandbox gives it. Its pictures go out on a
# request of their own, as JPEG, as big as the view can show, between these
# two edges. No picture is taken for it while nobody watches. With a watcher,
# one is taken _FILM_PACE seconds after the one before, and it goes out only
# when it shows something new. With nothing new for _FILM_IDLE seconds the
# last one goes out again: a watcher who left is only noticed when something
# is sent.
_FILM_EDGE = (640, 2560)
_FILM_QUALITY = 72
_FILM_IDLE = 1.0
_FILM_PACE = 0.1

# The agent's mouse. Windows has one real pointer and it stays with you, on
# your desktop, so this one is only drawn, into the film's pictures. It is the
# arrow your own pointer turns into during a run (utils/agent_glow.py), which
# is the browser agent's. It travels to a new point as that one does: the time
# and the curve are those of `.AutoCua-cursor` in
# browser/connector/glow/glow.css (transform 650ms
# cubic-bezier(0.22, 0.61, 0.36, 1)): fast away, slow to land. While it
# travels the film waits _MOUSE_PACE seconds from one picture to the next, so
# about 20 a second go out.
_MOUSE_TRAVEL = 0.65
_MOUSE_EASE = (0.22, 0.61, 0.36, 1.0)
_MOUSE_PACE = 0.04


class SandboxError(RuntimeError):
    """AutoCua SB could not do what was asked; the words say why."""


def _ask(function, *args):
    """One call to the second desktop (cua_sandbox in Win_CUA.rs), its failure in AutoCua SB's own error."""
    try:
        return function(*args)
    except RuntimeError as e:
        raise SandboxError(str(e)) from None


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


_ARROWS = {}


def _arrow(scale):
    """The agent's mouse for a picture `scale` times as big as the screen: the
    arrow as a see-through picture, and where its tip is in it. One still
    picture of the arrow utils/agent_glow.py draws, in the size your own
    pointer has during a run."""
    from ...utils import agent_glow
    side = max(8, round(agent_glow.cursor_size() * scale))
    if side not in _ARROWS:
        _ARROWS[side] = (agent_glow.render_frame(side, 0.0), agent_glow.hotspot_for(side))
    return _ARROWS[side]


def _fit(picture, edge):
    """The picture, no wider or higher than `edge` pixels."""
    shrink = edge / max(picture.size)
    if shrink >= 1.0:
        return picture
    return picture.resize((max(1, int(picture.width * shrink)), max(1, int(picture.height * shrink))),
                          Image.Resampling.BILINEAR)


class Sandbox:
    """The second desktop: its start, the programs on it, its pictures, and the
    line an order goes over. Made on first use, and asked one thing at a time."""

    def __init__(self):
        self.screen = _ask(_desktop.start)   # where its picture sits on the screen: x0, y0, width, height
        self._frame = None                   # the film: the newest picture taken for it
        self._came = threading.Condition()   # a picture came, or the mouse was sent somewhere: told to all who watch
        self._watchers = 0                   # how many watch the film now
        self._camera = None                  # the thread that takes the film's pictures, while someone watches
        self._pace = threading.Lock()        # the two above change together
        self._pointer = None                 # the agent's mouse: the point of the screen it is at, or goes to
        self._travel = None                  # while it travels: (the point it set off from, when)
        self._turn = 0                       # how many times it was sent somewhere

    def alive(self):
        return _desktop.running()

    def ask(self, order):
        """Pass one order on to the second desktop's thread and give its
        answer, as text: SandboxError with the reason when it could not be
        done. The orders themselves are the controller tools' (typed text, a
        key, the scan: `Tools::order` in windows/controller/tool/
        sandbox_tools.rs): this file only carries them."""
        return _ask(_desktop.order, order)

    def shot(self):
        """Its picture, as an RGB image."""
        size = (self.screen["width"], self.screen["height"])
        return Image.frombytes("RGB", size, _ask(_desktop.shot), "raw", "BGRX")

    def launch(self, command):
        """Start a command line there: {"pid", "window", "exited"} (device_open in Win_CUA.rs)."""
        return json.loads(_ask(_desktop.launch, command))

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
        size = (self.screen["width"], self.screen["height"])
        last = None
        while True:
            with self._pace:
                if self._watchers <= 0 or not self.alive():
                    self._camera = None
                    self._frame = None       # a later watcher's first picture is taken then, not now
                    return
            try:
                pixels = _ask(_desktop.shot)
            except SandboxError:
                pixels = None                # it has stopped, or did not answer: the next one is tried
            if pixels is not None and pixels != last:
                last = pixels
                frame = Image.frombytes("RGB", size, pixels, "raw", "BGRX")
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
            seen = small = sent = None
            shown = None                     # the mouse in the last picture made: (its turn, whether it stood)
            while self.alive():
                self._watched(0)             # the camera is gone while the desktop is up: a new one
                with self._came:
                    turn, at, travels = self._mouse()
                    if travels:
                        self._came.wait(_MOUSE_PACE)     # on its way: each picture shows it further
                    elif self._frame is None or (self._frame is seen and shown == (turn, True)):
                        self._came.wait(_FILM_IDLE)      # nothing new to show
                    frame = self._frame
                    turn, at, travels = self._mouse()
                if frame is None:
                    continue
                if frame is not seen or travels or shown != (turn, True):
                    try:
                        if frame is not seen:
                            seen, small = frame, None    # tried once, whatever comes of it
                            small = _fit(frame, edge)
                        if small is not None:
                            picture = small
                            if at is not None:
                                picture = small.copy()
                                try:
                                    self._draw_mouse(picture, at, small.width / frame.width)
                                except Exception:
                                    pass     # a mouse that cannot be drawn must not cost the film
                            out = io.BytesIO()
                            # Colour at full size: at half, JPEG's usual way, the mouse's thin line goes grey.
                            picture.save(out, format="JPEG", quality=_FILM_QUALITY, subsampling=0)
                            sent = out.getvalue()
                    except Exception:
                        pass                 # a picture that could not be made: the next one is tried
                    shown = (turn, not travels)
                if sent is not None:
                    yield sent
        finally:
            self._watched(-1)

    def mouse_to(self, x, y):
        """Send the agent's mouse to a point of the screen (the pixels a scan
        gives): the film shows it travel there. Gives the seconds its way
        takes, for whoever sent it to wait until it has arrived. That is 0
        when it does not travel but is there at once: nobody watches the film
        (a way nobody sees must not hold up the agent), it had no place yet
        (it comes from nowhere), or it is there already."""
        to = (float(x), float(y))
        with self._came:
            _, at, _ = self._mouse()
            travels = self._watchers > 0 and at is not None and max(abs(at[0] - to[0]), abs(at[1] - to[1])) >= 1.0
            self._travel = (at, time.monotonic()) if travels else None
            self._pointer = to
            self._turn += 1
            self._came.notify_all()
        return _MOUSE_TRAVEL if travels else 0.0

    def _mouse(self):
        """The agent's mouse at this moment: how many times it was sent
        somewhere, the point of the screen it is drawn at (on its way while it
        travels; None while it has no place) and whether it travels."""
        with self._came:
            to = self._pointer
            if to is not None and self._travel is not None:
                (x, y), since = self._travel
                part = (time.monotonic() - since) / _MOUSE_TRAVEL
                if part < 1.0:
                    done = _eased(part)
                    return self._turn, (x + (to[0] - x) * done, y + (to[1] - y) * done), True
                self._travel = None          # it has arrived
            return self._turn, to, False

    def _draw_mouse(self, picture, at, scale):
        """Draw the agent's mouse into a picture of the second desktop that is
        `scale` times as big as the screen, its tip at the point `at` of the
        screen."""
        arrow, tip = _arrow(scale)
        picture.paste(arrow, (round((at[0] - self.screen["x0"]) * scale) - tip[0],
                              round((at[1] - self.screen["y0"]) * scale) - tip[1]), arrow)


_one = None
_one_lock = threading.Lock()


def sandbox():
    """This app's sandbox, started on first use, and again if it ended."""
    global _one
    with _one_lock:
        if _one is None or not _one.alive():
            _one = Sandbox()
        return _one


def running():
    """This app's sandbox while it has one that is up, else None. Asking never
    makes one: for those who only watch (the app's big live view)."""
    one = _one
    return one if one is not None and one.alive() else None


def stop():
    """End every app on the second desktop and let it go. The app never calls
    this: its sandbox lives until the app itself ends. test.py beside this
    file does, when its window closes."""
    global _one
    with _one_lock:
        _one = None
        _desktop.stop()
