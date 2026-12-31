"""The scan of the Linux Agent screen: AgentScreenScanner is the Linux scanner
(linux/tree/element.py) run on the Agent screen in place of the person's own
screen. The app picks it when a run's control is "agent_screen", and
UIElementScanner otherwise (computer/service.rs), as on the Mac and Windows.

The walk, the tree, the numbered boxes and the picture for the model are
element.py's own, unchanged. Only three things are the Agent screen's: the
screen, its picture, and the window read (prepare_agent_screen_scan). element.py
has a switch for each and nothing more: the scanner's get_screen,
take_screenshot and prepare_scan, and in the ctx made here `no_shell` (the
person's top bar and dock are not read), `place` (where an app's other
windows are) and `popups` (the X windows its open menus can be in).

The Agent screen (service.py) is an X server of its own (Xvfb) with no window
manager. Its apps are on the person's accessibility bus, beside the person's
own apps, and are told apart by process: X says which process each window there
is of (see AgentScreen.windows). X also says where each window is, so its
windows are the actors, in place of GNOME Shell's on the person's screen.

The scanner also lists the app windows there for the agent, as <switch_app>
(switch_app_text): with no window manager nothing but the switch_app tool
(linux/controller/tool/switch_app.rs) brings a window on top of another."""
import json
import os
import time

from ...linux.tree import element
from .service import agent_screen


def _frame_of(app, actor):
    """(window, frame) of `app` (AT-SPI) for the X window `actor`: of the app's
    windows on show, the one of its size (GTK 3 and GTK 4 give the X window's
    own), its title breaking a tie, then keyboard focus. None when none has its
    size or its title. Chrome's can be a pixel short of it, and the titles
    differ while a page comes in: up to 2 px off counts too, after the title."""
    best, best_score = None, (False, False, False, False)
    for win in element.iter_children(app):
        states = element.acc_states(win)
        if states is None or not states.contains(element._STATE.SHOWING):
            continue
        frame = element.acc_extents(win)
        if not frame:
            continue
        off = max(abs(frame["width"] - actor["width"]), abs(frame["height"] - actor["height"]))
        score = (off == 0,
                 bool(actor["title"]) and element._safe_name(win) == actor["title"],
                 off <= 2,
                 states.contains(element._STATE.ACTIVE))
        if any(score[:3]) and score > best_score:
            best, best_score = (win, frame), score
    return best


def _line(pid):
    """`pid` and the processes above it, nearest first."""
    line = []
    while pid and pid not in line and len(line) < 64:
        line.append(pid)
        try:
            with open(f"/proc/{pid}/stat") as f:
                stat = f.read()
            pid = int(stat[stat.rindex(")") + 2:].split()[1])
        except (OSError, ValueError, IndexError):
            break
    return line


def _kin(pid, others):
    """Of `others` ((pid, app): apps on the accessibility bus that no window
    is of by its process), those kin to the process `pid`, nearest first:
    their process and `pid` have a process above them in common that is not
    this app's own, nor above it (apps it starts, and the person's, share
    only those). An app in a sandbox of its own (Flatpak) is on the bus
    through a process beside it (xdg-dbus-proxy), both under the sandbox's."""
    mine = set(_line(os.getpid()))
    up = {p: n for n, p in enumerate(_line(pid))}
    kin = []
    for other, app in others:
        common = next((p for p in _line(other) if p in up), None)
        if common is not None and common not in mine:
            kin.append((up[common], app))
    return [app for _, app in sorted(kin, key=lambda k: k[0])]


def _place(frame, actors, prefer=None, allow_topmost=False):
    """((dx, dy), how, actor) for a window on the Agent screen, as element.py's
    resolve_window_offset gives one on the person's screen: what to add to its
    AT-SPI frame for its place on the screen. Its X window is the one of its
    size, `prefer` first, then the top one in `actors`. With no window manager,
    no shadow or frame is around a window, so the size is exact. With
    `allow_topmost`, `prefer` is taken when no size matches (a stale frame, see
    resolve_window_offset). (None, None, None) when none fits.

    GTK 4 under X gives every box short by the border of its surface (5 px,
    measured with GTK 4.22): its frame says (-5, -5), and each box in it is
    another 5 px up and left of where it is drawn. So for a frame that starts
    above and left of its window, that much is added once more. Seen: GTK 4
    boxes then where GTK draws them, but for what GTK 4 loses on the person's
    Wayland screen too (2 px in a list row, 6 across in a header bar). GTK 3
    frames start at the window's corner, and its boxes were exact as they
    are."""
    if frame is None:
        return None, None, None
    pool = ([prefer] if prefer is not None else []) + actors[::-1]
    actor = next((a for a in pool if a["width"] == frame["width"] and a["height"] == frame["height"]), None)
    how = "exact"
    if actor is None:
        if not (allow_topmost and prefer is not None):
            return None, None, None
        actor, how = prefer, "topmost"
    dx, dy = actor["x"] - frame["x"], actor["y"] - frame["y"]
    if frame["x"] < 0 and frame["y"] < 0:
        dx, dy, how = dx - frame["x"], dy - frame["y"], how + " + gtk4 border"
    return (dx, dy), how, actor


