"""The Mac's Agent screen for the app: a display the agent works on, while
the person keeps the main screen, the pointer and the keyboard.

This file only makes the Agent screen and keeps it. The Agent screen is
Mac_CUA.rs beside this file, one program: this file starts it once, in its
--serve mode, starts an app on it (`launch`), says which apps are open on it
(`opened`), gives its pictures (`picture`, `shot`, `watch` for the live view
in the app's screen box and `film` for the app's big live view, with the
agent's mouse drawn into those two) and passes an order on to it (`ask`). The
main screen stays the default: nothing here runs unless a run was asked for
the Agent screen.

What a tool does on the Agent screen is not here: as on Windows, each tool
does it in its own file, under its check for an Agent screen run
(mac/controller/service.py, and the scan in mac/tree/element.py). `mouse_to`
and `mouse_up` are for the click: it sends the agent's mouse to its point
first, as on Windows.

The program is built with rustc when it is missing or older than Mac_CUA.rs
(about 2 seconds). It ends when this app ends, with every app it started on
the Agent screen.

Two runs of the same program file at once get no pictures (Mac_CUA.rs says
why), so the app holds one AgentScreen and every tool shares it.
"""

import atexit
import base64
import io
import math
import os
import queue
import shutil
import signal
import subprocess
import threading
import time
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

_HERE = Path(__file__).resolve().parent
_SOURCE = _HERE / "Mac_CUA.rs"
_PROGRAM = _HERE / "build" / "Mac_CUA"

# Seconds the start and a `run` may take before they count as lost. `run`
# waits for the app's first window inside the program (up to 10 s there).
# `apps` is answered at once.
_START_WAIT = 20
_RUN_WAIT = 40
_APPS_WAIT = 5
_EXCHANGE_WAIT = 40      # send, back, take: each window is put, looked for in macOS's list, and put again (Mac_CUA.rs)
_FIRST_PICTURE_WAIT = 5

# The live view: a picture for the app's screen box is made no wider or higher
# than _LIVE_EDGE pixels, at this JPEG quality, and two of them are at least
# _LIVE_PAUSE seconds apart. Kept small on purpose: a picture reaches the app's
# window as one script on the one stream that carries every update of the UI
# (ui/service.py, DesktopWindow), and the page runs them in order. At full
# size (270 KB of script each, 4 a second while an app opens) the tool chain
# waited behind them and the UI stuttered (seen by the owner, 2026-11-28).
_LIVE_EDGE = 960
_LIVE_QUALITY = 70
_LIVE_PAUSE = 0.4

# The film: the Agent screen for the app's big live view (ui/service.py,
# /api/agent_screen/live). Its pictures go out on a request of their own, not on
# the UI's stream, so they can be bigger and come without a pause: as big as
# the view can show, between these two edges. While someone watches, the
# program takes its pictures faster than its quarter second (SIGUSR1 says so,
# SIGUSR2 takes it back: `WATCHED` in Mac_CUA.rs). The agent's mouse in it
# glows in a slow pulse, so something new goes out at least _GLOW_STEPS /
# _GLOW_CYCLE times a second (a watcher who left is only noticed when
# something is sent).
_FILM_EDGE = (640, 2560)
_FILM_QUALITY = 72

# The agent's mouse, as on Windows: this part is a copy of agent_screen/windows/service.py.
# macOS has one real pointer and it stays with you, on your screen, so this one
# is only drawn, into the pictures of the two live views (the screen box and the
# film): never into the model's picture (picture, shot) and never into the
# scan. It is on show from the start, in the middle of the display. A click
# sends it to its point: it travels there in _MOUSE_TRAVEL seconds on the
# browser agent's curve (`.AutoCua-cursor` in browser/connector/glow/glow.css,
# cubic-bezier(0.22, 0.61, 0.36, 1): fast away, slow to land), then it presses:
# it shrinks toward its tip in the steps a pointer takes when you press a button
# (agent_glow.CLICK_STEPS). The click goes out _MOUSE_PRESS seconds after the
# press began, while the arrow is down, and the arrow comes up again after it.
# So a click on the Agent screen waits half a second, whether anybody watches
# or not. While it moves the film makes a picture every _MOUSE_PACE seconds.
_MOUSE_TRAVEL = 0.35
_MOUSE_PRESS = 0.15
_MOUSE_EASE = (0.22, 0.61, 0.36, 1.0)
_MOUSE_PACE = 1.0 / 60.0

