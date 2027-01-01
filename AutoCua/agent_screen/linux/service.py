"""The Linux Agent screen for the app: a screen of its own for the agent, with
no monitor, while the person keeps their own screen, pointer and keyboard.

This file only makes the Agent screen and keeps it, as the Mac's and the
Windows one do (agent_screen/mac/service.py, agent_screen/windows/service.py):
the screen (`AgentScreen`), its wallpaper (the app's own picture, as on
Windows), its picture (`shot`), what a program needs to open
on it (`environment`), and its film for the app's big live view, with the
agent's mouse drawn into it (`film`). `mouse_to`, `mouse_drag_to` and
`mouse_up` are for the click tools, as on the Mac and Windows: a click sends
the agent's mouse to its point first. `hand_over` is for push_screen: while
the person has the screen, the film leaves the agent's mouse out and looks
at the screen more often. `windows` lists its windows for the
scan (AgentScreenScanner, in scan.py beside this file). Not here: what the
controller's tools do on it. That is theirs (linux/controller): the shell
opens apps on it (tool/shell.rs), left_click, right_click, input, typewrite,
scroll and hotkey click, type, scroll and press keys on it (service.py,
hotkey/service.py), screenshot saves an element's piece of its picture
(tool/screenshot.rs), switch_app brings one of its windows on top
(tool/switch_app.rs), and push_screen puts the person's own mouse and keys
on it for one thing they do there themselves (service.py).

The screen is Xvfb, the X server that keeps its screen in memory and shows it
on no monitor. It is a display server of its own, beside the person's desktop
(Wayland or X11, any desktop): a program started on it has its windows there
and nowhere else.
  - Shared with the person's desktop: the same user, files, internet and
    installed apps.
  - Its own: its windows, its focus, its pointer, its keyboard, its clipboard
    and its picture. The person's pointer and keyboard are another server's,
    so nothing done on it can move or take them.

Xvfb is started and kept by Rust, inside the app: Linux_CUA.rs beside this
file, a part of the app's one Rust module (AutoCua.agent_native.agent_screen),
as the Windows one is. No program is built for it at run time, and none runs
for it but Xvfb. Here are the parts Rust does not have: where Xvfb comes from
(`_xvfb`) and what Python hands to the rest of the app.

Seen on Ubuntu 26.04 (GNOME 50, Wayland), 2026-12-20:
  - It is up in about 0.1 seconds and holds 67 MB. Of that, 19 MB are its own
    alone (8 of them the picture itself); the rest is libraries it shares with
    other programs. Its wallpaper takes a quarter of a second more, once, and 8
    MB more in Xvfb. While nothing changes on it, it uses no processor time: in
    30 seconds it was not woken once (the numbers are in Linux_CUA.rs).
  - A GTK 3 window and GNOME Calculator (GTK 4) opened on it, and ended with
    it.
  - A second GNOME Shell with no monitor (gnome-shell --headless), which needs
    no install, was tried in its place: 270 MB by itself and 740 MB with the
    services its session starts, and it reports to the login manager of the
    person's own session. So the screen is an X server and nothing more.

It needs the distro's Xvfb package (Ubuntu and Debian: xvfb, 1 to 3 MB to
download), and nothing is fetched without the person's yes (see `_xvfb`): the
question is asked on the terminal, and Enter is no. The app asks it once at
its start, before the window opens (_offer_xvfb in ui/service.py). By hand it
is `python -m AutoCua.agent_screen.linux.service`.

Xvfb ends when this app ends, however it ends: `stop` at Python's exit, and
Linux itself ends it when the app is killed (`keep` in Linux_CUA.rs). A
program on it loses its server then, and ends as any X program does.
"""

import atexit
import io
import logging
import math
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from urllib.parse import urlsplit

from PIL import Image, ImageChops, ImageDraw, ImageFilter

from ...utils.consent import allow_download, can_ask
from ...utils.rust import ensure_built as _ensure_built

# A checkout builds or refreshes the extension with cargo. A pip wheel ships
# it prebuilt (no Cargo.toml in it), so cargo is never touched from a wheel.
_ensure_built()

try:
    from ...agent_native import agent_screen as _native
except (ImportError, AttributeError) as _error:
    # The extension is loaded but was built before this code: it has no
    # agent_screen part. An app that was open during an update keeps the one
    # it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: its "
        "'agent_screen' part (the Agent screen) is missing. "
        "Close every AutoCua window and start again.") from _error

