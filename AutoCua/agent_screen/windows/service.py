"""Agent screen on Windows: the second desktop the computer-use agent works on
when the chat box's picker says Agent screen (ui/chat_input/strip_picker.js).

This file only makes the Agent screen and keeps it. The second desktop is kept by
the app itself: Win_CUA.rs beside this file is a part of the app's Rust module
(AutoCua.agent_native.agent_screen). This file starts it once, starts a program
on it (`launch`), runs the shell tool's commands on it (`run`), lists the apps it
started that have a window there (`opened`), and
gives its pictures (`shot`, and `film` for the app's big
live view, with the agent's mouse drawn into it). No program is built or started for it: until 2026-11-27 one was,
Win_CUA.exe in the temp folder, and an antivirus took it for a threat. The
desktop is made on the first Agent screen run and lives as long as this app:
when the app ends, Windows ends every app on the second desktop with it. Stop
stops the agent, not the Agent screen.

What a tool does on the second desktop is not here. The tools of the Windows
controller hold that, under their check for the Agent screen (windows/controller:
service.py and hotkey/service.py), and the scan is the Windows
scanner's (AgentScreenScanner in windows/tree/element.py). They work there from a
thread of their own that joins the second desktop.
"""
import atexit
import ctypes
import io
import json
import logging
import math
import os
import threading
import time
from ctypes import wintypes

import psutil
import win32api
from PIL import Image, ImageChops, ImageFilter

try:
    # The extension is already loaded and fresh: the app built and imported it
    # at its start (computer/__init__.py).
    from ...agent_native import agent_screen as _desktop
except (ImportError, AttributeError) as _error:
    # The extension is loaded but was built before this code: it has no
    # agent_screen part, or an older one. An app that was open during an update
    # keeps the one it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: its "
        "'agent_screen' part (the Agent screen) is missing or older. "
        "Close every AutoCua window and start again.") from _error


# The film: the second desktop for the app's big live view (ui/service.py,
# /api/agent_screen/live), as the Mac's Agent screen gives it. Its pictures go out on a
# request of their own, as JPEG, as big as the view can show, between these
# two edges. No picture is taken for it while nobody watches. With a watcher,
# one is taken _FILM_PACE seconds after the one before, and it goes out only
# when it shows something new. The agent's mouse in it glows in a slow pulse,
# so something new goes out at least _GLOW_STEPS / _GLOW_CYCLE times a second
# (a watcher who left is only noticed when something is sent).
_FILM_EDGE = (640, 2560)
_FILM_QUALITY = 72
_FILM_PACE = 0.1

# The agent's mouse. Windows has one real pointer and it stays with you, on
# your desktop, so this one is only drawn, into the film's pictures: never into
# the model's picture (shot) and never into the scan, which reads windows. It
# is the arrow your own pointer turns into during a run (utils/agent_glow.py),
# which is the browser agent's, and it is on show from the start, in the
# middle of the screen. A click sends it to its point: it travels there in
# _MOUSE_TRAVEL seconds on the browser agent's curve (`.AutoCua-cursor` in
# browser/connector/glow/glow.css, cubic-bezier(0.22, 0.61, 0.36, 1): fast
# away, slow to land), then it presses: it shrinks toward its tip in the steps
# your own pointer takes when you press a button (agent_glow.CLICK_STEPS). The
# click goes out _MOUSE_PRESS seconds after the press began, while the arrow
# is down, and the arrow comes up again after it. So a click on the Agent screen
# waits half a second, whether anybody watches the film or not; Full control
# clicks at once. While it moves the film makes a picture every _MOUSE_PACE
# seconds, evenly (60 a second; one takes 2 to 9 ms), and the camera takes no
# picture of the desktop meanwhile, so nothing holds them up.
_MOUSE_TRAVEL = 0.35
_MOUSE_PRESS = 0.15
_MOUSE_EASE = (0.22, 0.61, 0.36, 1.0)
_MOUSE_PACE = 1.0 / 60.0

# Around the arrow in the film: a soft violet glow round its whole shape that
# pulses lightly, the line kept sharp and the inside dark. Drawn smaller than
# your screen, the arrow alone (the browser agent's, hollow, with only a dark
# shadow) looks muted; the glow and the dark inside let it stand out on any app.
_GLOW_RGB = (167, 139, 250)
_GLOW_RADIUS = 0.14      # the blur, as a part of the arrow picture's side
_GLOW_STRENGTH = 1.7     # how dense the light is next to the arrow (1: as the blur leaves it)
_GLOW_LOW = 0.6          # the pulse: the light at its lowest, against its highest
_GLOW_CYCLE = 2.0        # seconds of one pulse, from low to high and back
_GLOW_STEPS = 24         # pictures of one pulse
_INSIDE_RGBA = (14, 11, 26, 165)   # the arrow's inside: dark, a little see-through