# Around the arrow: a soft violet glow round its whole shape that pulses lightly
# in the film, the line kept sharp and the inside dark, so it stands out on any
# app. The screen box gets a picture only when something changed, so there the
# glow stays at its full light.
_GLOW_RGB = (167, 139, 250)
_GLOW_RADIUS = 0.14      # the blur, as a part of the arrow picture's side
_GLOW_STRENGTH = 1.7     # how dense the light is next to the arrow (1: as the blur leaves it)
_GLOW_LOW = 0.6          # the pulse: the light at its lowest, against its highest
_GLOW_CYCLE = 2.0        # seconds of one pulse, from low to high and back
_GLOW_STEPS = 24         # pictures of one pulse
_INSIDE_RGBA = (14, 11, 26, 165)   # the arrow's inside: dark, a little see-through

# The arrow is the one utils/agent_glow.py draws on Windows, which the Windows
# Agent screen shows: a picture _CURSOR_POINTS wide with the arrow's 32-unit box
# 23 of them wide in its middle (the browser arrow's size) and a light black tint
# under it. On a Mac agent_glow draws its arrow for the run recorder, with no
# room round it and no tint, so the few lines that draw it are copied below
# (_outline, _mask, _line) with the Windows picture's two numbers. The arrow's
# own numbers (its path, line, colours and shadows) are agent_glow's.
_CURSOR_POINTS = 40      # agent_glow.CURSOR_PX: the Windows picture on a 100% screen, here in points
_VIEWBOX = 32.0 * _CURSOR_POINTS / 23   # agent_glow.VIEWBOX on Windows: that picture in the arrow's units
_TINT_ALPHA = 0.10       # agent_glow.TINT_ALPHA on Windows


class AgentScreenError(RuntimeError):
    """The Agent screen could not do what was asked. The message says why,
    in words the model can read in a tool result."""


def _picture(frame):
    """A picture of the Agent screen (a BMP file's bytes) as an RGB image."""
    return Image.open(io.BytesIO(frame)).convert("RGB")


def _fit(picture, edge):
    """The picture, no wider or higher than `edge` pixels."""
    shrink = edge / max(picture.size)
    if shrink >= 1.0:
        return picture
    return picture.resize((max(1, int(picture.width * shrink)), max(1, int(picture.height * shrink))),
                          Image.Resampling.BILINEAR)


def _jpeg(picture, quality):
    """A picture as JPEG bytes. Colour at full size: at half, JPEG's usual
    way, the mouse's thin line goes grey."""
    out = io.BytesIO()
    picture.save(out, format="JPEG", quality=quality, subsampling=0)
    return out.getvalue()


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
    it is still on its way: the steps a pointer takes when you press a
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


_DRAWN = {}   # what drawing the arrow made once: its outline, and its masks and line pictures per size


def _outline():
    """The arrow in the Windows picture (_VIEWBOX units, the arrow's box in
    the middle): its outline, the tip of its ink, the way it points, and
    where its outline starts along that way and how far it reaches.
    agent_glow's own outline, moved by the room its picture has less than
    the Windows one."""
    if "outline" not in _DRAWN:
        from ...utils import agent_glow
        pad = (_VIEWBOX - agent_glow.VIEWBOX) / 2
        points = [(x + pad, y + pad) for x, y in agent_glow.OUTLINE]
        tip = (agent_glow.TIP[0] + pad, agent_glow.TIP[1] + pad)
        axis = (math.cos(math.radians(agent_glow.AXIS_DEG)), math.sin(math.radians(agent_glow.AXIS_DEG)))
        along = [x * axis[0] + y * axis[1] for x, y in points]
        _DRAWN["outline"] = (points, tip, axis, min(along), max(along) - min(along))
    return _DRAWN["outline"]


