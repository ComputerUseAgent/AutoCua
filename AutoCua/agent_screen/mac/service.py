"""The Mac's Agent screen for the app: the second display the agent works on, while
the person keeps the main screen, the pointer and the keyboard.

This file only makes the Agent screen and keeps it. The second display is
Mac_CUA.rs beside this file, one program: this file starts it once, in its
--serve mode, starts an app on it (`launch`), says which apps are open on it
(`opened`), gives its pictures (`picture`, `shot`, `watch` for the live view
in the app's screen box and `film` for the app's big live view) and passes an
order on to it (`ask`). The main screen stays the default: nothing here runs
unless a run was asked for the Agent screen.

What a tool does on the second display is not here. The tools of the Mac
controller hold that, under their check for an Agent screen run
(mac/controller/service.py), and the scan is the Mac scanner's
(AgentScreenScanner in mac/tree/element.py).

The program is built with rustc when it is missing or older than its sources
(about 2 seconds): Mac_CUA.rs, and the tools' file it takes in,
mac/controller/tool/agent_screen_tools.rs. It ends when this app ends, with every
app it started on the second display.

Two runs of the same program file at once get no pictures (Mac_CUA.rs says
why), so the app holds one AgentScreen and every tool shares it.
"""

import atexit
import base64
import io
import os
import queue
import shutil
import signal
import subprocess
import threading
import time
from pathlib import Path

from PIL import Image

_HERE = Path(__file__).resolve().parent
_SOURCE = _HERE / "Mac_CUA.rs"
# What the controller's tools do on the second display: Mac_CUA.rs takes this
# file in when it is built, so the program is as old as the older of the two.
_TOOLS = _HERE.parent.parent / "mac" / "controller" / "tool" / "agent_screen_tools.rs"
_PROGRAM = _HERE / "build" / "Mac_CUA"

# Seconds the start and a `run` may take before they count as lost. `run`
# waits for the app's first window inside the program (up to 10 s there).
_START_WAIT = 20
_RUN_WAIT = 40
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

# The film: the second display for the app's big live view (ui/service.py,
# /api/agent_screen/live). Its pictures go out on a request of their own, not on
# the UI's stream, so they can be bigger and come without a pause: as big as
# the view can show, between these two edges. While someone watches, the
# program takes its pictures faster than its quarter second (SIGUSR1 says so,
# SIGUSR2 takes it back: `WATCHED` in Mac_CUA.rs). With no new picture for
# _FILM_IDLE seconds the last one goes out again: a watcher who left is only
# noticed when something is sent.
_FILM_EDGE = (640, 2560)
_FILM_QUALITY = 72
_FILM_IDLE = 1.0


class AgentScreenError(RuntimeError):
    """The second display could not do what was asked. The message says why,
    in words the model can read in a tool result."""


def _jpeg(frame, edge, quality):
    """A picture of the second display (a BMP file's bytes) as JPEG bytes, no
    wider or higher than `edge` pixels."""
    picture = Image.open(io.BytesIO(frame)).convert("RGB")
    shrink = edge / max(picture.size)
    if shrink < 1.0:
        picture = picture.resize((max(1, int(picture.width * shrink)), max(1, int(picture.height * shrink))),
                                 Image.Resampling.BILINEAR)
    out = io.BytesIO()
    picture.save(out, format="JPEG", quality=quality)
    return out.getvalue()


def _build():
    """The program, built when it is missing or older than one of its two sources."""
    if _PROGRAM.exists() and _PROGRAM.stat().st_mtime >= max(_SOURCE.stat().st_mtime, _TOOLS.stat().st_mtime):
        return
    rustc = shutil.which("rustc") or str(Path.home() / ".cargo" / "bin" / "rustc")
    if not Path(rustc).exists():
        raise AgentScreenError("the second display is not built and rustc was not found to build it")
    _PROGRAM.parent.mkdir(exist_ok=True)
    built = subprocess.run([rustc, "--edition", "2021", "-O", str(_SOURCE), "-o", str(_PROGRAM)],
                           capture_output=True, text=True)
    if built.returncode != 0:
        raise AgentScreenError(f"the second display did not build: {built.stderr.strip()[-400:]}")