logger = logging.getLogger(__name__)

# The second desktop's own wallpaper, so that nobody takes it for their own desktop (wallpaper in Win_CUA.rs).
_WALLPAPER = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir, os.pardir,
                                           "logo", "agent_screen_wallpaper.jpg"))


class AgentScreenError(RuntimeError):
    """Agent screen could not do what was asked; the words say why."""


def _ask(function, *args):
    """One call to the second desktop (agent_screen in Win_CUA.rs), its failure in Agent screen's own error."""
    try:
        return function(*args)
    except RuntimeError as e:
        raise AgentScreenError(str(e)) from None


# The second desktop's name (DESKTOP in Win_CUA.rs), and what lists its windows for `opened`.
_DESKTOP = "AutoCuaAgent"
_user32 = ctypes.WinDLL("user32", use_last_error=True)
_user32.OpenDesktopW.restype = wintypes.HANDLE
_user32.OpenDesktopW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
_EACH_WINDOW = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
_user32.EnumDesktopWindows.argtypes = [wintypes.HANDLE, _EACH_WINDOW, wintypes.LPARAM]
_user32.CloseDesktop.argtypes = [wintypes.HANDLE]
_user32.IsWindowVisible.argtypes = [wintypes.HWND]
_user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
_kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
_kernel32.OpenProcess.restype = wintypes.HANDLE
_kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
_kernel32.GetApplicationUserModelId.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.UINT), wintypes.LPWSTR]
_kernel32.CloseHandle.argtypes = [wintypes.HANDLE]


def _window_owners():
    """The process ids of the windows on show on the second desktop, minimized ones too. Asked by the
    desktop's handle, so from any thread: none has to join it. The app's own windows there are not an app
    that is open: the wallpaper, and push_screen's button."""
    desk = _user32.OpenDesktopW(_DESKTOP, 0, False, 0x0041)    # DESKTOP_READOBJECTS | DESKTOP_ENUMERATE
    if not desk:
        return set()
    owners = set()

    def each(hwnd, _):
        if _user32.IsWindowVisible(hwnd):
            pid = wintypes.DWORD()
            _user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value != os.getpid():
                owners.add(pid.value)
        return True

    try:
        _user32.EnumDesktopWindows(desk, _EACH_WINDOW(each), 0)
    finally:
        _user32.CloseDesktop(desk)
    return owners


# The second desktop's own Explorer (its wallpaper, started with it): not an app the agent opened.
_EXPLORER = os.path.normcase(os.path.join(os.environ.get("SystemRoot", r"C:\Windows"), "explorer.exe"))


def _described(pid, program):
    """An app's name as Windows shows it: a Store app's name in the Start menu ("Paint": its program file has
    no description), else its program's description ("Character Map"), else its file name."""
    process = _kernel32.OpenProcess(0x1000, False, pid)        # PROCESS_QUERY_LIMITED_INFORMATION
    if process:
        size = wintypes.UINT(256)
        app_id = ctypes.create_unicode_buffer(size.value)
        stored = _kernel32.GetApplicationUserModelId(process, ctypes.byref(size), app_id) == 0
        _kernel32.CloseHandle(process)
        if stored:
            import pythoncom                 # here, not at the top: only the list's own thread uses COM for it
            from win32com.shell import shell, shellcon
            try:
                pythoncom.CoInitialize()     # the app's web server asks from threads of its own
            except pythoncom.com_error:
                pass                         # COM is up on this thread already, the other way
            try:
                item = shell.SHCreateItemFromParsingName(f"shell:AppsFolder\\{app_id.value}", None,
                                                         shell.IID_IShellItem)
                return item.GetDisplayName(shellcon.SIGDN_NORMALDISPLAY)
            except pythoncom.com_error:
                pass
    try:
        language, page = win32api.GetFileVersionInfo(program, "\\VarFileInfo\\Translation")[0]
        name = win32api.GetFileVersionInfo(program, f"\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription")
        if name and name.strip():
            return name.strip()
    except Exception:
        pass
    return os.path.splitext(os.path.basename(program))[0]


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
    it is still on its way: the steps your own pointer takes when you press a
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


_ARROWS = {}