def _resample(pts, step):
    """Even out the spacing along the polyline so the stroke has no gaps
    (agent_glow._resample)."""
    out, carry = [pts[0]], 0.0
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        dx, dy = x1 - x0, y1 - y0
        seg = math.hypot(dx, dy)
        if seg == 0:
            continue
        d = step - carry
        while d < seg:
            out.append((x0 + dx * d / seg, y0 + dy * d / seg))
            d += step
        carry = (carry + seg) % step
    out.append(pts[-1])
    return out


def _mask(size, ss, width, filled=False):
    """The arrow's outline stroked `width` units wide, as an 8-bit mask of
    `size` * `ss` pixels a side; with filled, its inside as well
    (agent_glow.stroke_mask, in the Windows picture). The line is a disc of
    its width stamped along the outline."""
    key = ("mask", size, ss, width, filled)
    if key not in _DRAWN:
        points = _outline()[0]
        canvas = size * ss
        scale = canvas / _VIEWBOX
        r = width * scale / 2.0
        pts = _resample([(x * scale, y * scale) for x, y in points], max(0.4, r / 12.0))
        mask = Image.new("L", (canvas, canvas), 0)
        d = ImageDraw.Draw(mask)
        if filled:
            d.polygon(pts, fill=255)
        # Pillow fills from the pixel the box starts in to the pixel it ends in, both counted: a disc
        # one pixel wider than its box. Half a pixel off each side gives the disc its own width.
        h = r - 0.5
        for x, y in pts:
            d.ellipse((x - h, y - h, x + h, y + h), fill=255)
        _DRAWN[key] = mask
    return _DRAWN[key]


def _line(size, zoom=1.0):
    """The arrow's line over its shadows and its tint, `size` pixels a side
    (agent_glow.render_frame in the Windows picture, standing still: its
    colours as its cycle starts them). Made at 8 times that size and shrunk
    by plain averaging. `zoom` below 1 is the arrow pressed, shrunk toward
    its tip, which stays on the same pixel."""
    from ...utils import agent_glow
    ss = 8
    canvas = size * ss
    points, tip, axis, low, span = _outline()
    key = ("line", size)
    if key not in _DRAWN:
        scale = canvas / _VIEWBOX
        line = _mask(size, ss, agent_glow.STROKE)
        # The 3-stop gradient the way the arrow points, made at 64 pixels a side, then big.
        s0, s1, s2 = agent_glow.PALETTE
        n = 64
        colours = []
        for y in range(n):
            for x in range(n):
                p = (x / (n - 1) * _VIEWBOX) * axis[0] + (y / (n - 1) * _VIEWBOX) * axis[1]
                t = min(1.0, max(0.0, (p - low) / span))
                a, b, f = (s0, s1, t * 2) if t < 0.5 else (s1, s2, (t - 0.5) * 2)
                colours.append(tuple(round(a[k] + (b[k] - a[k]) * f) for k in range(3)))
        gradient = Image.new("RGB", (n, n))
        gradient.putdata(colours)
        layer = gradient.resize((canvas, canvas), Image.Resampling.BILINEAR).convert("RGBA")
        layer.putalpha(line)
        # What lies under the line, from the top down: the shadows, then the tint.
        under_it = []
        for spec in agent_glow.SHADOW_LAYERS:
            if len(spec) == 4:
                dx, dy, blur, alpha = spec
            else:                            # distance along the way the arrow points
                along, blur, alpha = spec
                dx, dy = along * axis[0], along * axis[1]
            haze = line.filter(ImageFilter.GaussianBlur(blur * scale)).point(lambda a, k=alpha: int(a * k))
            shifted = Image.new("L", (canvas, canvas), 0)
            shifted.paste(haze, (round(dx * scale), round(dy * scale)))
            under_it.append((agent_glow.SHADOW_RGB, shifted))
        soft = _mask(size, ss, agent_glow.TINT_LINE, filled=True).filter(
            ImageFilter.GaussianBlur(agent_glow.TINT_BLUR * scale))
        under_it.append(((0, 0, 0), soft.point(lambda a: int(a * _TINT_ALPHA))))
        for rgb, alpha in under_it:
            under = Image.new("RGBA", (canvas, canvas), rgb + (0,))
            under.putalpha(alpha)
            layer = Image.alpha_composite(under, layer)
        _DRAWN[key] = layer
    picture = _DRAWN[key]
    if zoom < 1.0:
        small = picture.resize((max(1, round(canvas * zoom)),) * 2, Image.Resampling.LANCZOS)
        picture = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
        picture.paste(small, (round(tip[0] * canvas / _VIEWBOX * (1 - zoom)),
                              round(tip[1] * canvas / _VIEWBOX * (1 - zoom))))
    # Plain averaging: a sharp filter rings beside the thin bright line and eats the tint under it.
    return picture.resize((size, size), Image.Resampling.BOX)