def prepare_agent_screen_scan(windows, screen):
    """element.prepare_scan for the Agent screen: the same ctx, for
    element.collect_elements. `windows` lists the Agent screen's windows
    (AgentScreen.windows: X's list, bottom one first, each with the process it
    says it is of), and `screen` is the Agent screen.

      - The window read is the top one there whose app is on the accessibility
        bus, as on the person's screen (menus and tips, X's override-redirect
        windows, are not read as one: they are an app's own). Its app's
        windows on show above it (menus, popups) are read with it. Those below
        it are not: they are under it, and the walk takes every window read
        after the first for one on top of it.
      - Only the Agent screen's apps are asked anything. The person's own
        apps, and GNOME Shell's top bar and dock, are not read (no_shell).
      - A window on top that tells accessibility nothing (an app with none,
        such as xmessage) is said, and the one behind it is read.
      - Every window above the one read covers what is under it, as GNOME
        Shell's window clones do on the person's screen, but for those read
        with it: their own elements are theirs."""
    element.enable_screen_reader_flag()
    # Its wallpaper first, as a window the size of the screen at the bottom:
    # the desktop's own window is that on the person's screen, and the
    # occlusion pass leaves the biggest one out of what covers the window read.
    wallpaper = {"id": None, "x": 0, "y": 0, "width": screen["width"], "height": screen["height"],
                 "pid": None, "title": "", "popup": False, "showing": True}

    def listed():
        return [wallpaper] + [dict(w, showing=True) for w in windows()]

    actors = listed()
    ctx = {"app": None, "window": None, "offset": (0, 0), "actors": actors,
           "offset_how": None, "actor": None, "blind_top": None,
           "desktop_only": False, "overview": False, "is_browser": False,
           "browser_waited": 0.0, "no_shell": True}
    tops = [a for a in actors[1:] if not a["popup"]]
    pids = {a["pid"] for a in tops if a["pid"]}
    apps, others = {}, []
    for app in element.get_desktop_apps():
        try:
            pid = app.get_process_id()
        except Exception:
            continue
        if pid in pids:
            apps.setdefault(pid, app)
        else:
            others.append((pid, app))
    ctx["apps"] = apps      # for <switch_app>: each of them by its name (switch_app_text)
    found, app = None, None
    for actor in reversed(tops):
        app = apps.get(actor["pid"])
        found = _frame_of(app, actor) if app is not None else None
        if found is None and actor["pid"]:
            # No app on the bus is of its process: one kin to it may be.
            for app in _kin(actor["pid"], others):
                found = _frame_of(app, actor)
                if found is not None:
                    break
        if found is not None:
            break
        if actor is tops[-1]:
            ctx["blind_top"] = dict(actor)
    if ctx["blind_top"] is not None:
        top = ctx["blind_top"]
        behind = f"Reporting {element._safe_name(app)!r}, which is behind it." if found else "Nothing behind it can be read."
        print(f"  WARNING: the top window of the Agent screen ({top['title']!r}, "
              f"{top['width']}x{top['height']} at {top['x']},{top['y']}) is not "
              f"on the accessibility bus, so it cannot be scanned. {behind}")
    if found is None:
        return ctx
    window, frame = found
    ctx.update(app=app, window=window)
    started = time.time()
    # Its tree readied for the walk, as element.prepare_scan does it.
    ctx["no_walk"] = element.unwalkable_toolkit(app)
    ctx["is_browser"] = not ctx["no_walk"] and element.is_browser_app(app)
    if ctx["no_walk"]:
        print(f"  {element._safe_name(app)!r} is a {ctx['no_walk']} app: its "
              f"accessibility tree is not walked (walking it crashes the "
              f"app). Only the window itself is listed.")
    else:
        late = element.wait_for_tree_ready(window) if element.electron_nudge(window) else 0.0
        if ctx["is_browser"]:
            ctx["browser_waited"] = element.wait_for_browser_load(window)
            if ctx["browser_waited"]:
                element.wait_for_tree_ready(window, loaded=True)
        ctx["browser_waited"] = ctx["browser_waited"] or late
    if time.time() - started > element._ACTOR_STALE_AFTER:
        # The tree was woken, or a page waited for: its windows may have moved.
        ctx["actors"] = actors = listed()
        actor = next((a for a in actors if a["id"] == actor["id"]), actor)
        frame = element.acc_extents(window) or frame
    # Its place is its own X window. "topmost" has element.py's _clip_base
    # clip the window to that X window, the painted truth here (a GTK 4 frame
    # is 5 px off it, see _place), as it does there after a stale frame.
    ctx["offset"], _how, ctx["actor"] = _place(frame, [], prefer=actor, allow_topmost=True)
    ctx["offset_how"] = "topmost"
    # Its app's other windows on show are among the X windows above it of
    # its process, or of none (some apps' menus say none): placed by size.
    above = actors[actors.index(actor) + 1:] if actor in actors else []
    own = [a for a in above if a["pid"] in (actor["pid"], None)]

    def place(wf, _actors):
        off, _how, placed = _place(wf, own)
        if placed is not None and placed in ctx["actors"]:
            ctx["actors"].remove(placed)     # read with it: it covers nothing of its own
        return off

    ctx["place"] = place
    # Its open GTK 3 menus are among its menus and tips above it: element.py
    # places each on the one it fits (_Popups).
    ctx["popups"] = [a for a in own if a["popup"]]
    return ctx