def _arrow(scale, zoom=1.0):
    """The agent's mouse for a picture `scale` times as big as the screen, as
    two pictures of one size: its glow at full light (how dense the light is
    at each pixel) and the arrow on its dark inside (see-through around it);
    and where its tip is in them. The arrow is a still picture of the one
    utils/agent_glow.py draws, in the size your own pointer has during a run;
    `zoom` below 1 is the arrow pressed, shrunk toward its tip, which stays on
    the same pixel."""
    from ...utils import agent_glow
    side = max(8, round(agent_glow.cursor_size() * scale))
    if (side, zoom) not in _ARROWS:
        # The arrow's whole shape (its line and what it holds), pressed as render_frame presses it.
        canvas = side * 4
        shape = agent_glow.stroke_mask(side, 4, filled=True)
        if zoom < 1.0:
            small = shape.resize((max(1, round(canvas * zoom)),) * 2, Image.Resampling.BOX)
            shape = Image.new("L", (canvas, canvas), 0)
            shape.paste(small, tuple(round(agent_glow.TIP[n] * canvas / agent_glow.VIEWBOX * (1.0 - zoom))
                                     for n in (0, 1)))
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
        body.alpha_composite(agent_glow.render_frame(side, 0.0, zoom=zoom), (pad, pad))
        tip = agent_glow.hotspot_for(side)
        _ARROWS[side, zoom] = (light, body, (tip[0] + pad, tip[1] + pad))
    return _ARROWS[side, zoom]


def _fit(picture, edge):
    """The picture, no wider or higher than `edge` pixels."""
    shrink = edge / max(picture.size)
    if shrink >= 1.0:
        return picture
    return picture.resize((max(1, int(picture.width * shrink)), max(1, int(picture.height * shrink))),
                          Image.Resampling.BILINEAR)