class AgentScreen:
    """The second display: its start, the apps on it, its pictures, and the
    pipe an order goes over."""

    def __init__(self):
        _build()
        self.place = None             # (x, y, width, height): where it is, in the points all screens share
        self._frame = None            # its newest picture, a BMP file's bytes
        self._said = []               # the last lines the program wrote for a person (its stderr)
        self._answers = queue.Queue() # the answers to the orders, in order
        self._placed = threading.Event()
        self._order = threading.Lock()  # one order at a time: an answer belongs to the order before it
        self._show = None             # the live view: what takes each new picture, or None
        self._new = threading.Event() # a picture came that the live view has not shown
        self._came = threading.Condition()  # a picture came: told to everyone who watches the film
        self._watchers = 0            # how many watch the film now
        self._apps = []               # (name, process id) of every app started here, in the order they came
        self._pace = threading.Lock() # the count above and the pace told to the program change together
        self._program = subprocess.Popen([str(_PROGRAM), "--serve"], stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        threading.Thread(target=self._read, daemon=True).start()
        threading.Thread(target=self._listen, daemon=True).start()
        threading.Thread(target=self._live, daemon=True).start()
        if not self._placed.wait(_START_WAIT):
            why = " ".join(self._said[-3:]) or "it said nothing"
            self.stop()
            raise AgentScreenError(f"the second display did not start: {why}")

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
        self._answers.put("error: the second display has ended")

    def _listen(self):
        """What the program says for a person, kept for an error's words."""
        for line in self._program.stderr:
            self._said.append(line.decode("utf-8", "replace").strip())
            del self._said[:-20]

    def _live(self):
        """The live view: each new picture goes to whoever watches, as the
        base64 JPEG the app's screen box takes. Only the newest is sent: one
        that came while another was on its way is skipped, so the view can
        fall behind by a picture but never queues them up. A new watcher gets
        the newest picture also when the one before it was shown that one
        already: the display may stand still for a long while (the next run's
        screen box stayed empty until its first click, seen 2026-11-29)."""
        shown = to = None
        while self.alive():
            self._new.wait(1.0)
            self._new.clear()
            frame, show = self._frame, self._show
            if show is None or frame is None or (frame is shown and show is to):
                continue
            shown, to = frame, show
            try:
                show(base64.b64encode(_jpeg(frame, _LIVE_EDGE, _LIVE_QUALITY)).decode("ascii"))
            except Exception:
                pass  # a picture that could not be shown: the next one is tried
            time.sleep(_LIVE_PAUSE)

    def watch(self, show):
        """Turn the live view on: `show` gets every new picture of the second
        display as a base64 JPEG, the newest one right away. None turns it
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
        """The second display as a film, for the app's big live view: its
        pictures as JPEG bytes, the newest right away and then each new one as
        it comes, no wider or higher than `edge` pixels. One that came while
        another was made is skipped, so the film never falls behind. It ends
        with the second display, or when the watcher closes it."""
        edge = min(max(int(edge), _FILM_EDGE[0]), _FILM_EDGE[1])
        self._watched(+1)
        try:
            seen = sent = None
            while self.alive():
                with self._came:
                    if self._frame is seen:
                        self._came.wait(_FILM_IDLE)
                    frame = self._frame
                if frame is not None and frame is not seen:
                    seen = frame
                    try:
                        sent = _jpeg(frame, edge, _FILM_QUALITY)
                    except Exception:
                        continue  # a picture that could not be made: the next one is tried
                if sent is not None:
                    yield sent
        finally:
            self._watched(-1)

    def alive(self):
        return self._program.poll() is None

    def ask(self, order, wait):
        """Pass one order on to the program and wait up to `wait` seconds for
        its answer: the words after "ok", or AgentScreenError with the reason.
        The orders themselves are the controller tools' (a click, typed text,
        the scan): this file only carries them."""
        with self._order:
            if not self.alive():
                raise AgentScreenError("the second display has ended")
            while not self._answers.empty():
                self._answers.get_nowait()
            try:
                self._program.stdin.write((order + "\n").encode("utf-8"))
                self._program.stdin.flush()
                answer = self._answers.get(timeout=wait)
            except (OSError, queue.Empty):
                raise AgentScreenError(f"the second display did not answer: {order.split()[0]}") from None
        if answer.startswith("ok"):
            return answer[2:].strip()
        raise AgentScreenError(answer.removeprefix("error:").strip())

    def launch(self, app):
        """Start an app on the second display, by its name or the path of its
        .app. Gives its process id."""
        pid = int(self.ask(f"run {app}", _RUN_WAIT).split()[1])
        if all(pid != known for _, known in self._apps):
            self._apps.append((Path(str(app)).name.removesuffix(".app") or str(app), pid))
        return pid

    def opened(self):
        """What is open on the second display: the names of the apps started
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
        """The newest picture of the second display, as a BMP file's bytes.
        None before the first one."""
        return self._frame

    def picture(self, wait=_FIRST_PICTURE_WAIT):
        """The newest picture of the second display as an image. The first one
        comes a moment after the display starts: it is waited for, up to
        `wait` seconds. None when there is still none then."""
        late = time.time() + wait
        while self._frame is None and self.alive() and time.time() < late:
            time.sleep(0.05)
        frame = self._frame
        return Image.open(io.BytesIO(frame)).convert("RGB") if frame else None

    def stop(self):
        """End the second display and every app on it."""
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
    """End the second display, when there is one."""
    global _one
    with _making:
        if _one is not None:
            _one.stop()
            _one = None


atexit.register(stop)