# The screen's size in pixels, at 24 bits a pixel. Its pixels are held once, in
# its picture file: 4 bytes each, 8 MB at this size.
_SIZE = (1920, 1080)

logger = logging.getLogger(__name__)

# The Agent screen's own wallpaper, the app's picture, as on Windows (agent_screen/windows/service.py): so
# that nobody takes it for their own desktop. With none it is black, and the agent's mouse, dark inside, is
# lost on it.
_WALLPAPER = str(Path(__file__).resolve().parents[2] / "logo" / "agent_screen_wallpaper.jpg")

# What gets Xvfb by hand on a terminal, with its question: the line a run that
# cannot ask prints names it.
FETCH = "python -m AutoCua.agent_screen.linux.service"

# Seconds apt gets for the download, and dpkg for the unpack (seen: 0.4 and 0.1).
_FETCH_WAIT = 300

# The line that installs Xvfb for the whole system, by the package manager the
# distro has: for the words of an error. The first one found counts.
_INSTALL = (("apt-get", "sudo apt install xvfb"),
            ("dnf", "sudo dnf install xorg-x11-server-Xvfb"),
            ("pacman", "sudo pacman -S xorg-server-xvfb"),
            ("zypper", "sudo zypper install xorg-x11-server-Xvfb"))

# The film: the Agent screen for the app's big live view (ui/service.py,
# /api/agent_screen/live), as on the Mac and Windows: JPEG pictures, as big as
# the view can show, between these two edges. No program sends pictures here:
# while someone watches, the film asks at each step of the mouse's glow
# (below) whether the screen changed (`mark` in Linux_CUA.rs, far cheaper than
# a picture), and takes a new picture only then. With nobody watching, nothing
# runs for it. The agent's
# mouse in it glows in a slow pulse, so something new goes out at least
# _GLOW_STEPS / _GLOW_CYCLE times a second; while the screen and the mouse stay
# as they are, the pulse's pictures are made once and sent again.
_FILM_EDGE = (640, 2560)
_FILM_QUALITY = 72

# The agent's mouse, as on the Mac and Windows: this part is a copy of
# agent_screen/mac/service.py, itself a copy of the Windows one. The Agent
# screen has a pointer of its own, but it is never drawn (-nocursor in
# Linux_CUA.rs), so this one is only drawn, into the film's pictures: never
# into the model's picture (shot) and never into the scan. It is on show from
# the start, in the middle of the screen. A click sends it to its point: it
# travels there in _MOUSE_TRAVEL seconds on the browser agent's curve
# (`.AutoCua-cursor` in browser/connector/glow/glow.css,
# cubic-bezier(0.22, 0.61, 0.36, 1): fast away, slow to land), then it presses:
# it shrinks toward its tip in the steps a pointer takes when you press a button
# (agent_glow.CLICK_STEPS), and comes up again _MOUSE_PRESS seconds later. The
# click itself does not wait for it, as on the Mac: it goes out at once, and
# with several clicks in one step the arrow turns to the next point on its
# way. While it moves the film makes a picture every _MOUSE_PACE seconds.
_MOUSE_TRAVEL = 0.35
_MOUSE_PRESS = 0.15
_MOUSE_EASE = (0.22, 0.61, 0.36, 1.0)
_MOUSE_PACE = 1.0 / 60.0
# While the person has the screen (push_screen, `hand_over`), the film looks at
# it this many seconds apart, so what they do there shows soon. Their own
# pointer is over the film then, so the agent's mouse is left out of it.
_HANDED_PACE = 1.0 / 20.0

# Around the arrow: a soft violet glow round its whole shape that pulses lightly
# in the film, the line kept sharp and the inside dark, so it stands out on any
# app.
_GLOW_RGB = (167, 139, 250)
_GLOW_RADIUS = 0.14      # the blur, as a part of the arrow picture's side
_GLOW_STRENGTH = 1.7     # how dense the light is next to the arrow (1: as the blur leaves it)
_GLOW_LOW = 0.6          # the pulse: the light at its lowest, against its highest
_GLOW_CYCLE = 2.0        # seconds of one pulse, from low to high and back
_GLOW_STEPS = 24         # pictures of one pulse
_INSIDE_RGBA = (14, 11, 26, 165)   # the arrow's inside: dark, a little see-through