_ARROWS = {}


def _arrow(scale, zoom=1.0):
    """The agent's mouse for a picture with `scale` pixels a point of the
    display, as two pictures of one size: its glow at full light (how dense
    the light is at each pixel) and the arrow on its dark inside (see-through
    around it); and where its tip is in them. `zoom` below 1 is the arrow
    pressed, shrunk toward its tip, which stays on the same pixel."""
    from ...utils import agent_glow
    side = max(8, round(_CURSOR_POINTS * scale))
    if (side, zoom) not in _ARROWS:
        _, tip, _, _, _ = _outline()
        # The arrow's whole shape (its line and what it holds), pressed as _line presses it.
        canvas = side * 4
        shape = _mask(side, 4, agent_glow.STROKE, filled=True)
        if zoom < 1.0:
            small = shape.resize((max(1, round(canvas * zoom)),) * 2, Image.Resampling.BOX)
            shape = Image.new("L", (canvas, canvas), 0)
            shape.paste(small, tuple(round(tip[n] * canvas / _VIEWBOX * (1.0 - zoom)) for n in (0, 1)))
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
        body.alpha_composite(_line(side, zoom), (pad, pad))
        at = side / _VIEWBOX
        _ARROWS[side, zoom] = (light, body, (max(0, round(tip[0] * at)) + pad, max(0, round(tip[1] * at)) + pad))
    return _ARROWS[side, zoom]


def _build():
    """The program, built when it is missing or older than its source."""
    if _PROGRAM.exists() and _PROGRAM.stat().st_mtime >= _SOURCE.stat().st_mtime:
        return
    rustc = shutil.which("rustc") or str(Path.home() / ".cargo" / "bin" / "rustc")
    if not Path(rustc).exists():
        raise AgentScreenError("the Agent screen is not built and rustc was not found to build it")
    _PROGRAM.parent.mkdir(exist_ok=True)
    built = subprocess.run([rustc, "--edition", "2021", "-O", str(_SOURCE), "-o", str(_PROGRAM)],
                           capture_output=True, text=True)
    if built.returncode != 0:
        raise AgentScreenError(f"the Agent screen did not build: {built.stderr.strip()[-400:]}")