class AgentScreen:
    """The second desktop: its start, the programs on it, its pictures, and the
    agent's mouse in its film. Made on first use, and asked one thing at a
    time."""

    def __init__(self):
        self.screen = _ask(_desktop.start)   # where its picture sits on the screen: x0, y0, width, height
        try:
            _desktop.wallpaper(_WALLPAPER)
        except Exception as e:               # the Agent screen works the same with your own wallpaper
            logger.warning("Agent screen: its own wallpaper is not shown: %s", e)
        self._apps = []                      # (name, program file) of every app started here, in the order they came
        self._frame = None                   # the film: the newest picture taken for it
        self._came = threading.Condition()   # a picture came, or the mouse was sent somewhere: told to all who watch
        self._watchers = 0                   # how many watch the film now
        self._camera = None                  # the thread that takes the film's pictures, while someone watches
        self._pace = threading.Lock()        # the two above change together
        # The agent's mouse: the point of the screen it is at, or goes to. On show from the start, in the middle.
        self._pointer = (self.screen["x0"] + self.screen["width"] / 2.0,
                         self.screen["y0"] + self.screen["height"] / 2.0)
        self._travel = None                  # while it travels: (the point it set off from, when)
        self._down = None                    # while it presses: when it goes (or went) down
        self._up = None                      # while it comes up again: when it began to

    def alive(self):
        return _desktop.running()

    def shot(self):
        """Its picture, as an RGB image."""
        size = (self.screen["width"], self.screen["height"])
        return Image.frombytes("RGB", size, _ask(_desktop.shot), "raw", "BGRX")

    def launch(self, command, name=None):
        """Start a command line there: {"pid", "window", "exited"} (device_open in Win_CUA.rs). `name`, the
        app's name, goes in the list of what is open there (opened), with its program file: the command
        line's first part, in quotes when it holds a space."""
        started = json.loads(_ask(_desktop.launch, command))
        if name:
            program = command[1:command.find('"', 1)] if command.startswith('"') else command.split(" ")[0]
            self._apps.append((name, os.path.normcase(program)))
        return started

    def run(self, command, folder):
        """Run a PowerShell command there, in `folder`, as the shell tool runs one on your desktop: a program it
        starts opens on the second desktop, not on your screen, and ends with the Agent screen. The result the
        coder's sandbox gives, which the shell tool reads (run in Win_CUA.rs)."""
        return _ask(_desktop.run, command, folder)

    def opened(self):
        """What is open on the second desktop, for the list beside the app's big live view: the names of the
        apps started on it that have a window there, in the order they were started, each once, as the Mac's
        Agent screen gives them. A window of any process of the app's program file counts, not only of the one
        started: Notepad's starts a second Notepad that takes the window, and ends (measured). An app the
        shell started there (run) is named as Windows names it (_described) once its window is seen; the
        desktop's own Explorer is not listed."""
        shown = {}                           # program file -> a process of it with a window there
        for pid in _window_owners():
            try:
                shown[os.path.normcase(psutil.Process(pid).exe())] = pid
            except psutil.Error:
                pass                         # it has ended, or is not this user's to read
        known = {program for _, program in self._apps}
        for program in sorted(set(shown) - known - {_EXPLORER}):
            self._apps.append((_described(shown[program], program), program))
        names = []
        for name, program in list(self._apps):
            if program in shown and name not in names:
                names.append(name)
        return names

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
            if self._mouse()[2]:
                # The agent's mouse travels or presses: no picture of the desktop meanwhile. Taking one
                # holds Python up for a few milliseconds, and a new one costs the film a resize: the
                # film's pictures of the mouse would come unevenly.
                time.sleep(_MOUSE_PACE)
                continue
            try:
                pixels = _ask(_desktop.shot)
            except AgentScreenError:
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
            seen = small = None
            drawn = None                     # the mouse in the last picture made: (its point, its size, its glow)
            due = 0.0                        # when the next picture is to be made
            while self.alive():
                self._watched(0)             # the camera is gone while the desktop is up: a new one
                if self._mouse()[2]:
                    # It travels or presses: a picture every _MOUSE_PACE seconds, evenly. time.sleep keeps
                    # that to the millisecond; a wait on the condition goes by Windows' 15.6 ms ticks.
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
                    if frame is not seen:
                        seen, small = frame, None    # tried once, whatever comes of it
                        small = _fit(frame, edge)
                    if small is not None:
                        picture = small.copy()
                        try:
                            self._draw_mouse(picture, at, zoom, glow, small.width / frame.width)
                        except Exception:
                            pass             # a mouse that cannot be drawn must not cost the film
                        out = io.BytesIO()
                        # Colour at full size: at half, JPEG's usual way, the mouse's thin line goes grey.
                        picture.save(out, format="JPEG", quality=_FILM_QUALITY, subsampling=0)
                        sent = out.getvalue()
                except Exception:
                    pass                     # a picture that could not be made: the next one is tried
                drawn = (at, zoom, glow)
                if sent is not None:
                    yield sent
        finally:
            self._watched(-1)

    def mouse_to(self, x, y):
        """Send the agent's mouse to a point of the screen (the pixels a scan
        gives) and press it there, for a click: the film shows it travel there
        and go down. Gives the seconds until the click may go out, for the
        click to wait: then the arrow is down. It takes them whether anybody
        watches the film or not. Once the click is done (or did not happen),
        mouse_up() lets the arrow come up again."""
        with self._came:
            at, _, _ = self._mouse()
            now = time.monotonic()
            self._travel = (at, now)
            self._pointer = (float(x), float(y))
            self._down, self._up = now + _MOUSE_TRAVEL, None
            self._came.notify_all()
        return _MOUSE_TRAVEL + _MOUSE_PRESS

    def mouse_up(self):
        """The click is done, or did not happen: the agent's mouse comes up
        again. If its press had not begun yet, it just does not press."""
        with self._came:
            if self._down is not None:
                now = time.monotonic()
                self._up = now if now >= self._down else None
                self._down = None
                self._came.notify_all()

    def _mouse(self):
        """The agent's mouse at this moment: the point of the screen its tip is
        drawn at (on its way while it travels), its size (1 at rest, smaller
        while pressed) and whether it moves: it travels, goes down or comes
        up, or its press is still to come."""
        with self._came:
            now = time.monotonic()
            at, zoom, moves = self._pointer, 1.0, False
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
        """Draw the agent's mouse into a picture of the second desktop that is
        `scale` times as big as the screen: its tip at the point `at` of the
        screen, `zoom` times its size (below 1 while pressed), its glow at the
        share `glow` of its full light."""
        light, body, tip = _arrow(scale, zoom)
        place = (round((at[0] - self.screen["x0"]) * scale) - tip[0],
                 round((at[1] - self.screen["y0"]) * scale) - tip[1])
        picture.paste(Image.new("RGB", light.size, _GLOW_RGB), place, light.point(lambda a: int(a * glow)))
        picture.paste(body, place, body)


_one = None
_one_lock = threading.Lock()


def agent_screen():
    """This app's Agent screen, started on first use, and again if it ended."""
    global _one
    with _one_lock:
        if _one is None or not _one.alive():
            _one = AgentScreen()
        return _one


def running():
    """This app's Agent screen while it has one that is up, else None. Asking never
    makes one: for those who only watch (the app's big live view)."""
    one = _one
    return one if one is not None and one.alive() else None


def stop():
    """End every app on the second desktop and let it go. Folder windows there are
    closed first, as their Close button does (close_folders in Win_CUA.rs): one
    that is ended with the app instead stays in Windows' own list of folder
    windows as "opening", and that folder then does not open on your own desktop
    until Explorer starts again. So the app calls this as it closes
    (ui/service.py), and Python does at its exit."""
    global _one
    with _one_lock:
        _one = None
        _desktop.stop()


atexit.register(stop)