def _main(window, app_windows):
    """The window `window` belongs to, of `app_windows` (the apps' windows on
    show, by id): the one it says it is a dialog of (`owner`), and that
    one's own, up to a window that belongs to none of them. A dialog and the
    window under it are one to <switch_app>: they come on top together
    (`main_of` in linux/controller/tool/switch_app.rs follows the same line)."""
    main, passed = window, set()
    while True:
        passed.add(main["id"])
        owner = app_windows.get(main["owner"])
        if owner is None:
            return main
        if owner["id"] in passed:
            return window           # its owners go round in a circle: it belongs to itself
        main = owner


class AgentScreenScanner(element.UIElementScanner):
    """The agent loop's scanner in an Agent screen run: what can be clicked or
    typed in on the Agent screen, and its picture, in the form UIElementScanner
    gives them for the person's screen, by its own code. Nothing of the
    person's screen is read: not their apps, not the top bar, not the dock."""

    # <switch_app> in the agent's packet (computer/service.rs puts it right before <element_tree>): the app
    # windows on the Agent screen, front to back. The switch_app tool brings one of them on top by its id in
    # the last list sent (_switch_ids: id -> (its X window, its name in the list); tool/switch_app.rs).
    _switch_ids = {}

    def __init__(self, config=None, frontend_callback=None):
        super().__init__(config or element.ELEMENT_CONFIG, frontend_callback=frontend_callback)
        self.agent_screen = agent_screen()
        self._read = None           # the X window the last scan is of: None when it is of none
        self._apps = {}             # the apps on the accessibility bus with a window there, by process

    def get_screen(self):
        return dict(self.agent_screen.screen)

    def take_screenshot(self, screen):
        return self.agent_screen.shot(), 1.0     # its own picture: one pixel a unit

    def prepare_scan(self, screen):
        ctx = prepare_agent_screen_scan(self.agent_screen.windows, screen)
        self._read = (ctx.get("actor") or {}).get("id")
        self._apps = ctx.get("apps") or {}
        return ctx

    def switch_app_text(self):
        """<switch_app>'s body, after scan_elements: {"selected": the app this
        scan is of, by the tree's name for it}, then the other app windows on
        the Agent screen, from [2] front to back, each by its app's name (the
        one the tree gives it when it is the one scanned) and its title. A
        dialog is not listed: it goes with the window it belongs to, which
        lies where its top dialog does. The window scanned has a line of its
        own only when it is not the one in front (a window that cannot be
        read lies over it): switch_app is the one way to bring it over that
        one. Its ids are kept for the switch_app tool (_switch_ids). One look
        at the screen's windows, and one name asked of each app listed."""
        windows = {w["id"]: w for w in self.agent_screen.windows() if not w["popup"]}   # bottom one first
        front = list(reversed(windows.values()))       # front one first
        read = windows.get(self._read)
        lines = [json.dumps({"selected": self.application_name}, ensure_ascii=False)]
        self._switch_ids.clear()                       # this list's ids, for the switch_app tool
        seen = set()
        if read and _main(front[0], windows)["id"] == _main(read, windows)["id"]:
            seen.add(_main(read, windows)["id"])       # the one scanned, in front: `selected` says it
        for window in front:
            main = _main(window, windows)
            if main["id"] in seen:
                continue
            seen.add(main["id"])
            app = self._apps.get(main["pid"])
            name = element._safe_name(app) if app is not None else ""
            title = " ".join(main["title"].split())
            label = f"{name} - {title}" if name and title and title != name else name or title
            if label:
                number = len(lines) + 1
                self._switch_ids[number] = (main["id"], label)
                lines.append(f"[{number}]: {label}")
        return "\n".join(lines)
