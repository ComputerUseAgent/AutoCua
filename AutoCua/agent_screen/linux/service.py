"""The Linux Agent screen for the app: a screen of its own for the agent, with
no monitor, while the person keeps their own screen, pointer and keyboard.

This file only makes the Agent screen and keeps it, as the Mac's and the
Windows one do (agent_screen/mac/service.py, agent_screen/windows/service.py).
It is the first part: the screen (`AgentScreen`), its picture (`shot`) and what
a program needs to open on it (`environment`). Not here yet: the apps on it,
its film, and what the controller's tools do on it (clicks, keys, the scan).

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
    other programs. While nothing changes on it, it uses no processor time: in
    30 seconds it was not woken once (the numbers are in Linux_CUA.rs).
  - A GTK 3 window and GNOME Calculator (GTK 4) opened on it, and ended with
    it.
  - A second GNOME Shell with no monitor (gnome-shell --headless), which needs
    no install, was tried in its place: 270 MB by itself and 740 MB with the
    services its session starts, and it reports to the login manager of the
    person's own session. So the screen is an X server and nothing more.

It needs the distro's Xvfb package (Ubuntu and Debian: xvfb, 1 to 3 MB to
download), and nothing is fetched without the person's yes (see `_xvfb`): the
question is asked on the terminal, and Enter is no. By hand it is
`python -m AutoCua.agent_screen.linux.service`.

Xvfb ends when this app ends, however it ends: `stop` at Python's exit, and
Linux itself ends it when the app is killed (`keep` in Linux_CUA.rs). A
program on it loses its server then, and ends as any X program does.
"""

import atexit
import os
import shutil
import subprocess
import sys
import tempfile
import threading
from pathlib import Path
from urllib.parse import urlsplit

from PIL import Image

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


class AgentScreenError(RuntimeError):
    """The Agent screen could not do what was asked. The message says why,
    in words the model can read in a tool result."""


def _xvfb():
    """The path of Xvfb: the system's own when the distro's package is
    installed, else AutoCua's own copy of that package. With neither, the copy
    is fetched, and only after the person's yes (utils/consent.py: asked on the
    terminal, where Enter is no; with no terminal nothing is asked or fetched,
    and the line names FETCH).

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
    missing = "the Agent screen needs Xvfb, and it is not installed."
    install = next((line for program, line in _INSTALL if shutil.which(program)), "")
    by_hand = f"To install it: {install}" if install else "Install your distro's Xvfb package"
    apt, unpack = shutil.which("apt-get"), shutil.which("dpkg-deb")
    if not (apt and unpack):
        raise AgentScreenError(f"{missing} {by_hand}")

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
            raise AgentScreenError(f"{missing} {by_hand}")
    if not allow_download("Xvfb, the Agent screen's display program",
                          "your Linux's own packages" + (f" ({source})" if source else ""),
                          f"{size / 1e6:.1f} MB" if size else None, how=FETCH):
        raise AgentScreenError(f"{missing} It is downloaded only after a yes: `{FETCH}` on a terminal asks. {by_hand}")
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


class AgentScreen:
    """The Agent screen: its start, its picture and its end. The app has one
    (`agent_screen`): Rust keeps one Xvfb, and this is the hold on it."""

    def __init__(self):
        xvfb = _xvfb()
        try:
            made = _native.start(xvfb, *_SIZE)
        except RuntimeError as error:
            raise AgentScreenError(str(error)) from None
        self.display = made["display"]           # its name as an X display (":2")
        # Its place and size, as the Linux scanner's get_screen gives one: x, y, width, height.
        self.screen = {"x": 0, "y": 0, "width": made["width"], "height": made["height"]}
        self._key = made["key"]                  # the file that holds its key (see `write_key` in Linux_CUA.rs)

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