# The arrow is the one utils/agent_glow.py draws on Windows, which the Windows
# Agent screen shows: a picture _CURSOR_PIXELS wide with the arrow's 32-unit box
# 23 of them wide in its middle (the browser arrow's size) and a light black tint
# under it. On Linux, as on a Mac, agent_glow draws its arrow with no room round
# it and no tint, so the few lines that draw it are copied below (_outline,
# _mask, _line) with the Windows picture's two numbers. The arrow's own numbers
# (its path, line, colours and shadows) are agent_glow's.
_CURSOR_PIXELS = 40      # agent_glow.CURSOR_PX: the Windows picture on a 100% screen, as the Agent screen is
_VIEWBOX = 32.0 * _CURSOR_PIXELS / 23   # agent_glow.VIEWBOX on Windows: that picture in the arrow's units
_TINT_ALPHA = 0.10       # agent_glow.TINT_ALPHA on Windows


class AgentScreenError(RuntimeError):
    """The Agent screen could not do what was asked. The message says why,
    in words the model can read in a tool result."""


class XvfbMissing(AgentScreenError):
    """Xvfb is not installed and no download was tried: there was no yes to
    it, or this distro has no package that AutoCua can fetch."""


def _xvfb(fetch=True):
    """The path of Xvfb: the system's own when the distro's package is
    installed, else AutoCua's own copy of that package. With neither, the copy
    is fetched, and only after the person's yes (utils/consent.py: asked on the
    terminal, where Enter is no; with no terminal nothing is asked or fetched,
    and the line names FETCH). With `fetch` False nothing is asked or fetched
    either, and it gives None.

    The copy is the distro's own package: apt downloads and checks it as this
    user (`apt-get download`), and it is unpacked in AutoCua's cache folder,
    beside its Electron. So no password is asked and nothing of the system
    changes: taking the folder away takes it all back. Seen on Ubuntu 26.04:
    0.9 MB in 0.4 seconds, and every library Xvfb loads was there already
    (a desktop has them for its own X server; a copy that cannot run is not
    kept). The system does not update a copy. An installed package is looked
    for first, so `sudo apt install xvfb` takes its place from then on.

    Ubuntu, Debian and the distros made from them, which have apt. On another
    distro nothing is fetched: the error names its own install line."""
    found = shutil.which("Xvfb")
    if found:
        return found
    cache = (os.environ.get("XDG_CACHE_HOME") or "").strip()
    home = (Path(cache) if cache else Path.home() / ".cache") / "AutoCua" / "xvfb"
    own = home / "usr" / "bin" / "Xvfb"
    if own.is_file():
        return str(own)
    if not fetch:
        return None
    missing = "the Agent screen needs Xvfb, and it is not installed."
    install = next((line for program, line in _INSTALL if shutil.which(program)), "")
    by_hand = f"To install it: {install}" if install else "Install your distro's Xvfb package"
    apt, unpack = shutil.which("apt-get"), shutil.which("dpkg-deb")
    if not (apt and unpack):
        raise XvfbMissing(f"{missing} {by_hand}")

    def run(*command, folder=None):
        """A command's words when it went well, else the error with them."""
        try:
            done = subprocess.run(command, cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, text=True, errors="replace", timeout=_FETCH_WAIT)
        except (OSError, subprocess.SubprocessError) as error:
            raise AgentScreenError(f"Xvfb could not be fetched ({error}). {by_hand}") from None
        if done.returncode != 0:
            said = " ".join(done.stdout.split())[-300:] or f"{Path(command[0]).name} failed"
            raise AgentScreenError(f"Xvfb could not be fetched ({said}). {by_hand}")
        return done.stdout

    # What apt would download, for the question's words: apt is asked only
    # when somebody can answer (it takes a quarter of a second). Its line is
    # the address in quotes, the file's name, its size in bytes and its
    # checksum; apt's own notes (W: ...) may come before it. It is asked in
    # "/": in a folder that already holds the package it prints no line.
    source = size = None
    if can_ask():
        for line in run(apt, "--print-uris", "download", "xvfb", folder="/").splitlines():
            fields = line.split()
            if len(fields) > 2 and fields[0].startswith("'") and fields[2].isdigit():
                source, size = urlsplit(fields[0].strip("'")).hostname, int(fields[2])
                break
        else:
            raise XvfbMissing(f"{missing} {by_hand}")
    if not allow_download("Xvfb, the Agent screen's display program",
                          "your Linux's own packages" + (f" ({source})" if source else ""),
                          f"{size / 1e6:.1f} MB" if size else None, how=FETCH):
        raise XvfbMissing(f"{missing} It is downloaded only after a yes: `{FETCH}` on a terminal asks. {by_hand}")
    # Downloaded and unpacked under a name of its own, and moved into place at
    # the end: a copy that stopped half way is never taken for a whole one.
    staging = None
    try:
        home.parent.mkdir(parents=True, exist_ok=True)
        staging = Path(tempfile.mkdtemp(prefix="xvfb-", dir=home.parent))
        run(apt, "download", "xvfb", folder=staging)
        package = next(staging.glob("*.deb"), None)
        if package is None:
            raise AgentScreenError(f"Xvfb could not be fetched (apt left no package). {by_hand}")
        run(unpack, "-x", str(package), str(staging / "xvfb"))
        fetched = staging / "xvfb" / "usr" / "bin" / "Xvfb"
        if not fetched.is_file():
            raise AgentScreenError(f"Xvfb could not be fetched (the package holds no Xvfb). {by_hand}")
        # The copy runs on the system's own libraries, and a system with no X
        # server of its own may lack one. So it is run once, only to say how it
        # is used: one that cannot run here is not kept, and the error has its words.
        run(str(fetched), "-help")
        if not own.is_file():                    # another run of the app may have put its copy there meanwhile
            shutil.rmtree(home, ignore_errors=True)
            os.replace(staging / "xvfb", home)
    except OSError as error:
        raise AgentScreenError(f"Xvfb could not be fetched ({error}). {by_hand}") from None
    finally:
        if staging is not None:
            shutil.rmtree(staging, ignore_errors=True)
    return str(own)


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
    """The agent's mouse for a picture `scale` times as big as the screen, as
    two pictures of one size: its glow at full light (how dense the light is
    at each pixel) and the arrow on its dark inside (see-through around it);
    and where its tip is in them. `zoom` below 1 is the arrow pressed, shrunk
    toward its tip, which stays on the same pixel."""
    from ...utils import agent_glow
    side = max(8, round(_CURSOR_PIXELS * scale))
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