class AgentScreen:
    """The Agent screen: its start, the apps on it, its pictures, the pipe
    an order goes over, and the agent's mouse in its live views."""

    def __init__(self):
        _build()
        self.place = None             # (x, y, width, height): where it is, in the points all screens share
        self._frame = None            # its newest picture, a BMP file's bytes
        self._said = []               # the last lines the program wrote for a person (its stderr)
        self._answers = queue.Queue() # the answers to the orders, in order
        self._placed = threading.Event()
        self._order = threading.Lock()  # one order at a time: an answer belongs to the order before it
        self._show = None             # the live view: what takes each new picture, or None
        self._new = threading.Event() # a picture came, or the mouse moved, that the live view has not shown
        self._came = threading.Condition()  # a picture came, or the mouse was sent somewhere: told to all who watch
        self._watchers = 0            # how many watch the film now
        self._apps = []               # (name, process id) of every app started here, in the order they came
        self._groups = None           # the file of the shell commands' process groups the program was told (see `own`)
        self._lent = set()            # process ids of the person's apps lent to the agent (see `lend`)
        self._pace = threading.Lock() # the count above and the pace told to the program change together
        # The agent's mouse: the point of the display it is at, or goes to, in the points all screens share.
        # None until the display has its place; then in the middle.
        self._pointer = None
        self._travel = None           # while it travels: (the point it set off from, when)
        self._down = None             # while it presses: when it goes (or went) down
        self._up = None               # while it comes up again: when it began to
        self._program = subprocess.Popen([str(_PROGRAM), "--serve"], stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        threading.Thread(target=self._read, daemon=True).start()
        threading.Thread(target=self._listen, daemon=True).start()
        threading.Thread(target=self._live, daemon=True).start()
        if not self._placed.wait(_START_WAIT):
            why = " ".join(self._said[-3:]) or "it said nothing"
            self.stop()
            raise AgentScreenError(f"the Agent screen did not start: {why}")
        if self.place:
            x, y, wide, high = self.place
            with self._came:
                self._pointer = (x + wide / 2.0, y + high / 2.0)

    def _read(self):
        """The program's messages: a line "<kind> <bytes>", then that many bytes."""
        out = self._program.stdout
        while True:
            head = out.readline()
            if not head:
                break
            try:
                kind, size = head.decode("ascii").split()
                data = out.read(int(size))
            except ValueError:
                break
            if kind == "frame":
                self._frame = data
                self._new.set()
                with self._came:
                    self._came.notify_all()
            elif kind == "answer":
                self._answers.put(data.decode("utf-8", "replace"))
            elif kind == "place":
                try:
                    self.place = tuple(float(n) for n in data.decode("ascii").split())
                except ValueError:
                    self.place = None
                self._placed.set()
            elif kind == "note":
                self._said.append(data.decode("utf-8", "replace"))
        self._answers.put("error: the Agent screen has ended")

    def _listen(self):
        """What the program says for a person, kept for an error's words."""
        for line in self._program.stderr:
            self._said.append(line.decode("utf-8", "replace").strip())
            del self._said[:-20]

    def _live(self):
        """The live view: each new picture goes to whoever watches, as the
        base64 JPEG the app's screen box takes, with the agent's mouse drawn
        into it; a picture also goes when only the mouse moved. Its pictures
        are too far apart to show the mouse on its way, so while it travels or
        presses none goes, and the next one shows it where it came to rest.
        Only the newest is sent: one that came while another was on its way is
        skipped, so the view can fall behind by a picture but never queues
        them up. A new watcher gets the newest picture also when the one
        before it was shown that one already: the display may stand still for
        a long while (the next run's screen box stayed empty until its first
        click, seen 2026-11-29)."""
        shown = to = drawn = None
        while self.alive():
            self._new.wait(1.0)
            self._new.clear()
            frame, show = self._frame, self._show
            at, zoom, moves = self._mouse()
            if moves:
                self._new.set()   # looked at again in a moment
                time.sleep(_MOUSE_PACE)
                continue
            if show is None or frame is None or (frame is shown and show is to and drawn == (at, zoom)):
                continue
            shown, to, drawn = frame, show, (at, zoom)
            try:
                picture = _fit(_picture(frame), _LIVE_EDGE)
                try:
                    self._draw_mouse(picture, at, zoom, 1.0, picture.width / self.place[2])
                except Exception:
                    pass  # a mouse that cannot be drawn must not cost the view
                show(base64.b64encode(_jpeg(picture, _LIVE_QUALITY)).decode("ascii"))
            except Exception:
                pass  # a picture that could not be shown: the next one is tried
            time.sleep(_LIVE_PAUSE)

    def watch(self, show):
        """Turn the live view on: `show` gets every new picture of the Agent
        screen as a base64 JPEG, the newest one right away. None turns it
        off."""
        self._show = show
        self._new.set()

    def _watched(self, by):
        """One more (or one fewer) watches the film. From the first one on the
        program takes its pictures fast, after the last at its own pace again."""
        with self._pace:
            self._watchers += by
            try:
                self._program.send_signal(signal.SIGUSR1 if self._watchers > 0 else signal.SIGUSR2)
            except (OSError, ValueError):
                pass  # the program has ended

    def film(self, edge):
        """The Agent screen as a film, for the app's big live view: its
        pictures as JPEG bytes, the newest right away and then each new one as
        it comes, no wider or higher than `edge` pixels, the agent's mouse
        drawn into them. One that came while another was made is skipped, so
        the film never falls behind. It ends with the Agent screen, or when
        the watcher closes it."""
        edge = min(max(int(edge), _FILM_EDGE[0]), _FILM_EDGE[1])
        self._watched(+1)
        try:
            seen = small = None
            drawn = None                     # the mouse in the last picture made: (its point, its size, its glow)
            due = 0.0                        # when the next picture is to be made
            while self.alive():
                if self._mouse()[2]:
                    # It travels or presses: a picture every _MOUSE_PACE seconds, evenly.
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
                    # A new picture of the display is made small while the mouse stands still: that
                    # takes longer than the mouse's pace, and its pictures would come unevenly.
                    if frame is not seen and (small is None or not moves):
                        seen, small = frame, None    # tried once, whatever comes of it
                        small = _fit(_picture(frame), edge)
                    if small is not None:
                        picture = small.copy()
                        try:
                            self._draw_mouse(picture, at, zoom, glow, small.width / self.place[2])
                        except Exception:
                            pass             # a mouse that cannot be drawn must not cost the film
                        sent = _jpeg(picture, _FILM_QUALITY)
                except Exception:
                    pass                     # a picture that could not be made: the next one is tried
                drawn = (at, zoom, glow)
                if sent is not None:
                    yield sent
        finally:
            self._watched(-1)

    def mouse_to(self, x, y, press=True):
        """Send the agent's mouse to a point of the display (the points all
        screens share, as a scan gives them) and press it there, for a click:
        the live views show it travel there and go down. Gives the seconds
        until the click may go out, for the click to wait: then the arrow is
        down. It takes them whether anybody watches or not. Once the click is
        done (or did not happen), mouse_up() lets the arrow come up again.
        With `press` False it only travels there, for a scroll: the seconds
        are until it is there, and it needs no mouse_up()."""
        with self._came:
            at, _, _ = self._mouse()
            now = time.monotonic()
            self._travel = (at, now) if at is not None else None
            self._pointer = (float(x), float(y))
            self._down, self._up = (now + _MOUSE_TRAVEL if press else None), None
            self._came.notify_all()
        self._new.set()
        return _MOUSE_TRAVEL + (_MOUSE_PRESS if press else 0.0)

    def mouse_drag_to(self, x, y):
        """Send the agent's mouse, pressed by mouse_to(), on to another point
        with the press held, for a drag: the live views show it travel there
        down. Gives the seconds until it is there. mouse_up() lets it come up
        again."""
        with self._came:
            at, _, _ = self._mouse()
            self._travel = (at, time.monotonic()) if at is not None else None
            self._pointer = (float(x), float(y))
            self._came.notify_all()
        self._new.set()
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
        self._new.set()

    def _mouse(self):
        """The agent's mouse at this moment: the point of the display its tip
        is drawn at (on its way while it travels; None before the display has
        its place), its size (1 at rest, smaller while pressed) and whether it
        moves: it travels, goes down or comes up, or its press is still to
        come."""
        with self._came:
            now = time.monotonic()
            at, zoom, moves = self._pointer, 1.0, False
            if at is None:
                return at, zoom, moves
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
        """Draw the agent's mouse into a picture of the display that has
        `scale` pixels a point: its tip at the point `at`, `zoom` times its
        size (below 1 while pressed), its glow at the share `glow` of its full
        light."""
        if at is None:
            return
        light, body, tip = _arrow(scale, zoom)
        corner = (round((at[0] - self.place[0]) * scale) - tip[0],
                  round((at[1] - self.place[1]) * scale) - tip[1])
        picture.paste(Image.new("RGB", light.size, _GLOW_RGB), corner, light.point(lambda a: int(a * glow)))
        picture.paste(body, corner, body)

    def alive(self):
        return self._program.poll() is None

    def ask(self, order, wait):
        """Pass one order on to the program and wait up to `wait` seconds for
        its answer: the words after "ok", or AgentScreenError with the reason."""
        with self._order:
            if not self.alive():
                raise AgentScreenError("the Agent screen has ended")
            while not self._answers.empty():
                self._answers.get_nowait()
            try:
                self._program.stdin.write((order + "\n").encode("utf-8"))
                self._program.stdin.flush()
                answer = self._answers.get(timeout=wait)
            except (OSError, queue.Empty):
                raise AgentScreenError(f"the Agent screen did not answer: {order.split()[0]}") from None
        if answer.startswith("ok"):
            return answer[2:].strip()
        raise AgentScreenError(answer.removeprefix("error:").strip())

    def launch(self, app):
        """Start an app on the Agent screen, by its name or the path of its
        .app. Gives its process id."""
        pid = int(self.ask(f"run {app}", _RUN_WAIT).split()[1])
        if all(pid != known for _, known in self._apps):
            self._apps.append((Path(str(app)).name.removesuffix(".app") or str(app), pid))
        return pid

    def open(self, app=None, bundle=None, files=(), links=(), words=(), new_copy=False, text=False):
        """Open files and links with an app on the Agent screen (the order
        `open` of Mac_CUA.rs). The app is given by its name or the path of
        its .app, by its bundle id, or as the one that edits plain text
        (`text`); with none of the three it is the app macOS opens the first
        file or link with. An app that runs there already takes them and
        gets no second copy, unless `new_copy`. `words` go to the app's
        start. Gives the app's process id and its name."""
        def field(letter, value):
            return f"{letter}={str(value).encode('utf-8', 'replace').hex()}"
        fields = ([field("a", app)] if app else []) + ([field("b", bundle)] if bundle else [])
        fields += [field("f", one) for one in files] + [field("u", one) for one in links]
        fields += [field("w", one) for one in words]
        fields += (["t=1"] if text else []) + (["n=1"] if new_copy else [])
        answer = self.ask("open " + " ".join(fields), _RUN_WAIT).split(None, 2)
        pid, name = int(answer[1]), (answer[2] if len(answer) > 2 else "")
        if all(pid != known for _, known in self._apps):
            self._apps.append((name or Path(str(app or "")).name.removesuffix(".app"), pid))
        return pid, name

    def own(self, groups):
        """Tell the program the file the shell tool writes the process group
        of each of its commands to (the order `groups` of Mac_CUA.rs). What
        such a command starts by itself (a program run by its path, a window
        a script makes) is then the agent's too: its windows are moved onto
        the Agent screen and it ends with it. The program is told once and
        reads the file as it grows."""
        groups = str(groups)
        if self._groups != groups:
            self.ask("groups " + groups.encode("utf-8", "replace").hex(), _APPS_WAIT)
            self._groups = groups

    def others(self, pid):
        """The copies of an app of the Agent screen (by its process id there)
        that run and are not the agent's: the person's own. The program gives
        their process ids (the order `copies` of Mac_CUA.rs). A script that
        names the app cannot say which copy it means, so the shell tool runs
        none for it while there is one (mac/controller/tool/shell.rs)."""
        return [int(other) for other in self.ask(f"copies {int(pid)}", _APPS_WAIT).split()[1:]]

    def pids(self):
        """The process ids of the agent's apps on the Agent screen that still
        run: the only processes the scan of it reads (mac/tree/element.py),
        and the only ones the screen tools act on there. Those started on it,
        which the program gives (it knows an app by its id and the moment it
        was born, so a later process that macOS gave an ended app's id is not
        one of them), and the person's apps lent to the agent (`lend`)."""
        try:
            return {int(pid) for pid in self.ask("apps", _APPS_WAIT).split()[1:]} | self.lent()
        except AgentScreenError:
            return set()  # it has ended, its apps with it, or it does not answer: no app is read

    def hold(self):
        """A command the person allowed starts (the agent's request_access,
        mac/controller/view.py): the program leaves the windows of the
        person's apps on the Agent screen alone until `lend`, so what the
        command puts there is not sent back first (the order `hold`)."""
        self.ask("hold", _APPS_WAIT)

    def lend(self):
        """That command has ended: the person's apps with a window on the
        Agent screen now are lent to the agent, in place of those lent before
        (the order `lend`). Their windows there stay there, and `pids` gives
        them with the agent's own apps. Gives their process ids."""
        self._lent = {int(pid) for pid in self.ask("lend", _APPS_WAIT).split()[1:]}
        return set(self._lent)

    def give_back(self):
        """Every loan ends (the order `give_back`): the program puts the lent
        windows back on the person's screen, where they were."""
        self._lent = set()
        self.ask("give_back", _APPS_WAIT)

    def send(self, pid):
        """An app of the Agent screen goes to the person's screen with every
        window it has there (the order `send`, for the agent's app_exchange,
        mac/controller/view.py). One the agent started is theirs to work in
        until `back`: gives "sent". One of theirs that was lent goes back where
        it was and is lent no longer: gives "returned". The program checks
        each window by macOS's own list; one that will not go is put back, and
        the reason comes as AgentScreenError."""
        kind = (self.ask(f"send {int(pid)}", _EXCHANGE_WAIT).split() or [""])[0]
        if kind == "returned":
            self._lent.discard(int(pid))
        return kind

    def back(self, pid):
        """The app that was sent comes back onto the Agent screen, each window
        where it was (the order `back`). Gives how many windows came; None
        when the app has ended meanwhile."""
        words = self.ask(f"back {int(pid)}", _EXCHANGE_WAIT).split()
        if words[1:2] == ["gone"]:
            return None
        return int(words[1]) if len(words) > 1 and words[1].isdigit() else 0

    def take(self, window):
        """A window of an app of the person's, by its id in macOS's list, comes
        onto the Agent screen, and its app is lent to the agent as `lend`
        lends (the order `take`). Gives the lent apps' process ids."""
        self._lent = {int(pid) for pid in self.ask(f"take {int(window)}", _EXCHANGE_WAIT).split()[1:]}
        return set(self._lent)

    def lent(self):
        """The process ids of the person's apps lent to the agent that still run."""
        here = set()
        for pid in self._lent:
            try:
                os.kill(pid, 0)  # sends nothing: only asks whether the process is there
            except ProcessLookupError:
                continue         # it has ended
            except OSError:
                pass             # it is there, and not this user's to signal
            here.add(pid)
        return here

    def opened(self):
        """What is open on the Agent screen: the names of the apps started
        on it that still run, in the order they were started, each once."""
        names = []
        for name, pid in list(self._apps):
            try:
                os.kill(pid, 0)  # sends nothing: only asks whether the process is there
            except ProcessLookupError:
                continue         # it has ended
            except OSError:
                pass             # it is there, and not this user's to signal
            if name not in names:
                names.append(name)
        return names

    def shot(self):
        """The newest picture of the Agent screen, as a BMP file's bytes.
        None before the first one."""
        return self._frame

    def picture(self, wait=_FIRST_PICTURE_WAIT):
        """The newest picture of the Agent screen as an image. The first one
        comes a moment after the display starts: it is waited for, up to
        `wait` seconds. None when there is still none then."""
        late = time.time() + wait
        while self._frame is None and self.alive() and time.time() < late:
            time.sleep(0.05)
        frame = self._frame
        return _picture(frame) if frame else None

    def stop(self):
        """End the Agent screen and every app on it."""
        self._show = None
        try:
            self._program.stdin.close()
            self._program.wait(timeout=10)
        except (OSError, subprocess.TimeoutExpired):
            self._program.kill()


_one = None
_making = threading.Lock()


def agent_screen():
    """The app's one AgentScreen: made on first use, and again when it has ended."""
    global _one
    with _making:
        if _one is None or not _one.alive():
            _one = AgentScreen()
        return _one


def running():
    """The app's AgentScreen while it has one that runs, else None. Asking never
    makes one: for those who only watch (the app's big live view)."""
    one = _one
    return one if one is not None and one.alive() else None


def stop():
    """End the Agent screen, when there is one."""
    global _one
    with _making:
        if _one is not None:
            _one.stop()
            _one = None


atexit.register(stop)