class AgentScreen:
    """The Agent screen: its start, its picture, its end, and the agent's
    mouse in its film. The app has one (`agent_screen`): Rust keeps one Xvfb,
    and this is the hold on it."""

    def __init__(self):
        xvfb = _xvfb()
        try:
            made = _native.start(xvfb, *_SIZE)
        except RuntimeError as error:
            raise AgentScreenError(str(error)) from None
        try:
            _native.wallpaper(_WALLPAPER)
        except RuntimeError as error:            # the Agent screen works the same on black
            logger.warning("Agent screen: its own wallpaper is not shown: %s", error)
        self.display = made["display"]           # its name as an X display (":2")
        # Its place and size, as the Linux scanner's get_screen gives one: x, y, width, height.
        self.screen = {"x": 0, "y": 0, "width": made["width"], "height": made["height"]}
        self._key = made["key"]                  # the file that holds its key (see `write_key` in Linux_CUA.rs)
        self._came = threading.Condition()       # the mouse was sent somewhere: told to all who watch
        # The agent's mouse: the point of the screen it is at, or goes to, in its pixels (as a scan
        # gives them). On show from the start, in the middle.
        self._pointer = (made["width"] / 2.0, made["height"] / 2.0)
        self._travel = None           # while it travels: (the point it set off from, when)
        self._down = None             # while it presses: when it goes (or went) down
        self._up = None               # while it comes up again: when it began to
        self._handed = False          # while the person has the screen (hand_over)

    def alive(self):
        """Whether this Agent screen is up: the one Rust keeps is this one, by
        its key file, whose folder has a name no other gets."""
        return _native.running() == self._key

    def environment(self):
        """What a program needs in its environment to open on the Agent screen:
        this app's own environment, changed for it. DISPLAY and XAUTHORITY name
        the screen and its key. On a Wayland desktop that is not enough: GTK
        tries Wayland first, and it reached the person's own display
        (wayland-0) even with WAYLAND_DISPLAY taken out, since that is the name
        a program asks for when it is given none (seen with GTK 3 and GTK 4, by
        the display they opened, with no window made). So the toolkits are told
        to use X, and then they open this screen (seen the same way, and with a
        GTK 3 window and GNOME Calculator on it). Qt is told the same way and
        was not tried: no Qt app was at hand. A program that asks for Wayland
        whatever it is told would still open on the person's screen."""
        environment = dict(os.environ)
        environment.pop("WAYLAND_DISPLAY", None)
        environment.update(DISPLAY=self.display, XAUTHORITY=self._key, XDG_SESSION_TYPE="x11",
                           GDK_BACKEND="x11", QT_QPA_PLATFORM="xcb")
        return environment

    def shot(self):
        """Its picture as it is now, as an RGB image (`picture` in
        Linux_CUA.rs): safe from any thread, and the Agent screen's own pointer
        is not in it."""
        if not self.alive():
            raise AgentScreenError("the Agent screen has ended")
        try:
            wide, high, pixels = _native.shot()
        except RuntimeError as error:
            raise AgentScreenError(str(error)) from None
        return Image.frombuffer("RGB", (wide, high), pixels, "raw", "RGB", 0, 1)

    def windows(self):
        """The windows on the Agent screen that are on show, bottom one first,
        for the scan (`windows` in Linux_CUA.rs): each {"id", "x", "y",
        "width", "height", "pid", "title", "popup", "owner"}, in the screen's
        pixels. pid is the process the window is of: the one X knows it by,
        else the one it says (None when neither is known). popup is True for
        a menu or tip. owner is the window it says it belongs to, as a dialog
        does (0: none). With no window manager on the screen, a window has no
        frame. An app's main window is as big as the screen (`fill_windows` in
        Linux_CUA.rs); a dialog is where its app put it."""
        if not self.alive():
            raise AgentScreenError("the Agent screen has ended")
        try:
            listed = _native.windows()
        except RuntimeError as error:
            raise AgentScreenError(str(error)) from None
        return [{"id": id_, "x": x, "y": y, "width": width, "height": height, "pid": pid, "title": title, "popup": popup,
                 "owner": owner}
                for id_, x, y, width, height, pid, title, popup, owner in listed]

    def film(self, edge):
        """The Agent screen as a film, for the app's big live view: its
        pictures as JPEG bytes, the newest right away and then each new one,
        no wider or higher than `edge` pixels, the agent's mouse drawn into
        them. While the mouse stands still the screen is looked at at each of
        its glow's steps, and a new picture is made only when something
        changed: the screen, the mouse, or the glow's step, whose pictures are
        kept while the screen and the mouse stay as they are. It ends with the
        Agent screen, or when the watcher closes it."""
        edge = min(max(int(edge), _FILM_EDGE[0]), _FILM_EDGE[1])
        small = None                         # the screen's last picture, made small
        shown = None                         # the screen's mark (Linux_CUA.rs) when that picture was taken
        drawn = None                         # the mouse in the last picture made: (its point, its size, its glow)
        made = {}                            # the glow's steps already made for what is on show: {glow: JPEG bytes}
        due = 0.0                            # when the next picture is to be made
        while self.alive():
            if self._mouse()[2]:
                # It travels or presses: a picture every _MOUSE_PACE seconds, evenly.
                time.sleep(max(0.0, due - time.monotonic()))
            else:
                with self._came:             # the glow's next step, or the mouse sent off first
                    self._came.wait(max(0.0, due - time.monotonic()))
            at, zoom, moves = self._mouse()
            glow, due = _glow(time.monotonic())
            if self._handed:
                # The person has the screen (hand_over): no agent's mouse, no glow, and a look
                # at the screen every _HANDED_PACE seconds.
                at, zoom, moves, glow, due = None, 1.0, False, 0.0, time.monotonic() + _HANDED_PACE
            frame = None                     # a new picture of the screen, when one is taken
            # The screen is looked at while the mouse stands still (that takes longer than the
            # mouse's pace, and its pictures would come unevenly), and for the first picture.
            if not moves or small is None:
                try:
                    mark = _native.mark()
                    if mark != shown or small is None:
                        # Its mark first, so a change while the picture is taken is not missed.
                        frame, shown = _native.shot(), mark   # (width, height, pixels)
                except RuntimeError:
                    break                    # it has ended
            if moves:
                due = time.monotonic() + _MOUSE_PACE
            if frame is None and (small is None or drawn == (at, zoom, glow)):
                continue                     # nothing new to show
            if frame is not None or drawn is None or drawn[:2] != (at, zoom):
                made.clear()                 # something else is on show
            sent = made.get(glow)
            try:
                if frame is not None:
                    wide, high, pixels = frame
                    frame = small = None     # the picture goes once it is made small
                    small = _fit(Image.frombuffer("RGB", (wide, high), pixels, "raw", "RGB", 0, 1), edge)
                    pixels = None
                if sent is None and small is not None:
                    picture = small.copy()
                    try:
                        self._draw_mouse(picture, at, zoom, glow, small.width / self.screen["width"])
                    except Exception:
                        pass                 # a mouse that cannot be drawn must not cost the film
                    sent = _jpeg(picture, _FILM_QUALITY)
                    if not moves:
                        made[glow] = sent
            except Exception:
                pass                         # a picture that could not be made: the next one is tried
            drawn = (at, zoom, glow)
            if sent is not None:
                yield sent

    def hand_over(self, on):
        """push_screen: the person has the Agent screen now (`on`), or has
        handed it back. While they have it, the film shows no agent's mouse,
        since their own pointer is over it, and looks at the screen every
        _HANDED_PACE seconds, so what they do there shows soon. The film
        hears of it at once."""
        with self._came:
            self._handed = bool(on)
            self._came.notify_all()

    def mouse_to(self, x, y, press=True):
        """Send the agent's mouse to a point of the screen (its pixels, as a
        scan gives them) and press it there, for a click: the film shows it
        travel there and go down. The click does not wait for it. Once the
        click is done (or did not happen), mouse_up() lets the arrow come up
        again. With `press` False it only travels there, for a scroll, and
        needs no mouse_up()."""
        with self._came:
            at, _, _ = self._mouse()
            now = time.monotonic()
            self._travel = (at, now) if at is not None else None
            self._pointer = (float(x), float(y))
            self._down, self._up = (now + _MOUSE_TRAVEL if press else None), None
            self._came.notify_all()

    def mouse_drag_to(self, x, y):
        """Send the agent's mouse, pressed by mouse_to(), on to another point
        with the press held, for a drag: the film shows it travel there
        down. Gives the seconds until it is there. mouse_up() lets it come up
        again."""
        with self._came:
            at, _, _ = self._mouse()
            now = time.monotonic()
            self._travel = (at, now) if at is not None else None
            self._pointer = (float(x), float(y))
            self._down = now                 # the button is down already, wherever the arrow is
            self._came.notify_all()
        return _MOUSE_TRAVEL

    def mouse_up(self, clicked):
        """The agent's mouse comes up again. The click (`clicked`: it was made)
        is done before the arrow is there: its press is still shown then, for
        _MOUSE_PRESS seconds. When the click did not happen, a press that has
        not begun yet is not shown."""
        with self._came:
            if self._down is not None:
                now = time.monotonic()
                if clicked:
                    self._up = max(now, self._down + _MOUSE_PRESS)
                else:
                    self._up = now if now >= self._down else None
                    self._down = None
                self._came.notify_all()

    def _mouse(self):
        """The agent's mouse at this moment: the point of the screen its tip
        is drawn at (on its way while it travels), its size (1 at rest,
        smaller while pressed) and whether it moves: it travels, goes down or
        comes up, or its press is still to come."""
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
            if self._down is not None and self._up is not None and now >= self._up:
                self._down = None                # it was down for as long as a press is shown
            if self._down is not None:
                if now < self._down:
                    moves = True                 # its press is still to come
                else:
                    zoom, going = _pressed(now - self._down, True)
                    moves = moves or going or self._up is not None
            elif self._up is not None:
                zoom, going = _pressed(now - self._up, False)
                if going:
                    moves = True
                else:
                    self._up = None              # it is up again
            return at, zoom, moves

    def _draw_mouse(self, picture, at, zoom, glow, scale):
        """Draw the agent's mouse into a picture of the screen `scale` times
        as big: its tip at the point `at`, `zoom` times its size (below 1
        while pressed), its glow at the share `glow` of its full light."""
        if at is None:
            return
        light, body, tip = _arrow(scale, zoom)
        corner = (round((at[0] - self.screen["x"]) * scale) - tip[0],
                  round((at[1] - self.screen["y"]) * scale) - tip[1])
        picture.paste(Image.new("RGB", light.size, _GLOW_RGB), corner, light.point(lambda a: int(a * glow)))
        picture.paste(body, corner, body)

    def stop(self):
        """End the Agent screen: Xvfb, and its folder. Safe twice. When Xvfb
        has ended by itself, its folder is still taken away. A newer screen,
        which has another key, is left alone."""
        if _native.running() in (None, self._key):
            _native.stop()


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
    makes one: for those who only watch."""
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


if __name__ == "__main__":
    # By hand, on a terminal (FETCH): Xvfb, fetched after its yes when it is
    # missing, and the Agent screen made once to see that it works. Exits 1
    # when it does not.
    try:
        screen = AgentScreen()
    except AgentScreenError as error:
        sys.exit(f"The Agent screen is not ready: {error}")
    print(f"The Agent screen works: {screen.screen['width']}x{screen.screen['height']} on display {screen.display}.")
    screen.stop()
