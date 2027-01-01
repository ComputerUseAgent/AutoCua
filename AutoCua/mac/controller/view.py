import base64
import json
import logging
import time
import sys
import os
import shlex
import threading
import subprocess
import uuid
from pathlib import Path

from .service import ControllerService, frame_now, is_at, what_takes
from .task_tracker.service import TaskTrackerService
from .scratchpad.service import ScratchpadService
from .tool import ShellService, AgentScreenShell, ScreenshotService, answer_permission_questions, switch_app
from .hotkey.service import HotkeyService
from AutoCua.universal_tool.web import WebService
try:
    from app import debug_log, app_data_dir
except ImportError:
    def debug_log(message, level="INFO"):
        pass
    def app_data_dir():
        return Path(".")

# Configure logger
logger = logging.getLogger(__name__)


def _windows():
    """The ordinary windows (layer 0) on the screens now, by macOS's own list:
    {window id: (process id, app name, title, (left, top, right, bottom))}.
    For app_exchange: which of the person's windows are on the Agent screen,
    and where they were before."""
    from Quartz import (CGWindowListCopyWindowInfo, kCGWindowListOptionOnScreenOnly,
                        kCGWindowListExcludeDesktopElements, kCGNullWindowID, kCGWindowNumber,
                        kCGWindowOwnerPID, kCGWindowOwnerName, kCGWindowName, kCGWindowLayer, kCGWindowBounds)
    found = {}
    for about in CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                                            kCGNullWindowID) or []:
        if int(about.get(kCGWindowLayer, 0)) == 0:
            bounds = about.get(kCGWindowBounds) or {}
            left, top = float(bounds.get("X", 0)), float(bounds.get("Y", 0))
            found[int(about[kCGWindowNumber])] = (
                int(about.get(kCGWindowOwnerPID, -1)), str(about.get(kCGWindowOwnerName) or ""),
                str(about.get(kCGWindowName) or ""),
                (left, top, left + float(bounds.get("Width", 0)), top + float(bounds.get("Height", 0))))
    return found


def _all_windows():
    """As _windows, and with the windows that are on show nowhere too (a desktop
    that is not up, an app that is hidden): {window id: (process id, app name,
    title, (left, top, right, bottom), on show)}. For app_exchange: a window an
    app opens while the person's screen shows another Space is in this list
    only."""
    from Quartz import (CGWindowListCopyWindowInfo, kCGWindowListOptionAll, kCGNullWindowID, kCGWindowNumber,
                        kCGWindowOwnerPID, kCGWindowOwnerName, kCGWindowName, kCGWindowLayer, kCGWindowBounds,
                        kCGWindowIsOnscreen)
    found = {}
    for about in CGWindowListCopyWindowInfo(kCGWindowListOptionAll, kCGNullWindowID) or []:
        if int(about.get(kCGWindowLayer, 0)) == 0:
            bounds = about.get(kCGWindowBounds) or {}
            left, top = float(bounds.get("X", 0)), float(bounds.get("Y", 0))
            found[int(about[kCGWindowNumber])] = (
                int(about.get(kCGWindowOwnerPID, -1)), str(about.get(kCGWindowOwnerName) or ""),
                str(about.get(kCGWindowName) or ""),
                (left, top, left + float(bounds.get("Width", 0)), top + float(bounds.get("Height", 0))),
                bool(about.get(kCGWindowIsOnscreen)))
    return found


def _running_apps():
    """The apps that run now, asked of macOS at this moment: every process
    there is (libproc), and macOS's own entry for each that is an app. For
    app_exchange. NSWorkspace's list (runningApplications) is renewed by a
    run loop only, which a run does not have: measured 2026-12-15, an app
    opened after the first look at that list was never in it. When libproc
    does not answer, the owners of the windows there are (_all_windows) are
    asked about in its place."""
    import ctypes
    from AppKit import NSRunningApplication
    pids = set()
    try:
        libproc = ctypes.CDLL("/usr/lib/libproc.dylib")
        libproc.proc_listallpids.argtypes = (ctypes.c_void_p, ctypes.c_int)
        libproc.proc_listallpids.restype = ctypes.c_int
        room = max(libproc.proc_listallpids(None, 0), 0) + 512     # some start meanwhile
        listed = (ctypes.c_int * room)()
        count = libproc.proc_listallpids(listed, ctypes.sizeof(listed))
        pids = {pid for pid in listed[:max(min(count, room), 0)] if pid > 0}
    except (OSError, AttributeError):
        pass
    if not pids:
        pids = {owner for owner, *_ in _all_windows().values() if owner > 0}
    apps = []
    for pid in sorted(pids):
        app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
        if app is not None and not app.isTerminated():
            apps.append(app)
    return apps


def _until(test, limit):
    """What `test` gives, asked every 50 ms until it gives something or `limit` seconds are over."""
    late = time.monotonic() + limit
    while True:
        got = test()
        if got or time.monotonic() >= late:
            return got
        time.sleep(0.05)


# The tools that send input to the screen. Take back (ControllerView.take_back), on the Agent screen: one
# in flight ends before an app the person takes back leaves, and none starts while it leaves. The wait
# for that, in seconds, is the longest such a step takes (a text typed and read by a busy app).
_SCREEN_INPUT = ("left_click", "right_click", "input", "typewrite", "hotkey", "scroll", "drag_drop", "ground_click",
                 "ground_drag", "switch_app")
_TAKE_BACK_WAIT = 6.0


# The wait after the last tool of a step that worked on the screen or ran a command, in seconds: the one
# wait of the step, before the next scan (route_action). The loop adds 0.3 s of its own to every step, so
# it is 1 s in all; after an input it waits the whole second itself (input_wait in AutoCua/lib.rs).
_STEP_WAIT = 0.7


# The keys that close an open menu: a choice in it, or leaving it. So does a click on an item of it (route_action).
_CLOSES_MENU = ("enter", "return", "space", "escape", "esc")


def _rest_between(before, after, watched):
    """Seconds from the end of the tool `before` to the start of the next one
    of the same step, `after`: the least an app needs to take the first one in
    (measured 2026-12-28). `watched`: `after` works on an element, and the
    watchdog looks at it live (ControllerView.watchdog).
      0     after input, whose field shows the text; from text to the pointer,
            from key to key and from scroll to scroll, taken in their order.
      0.1   before a watched element: what the first tool moves has begun to
            move.
      0.05  from click to click on a point (ground_click): an app that
            reads the mouse once a frame sees two clicks. After a
            scroll, a key or a drop 0.5: there is no element to ask.
      0.2   from a click to text or a key: the box it opens has the cursor after
            0.05 s on Google Flights and 0.06 s on Wikipedia, and 0.15 s was
            right too. The watchdog waits longer when no box has it yet.
      1     after a shell command: it may have opened an app. Before a
            screenshot: it shows what the tool before it did."""
    if before == "shell" or after == "screenshot":
        return 0.0 if after == "shell" else 1.0
    if before == "input" or (before == "typewrite" and after != "hotkey") or before == after in ("hotkey", "scroll"):
        return 0.0
    if watched:
        return 0.1
    if after in ("left_click", "right_click", "input", "scroll", "drag_drop", "ground_click", "ground_drag"):
        return 0.5 if before in ("scroll", "hotkey", "drag_drop", "ground_drag") else 0.05
    return 0.2


def _input_after_click(actions, n):
    """True when the tool at `n` (0 is the first) is an input into the element
    that the left_click right before it is on."""
    click, write = (actions[n - 1], actions[n]) if 0 < n < len(actions) else ({}, {})
    return (click.get("type") == "left_click" and write.get("type") == "input"
            and str(click.get("id")) == str(write.get("id")))


# Agent types the `sub_agent` tool can start on this platform, each with its
# number of slots, so at most that many of a type run at once. Every slot has
# an id of its own, numbered on across the types (slot_ids): coder_agent 1-4,
# browser_agent 5-8, then the phones, 9 and 10 in the order they come online.
# ios_agent can start only while the request's phone is connected
# (phone_state), android_agent only while the request's Android phone checked
# out (android_state), and both only in Daisy chain mode (daisy_chain): in
# This PC they are offline and refused.
SUB_AGENT_SLOTS = {"coder_agent": 4, "browser_agent": 4, "android_agent": 1, "ios_agent": 1}
SUB_AGENT_TYPES = tuple(SUB_AGENT_SLOTS)
# The phones, after every other slot: android_agent first when both are there
PHONE_AGENTS = ("android_agent", "ios_agent")


def _read_new_lines(path: Path, live: dict, key: str) -> list:
    """The lines a sub-agent added to `path` since the last call, read from the
    byte offset kept in live[key]. A last line still being written waits for
    the next call; a file that shrank was started over, so it is read again
    from the top. A file that is not there (yet, or any more) gives nothing."""
    pos = live.get(key, 0)
    try:
        with open(path, "rb") as f:
            if os.fstat(f.fileno()).st_size < pos:
                pos = 0
            f.seek(pos)
            data = f.read()
    except OSError:
        return []
    end = data.rfind(b"\n") + 1
    live[key] = pos + end
    lines = data[:end].decode("utf-8", errors="replace").split("\n")
    return [line.strip() for line in lines if line.strip()]


# A coder child's stdout line meant for the app, not its terminal box (see
# _handle_coder_marker).
CODER_UI_MARKER = "__CODER_UI_EVENT__:"


class ControllerView:
    def __init__(self, provider: str = None, model: str = None, web_callback=None, shell_callback=None, cli_callback=None, api_key: str = None, stop_event=None, external_terminal: bool = False, cli_report_usage: bool = False, cli_request_no: int = None, cli_history_file=None, cli_ask=None):
        """Initialize the Controller View - central router for all actions

        Args:
            provider: LLM provider name for web search
            model: LLM model name for web search
            web_callback: Optional callback for web search status (start/end)
            shell_callback: Optional callback for shell execution status (start/result/end)
            cli_callback: Optional callback for CLI agent streaming (await_start/task_start/task_line/task_end/await_end)
            api_key: Optional runtime API key for LLM providers (passed to CLI agent)
            stop_event: Optional threading.Event for stopping actions mid-execution
            external_terminal: If True, dispatched CLI sub-agents are launched in their own visible OS terminal window (Terminal.app on macOS) instead of having their stdout/stderr piped back. Used by autocua.py headless mode so the user can watch sub-agent progress live.
            cli_report_usage: If True, dispatched CLI agents get `--report-usage`:
                the coder sends each call's token usage up its stdout, for the
                frontend memory bar. Only the Shell-use path (frontend
                run_shell_task) sets this; main-agent dispatches never do.
            cli_request_no: Which request of the ongoing Shell-use conversation the
                dispatched task is (passed to the coder as --request-no, its
                <user_request=N>). None = omit (request 1).
            cli_history_file: Path to the Shell-use conversation-history file.
                When set, dispatched CLI agents get `--history <path>`: the coder
                seeds from it and rewrites it after every step. Only the Shell-use
                path (frontend run_shell_task) passes this; main-agent dispatches
                never do.
            cli_ask: Coder mode only (ui/service.py start_coder): asks the user a
                dispatched coder's question, (tool, question, options), and holds
                till the answer, (row picked, text), or None / "paused" when none
                comes. The coder gets `--user-tools` and a stdin pipe for it: the
                question comes up as its `ask` marker, the answer goes down.
        """
        self.api_key = api_key
        self.stop_event = stop_event
        self.external_terminal = external_terminal
        self.cli_report_usage = cli_report_usage
        self.cli_request_no = cli_request_no
        self.cli_history_file = cli_history_file
        self.cli_ask = cli_ask
        self.controller_service = ControllerService(stop_event=stop_event)
        self.task_tracker = TaskTrackerService()
        self.scratchpad_service = ScratchpadService()
        self.hotkey_service = HotkeyService(stop_event=stop_event)
        self.shell_service = ShellService()
        self._full_shell = self.shell_service.sandbox   # what runs its commands on your screen (see `control`)
        self.screenshot_service = ScreenshotService(self.controller_service, sandbox_workspace=str(self.shell_service.sandbox.sandbox_root))
        self.provider = provider
        self.model = model
        self.web_callback = web_callback
        self.shell_callback = shell_callback
        self._shell_card = 0         # the shell commands the app's terminal card has shown (_end_shell_card)
        self.cli_callback = cli_callback
        self._stop_loading = False

        # CLI Agent tracking - multi-task support
        self._cli_tasks = []          # Active: [{"task": str, "subprocess": Popen, "result_file": Path}]
        self._cli_completed = []      # Done: [{"task": str, "summary": str, "status": str}]
        self._cli_agent_lock = threading.Lock()
        self._cli_await_active = False  # Whether an await_start has been emitted but not yet matched by await_end

        # Sub-agent registry: one row per sub-agent the main agent started, shown to
        # it every step as <sub_agents> and never written to the scratchpad. A row
        # holds its slot (its id in slot_ids, the one the main agent sees)
        # from its start until its report is handed over (take_sub_agent_reports).
        # "id" is a hidden number that counts up through the whole chat (the main
        # driver seeds sub_agent_last_id on resume): slot ids are reused, so the
        # run's box in the chat and the lists below are keyed by it.
        self._sub_agents = []         # [{"id": int, "agent": str, "slot": int, "task": str, "status": str,
                                      #   "reported": bool, "seen": bool}]
        self.sub_agent_last_id = 0
        self._browser_tasks = []      # Browser agents at work: [{"id": int, "task": str, "run": dict}]
        self._ios_tasks = []          # ios_agent runs at work: [{"id": int, "task": str, "run": dict}]
        self._android_tasks = []      # android_agent runs at work: [{"id": int, "task": str, "run": dict}]
        self._sub_ended = set()       # Browser / iOS / Android ids whose box in the chat got its sub_end (sent once)
        self.phone = None             # The request's PhoneLink (tool/ios_agent.py), set by the main driver
        self.android = None           # The request's AndroidLink (universal_tool/android_agent), set by the main driver
        self._phones_online = []      # The phones in the order they came online: their ids (slot_ids)
        self.daisy_chain = False      # Daisy chain mode: the phone sub-agents are reachable; set by the main driver (off = This PC)
        self.speed = None             # The main agent's speed, so a browser agent runs the same way
        self.scan_on = True           # The `scan` tool's switch; the main driver reads it each step
        self.tool_callback = None     # The app's tool line hears each call as it starts (_call_starts); set by the main driver
        self._control = 'full'        # The Agent screen or your own: the main driver sets `control`
        # ask_user's question to the person, with no options: they answer in their own words, and
        # app_exchange's Yes or No and then its Done (the one option "Done": no pop-up, the app is on
        # their screen): ask(tool, question, options) gives
        # (row picked, its words), None once the run is stopped, "paused", or "nobody" (a terminal
        # run: a question is asked in the app only). Set by the app (ui/service.py ask_in_page) and
        # by a terminal run (agent_launcher.py) on the Agent screen only; None where nobody can answer.
        # The wait for Done is given `done=exchange_done` too: set, it is Done as well.
        self.ask = None
        # app_exchange: set by a click on "Click when done", the button on the person's own screen
        # while an app is with them (agent_screen/mac/done_bar.rs)
        self.exchange_done = threading.Event()
        # Take back (take_back): the person takes an app of theirs back from the agent in the middle
        # of a run. `_acting` is held while a step that sends input to the Agent screen is in flight
        # (route_action), so the app does not leave under it. `_taken_back` holds the names of the
        # apps taken back that the agent has not been told of yet (_taken_back_note).
        self._acting = threading.Lock()
        self._back = threading.Lock()      # one take back at a time
        self._told = threading.Lock()      # the list below
        self._taken_back = []

    @property
    def control(self):
        """Where the agent works: 'agent_screen' (the Agent screen, a display of
        its own, agent_screen/mac/service.py) or 'full' (the person's own
        screen, the default). The main driver sets it. On the Agent screen the
        shell tool runs its commands through AgentScreenShell (tool/shell.rs),
        so `open` opens an app, a file or a link there and an AppleScript
        (`osascript`) works on the apps there, a screen tool does its work there by
        the Agent screen branch in the tool itself (left_click, right_click, input, typewrite, scroll,
        drag_drop, ground_click and ground_drag; hotkey by ControllerService.hotkey_on_agent_screen, screenshot by
        ControllerService.screenshot_on_agent_screen and switch_app by
        ControllerService.switch_app_on_agent_screen), and the
        person's pointer, keys and buttons are never touched, on Stop either."""
        return self._control

    @control.setter
    def control(self, value):
        self._control = 'agent_screen' if value == 'agent_screen' else 'full'
        self.controller_service.agent_screen = self._control == 'agent_screen'
        self.shell_service.sandbox = (AgentScreenShell(self._full_shell) if self._control == 'agent_screen'
                                      else self._full_shell)

    # The tools that touch the screen, the pointer or the keyboard and have no
    # Agent screen branch yet. One leaves this list when its branch is written.
    _NOT_ON_AGENT_SCREEN = ()

    def _not_on_agent_screen(self, action_item):
        """An Agent screen run: the refusal for a tool that does not work on the
        Agent screen yet, or None for one that does. Such a tool never falls
        back to the person's screen, pointer or keys. What the coder's shell
        starts opens on the person's screen, and so does the browser agent's
        browser."""
        kind = action_item.get("type")
        if kind in self._NOT_ON_AGENT_SCREEN:
            message = f"{kind} does not work on the Agent screen yet."
        elif kind == "sub_agent" and action_item.get("agent_type", "coder_agent") in ("coder_agent", "browser_agent"):
            message = (f"The {action_item.get('agent_type', 'coder_agent')} sub-agent does not work on the "
                       "Agent screen yet: it would work on the person's own screen.")
        else:
            return None
        return {"status": "error", "action": kind, "message": message}

    def ask_user(self, question):
        """ask_user, on the Agent screen only: a question to the person
        (`question`, the model's value), asked as the browser agent's ask_user
        is (`ask`): the app shows it above the chat box and opens the chat box,
        and what they write there is the answer. Nothing runs, and the run
        holds, with no time limit, till they answer. The reply is "User
        replied: ...". A terminal run asks none (`ask` answers "nobody")."""
        def refused(message):
            return {"status": "error", "action": "ask_user", "message": message}

        question = str(question or "").strip()
        if self._control != 'agent_screen':
            return refused("ask_user is for the Agent screen only.")
        if not question:
            return refused("Nothing to ask: write the question in `value`.")
        if self.ask is None:
            return refused("Not asked: nobody is here to answer in this run.")
        answer = self.ask("ask_user", question, [])     # no options: the app opens its chat box for the answer
        if answer is None:
            return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
        if answer == "paused":     # left waiting (ui/service.py ask_in_page): the answer is the chat's next request
            return {"status": "stopped", "action": "ask_user", "message":
                    "The user has not answered yet: the run paused here, and their answer comes as the next request."}
        if answer == "nobody":     # a terminal run (agent_launcher.py): a question is asked in the app only
            return refused("No question asked: nobody is here to answer one in this run.")
        reply = str(answer[1] or "").strip()
        if not reply:
            return refused("The user sent no answer.")
        logger.info("ask_user: the user answered the question")
        return {"status": "success", "action": "ask_user",
                "message": f'User replied: "{reply}". Keep this answer in mind.'}

    def app_exchange(self, action, app, why, open_what=""):
        """app_exchange, on the Agent screen only: an app changes screens. Every
        move is the Agent screen program's (the orders send, back and take of
        Mac_CUA.rs): it moves the windows, looks each up in macOS's own list,
        and puts one that will not go back where it was, so nothing is left
        half way. No shell command of the model's runs.

        send: an app of the Agent screen (`app`: its id in the last
        <switch_app>, 1 for the selected one, or its name there) goes to the
        person's own screen, in front and on top, for something only they can
        do in it (`why`, the model's value). They are asked Yes or No first
        (`ask`). After their Yes it is theirs until they press Done ("Click
        when done", a button on their own screen, _exchange_cue_on; also the
        app's strip, or Enter in a terminal run); then it comes back by itself,
        each window where it was, and so it does when the run is stopped or
        the chat is left meanwhile. An app of theirs that was lent (take) is
        not asked about: it goes back where it was on their screen and is
        theirs again.

        take: an app that runs on the person's own screen (`app`: its name)
        comes onto the Agent screen, after their Yes: the window of it in
        front, or with `open_what` (a file, a folder, or "trash") the window
        that opens for that. Its app is lent to the agent (AgentScreen.take)
        until `send` gives it back or the run ends (give_back_lent)."""
        from ...agent_screen.mac.service import running, AgentScreenError

        def refused(message):
            return {"status": "error", "action": "app_exchange", "message": message}

        action = str(action or "").strip().lower()
        why = str(why or "").strip()
        if self._control != 'agent_screen':
            return refused("app_exchange is for the Agent screen only.")
        if action not in ("send", "take"):
            return refused("`action` is \"send\" (an app of the Agent screen goes to the user's screen) or "
                           "\"take\" (an app of the user's comes onto the Agent screen).")
        screen = running()
        if screen is None:
            return refused("Not done: the Agent screen is not on.")
        if action == "send":
            pid, name = self._exchange_app_here(screen, app)
        else:
            pid, name = self._exchange_app_yours(screen, app)
        if pid is None:
            return refused(name)
        opening = str(open_what or "").strip()
        if action == "take" and not opening and pid in screen.lent() and self._exchange_lent_here(screen, pid):
            return refused(f"'{name}' is on the Agent screen already, lent to you: use it there. For another "
                           "window of it, name in `open` what it is to show.")
        returning = action == "send" and pid in screen.lent()   # theirs already: it only goes home
        question = why
        if not returning:
            if not why:
                return refused("Nothing to ask: write in `value` what the user is to do in the app (send), or why "
                               "you need their app (take).")
            if self.ask is None:
                return refused("Not asked: nobody is here to answer in this run.")
            # Under the model's reason, in words that are not the model's: the app, and what their Yes does.
            if action == "send":
                does = f"Yes: '{name}' comes to your screen. Press Done when you have finished, and it goes back."
            elif opening:
                does = f"Yes: your '{name}' opens {opening} on the Agent screen, for the agent to use until the run ends."
            else:
                does = f"Yes: your '{name}' goes onto the Agent screen, for the agent to use until the run ends."
            question = f"{why}\n\n{does}"
            if action == "send":
                # The button they press when done: built now if it is not, while they read the question.
                from ...agent_screen.mac.service import prepare_done_bar
                threading.Thread(target=prepare_done_bar, name="done-bar-build", daemon=True).start()
            answer = self.ask("app_exchange", question, ["Yes", "No"])
            if answer is None:
                return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
            if answer == "paused":     # left waiting (ui/service.py ask_in_page): the answer is the chat's next request
                return {"status": "stopped", "action": "app_exchange", "message":
                        "The user has not answered yet: the run paused here, and their answer comes as the next "
                        "request. If it is Yes, call app_exchange again with the same values: it then goes on at once."}
            if answer == "nobody":
                return refused("Not asked: nobody is here to answer in this run.")
            if answer[0] != 1:
                logger.info("app_exchange %s: the user said No", action)
                return refused("The user said No: nothing was moved. Do not ask again for the same thing.")
        try:
            if action == "take":
                return self._exchange_take(screen, pid, name, opening)
            return self._exchange_send(screen, pid, name, question)
        except AgentScreenError as error:
            return refused(f"Not done: the Agent screen did not answer ({error}).")

    @staticmethod
    def _exchange_lent_here(screen, pid):
        """app_exchange take: whether the app `pid`, lent to the agent, has its
        windows on show on the Agent screen only (none of them on a screen of
        the person's)."""
        x, y, wide, high = screen.place
        here = [x <= (box[0] + box[2]) / 2 < x + wide and y <= (box[1] + box[3]) / 2 < y + high
                for owner, _, _, box in _windows().values()
                if owner == pid and box[2] - box[0] >= 100 and box[3] - box[1] > 60]
        return bool(here) and all(here)

    def _exchange_app_here(self, screen, app):
        """app_exchange send: the app of the Agent screen the model named, by
        its id in the last <switch_app> sent (1: the selected app, which has no
        id there: the agent's app on top of the Agent screen, as that list
        takes it) or by its name. Gives (process id, name), or (None, why not)."""
        from AppKit import NSRunningApplication
        from ..tree.element import AgentScreenScanner, _apps_front_to_back
        x, y, wide, high = screen.place
        on_top = _apps_front_to_back({"x": x, "y": y, "width": wide, "height": high}, screen.pids())
        selected = on_top[0][0] if on_top else None
        names = {}
        for pid in screen.pids():
            found = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
            if found is not None and not found.isTerminated():
                names[pid] = str(found.localizedName() or "")
        word = str("" if app is None else app).strip().strip("[]").strip()
        pid = None
        if word.isdigit():
            pid = selected if int(word) == 1 else AgentScreenScanner._switch_ids.get(int(word))
        elif word:
            same = [pid for pid, name in names.items() if name.lower() == word.lower()]
            near = same or [pid for pid, name in names.items() if word.lower() in name.lower()]
            if len(near) > 1 and selected in near:
                near = [selected]
            pid = near[0] if len(near) == 1 else None
        if pid is None or pid not in names:
            have = ", ".join(sorted({name for name in names.values() if name})) or "none"
            return None, (f"No app '{app}' on the Agent screen. `app` is its id in <switch_app> ([2], [3] and on; "
                          f"1 is the selected app) or its name. The apps there now: {have}.")
        return pid, names[pid]

    def _exchange_app_yours(self, screen, app):
        """app_exchange take: the app of the person's the model named, one
        that runs and is not one the Agent screen started. Gives (process id,
        name), or (None, why not)."""
        from AppKit import NSApplicationActivationPolicyRegular
        word = str(app or "").strip()
        word = word[:-4] if word.lower().endswith(".app") else word
        if not word:
            return None, "`app` is the name of the user's app, as in the Dock: for example \"Finder\"."
        lent = screen.lent()
        started = screen.pids() - lent
        found = []
        for one in _running_apps():
            if one.activationPolicy() != NSApplicationActivationPolicyRegular or one.processIdentifier() in started:
                continue
            names = {str(one.localizedName() or "").lower()}
            if one.bundleURL() is not None:
                names.add(Path(str(one.bundleURL().path())).stem.lower())
            if word.lower() in names:
                found.append(one)
        if not found:
            return None, (f"'{word}' is not open on the user's screen, so there is nothing to take. An app that is "
                          f"not open there, open on the Agent screen yourself: shell `open -a \"{word}\"`.")
        return found[0].processIdentifier(), str(found[0].localizedName() or word)

    def _exchange_send(self, screen, pid, name, question, returning_only=False):
        """app_exchange send, after the Yes to `question`: see app_exchange.
        `returning_only`, for take_back: only an app of the person's that is
        lent goes; one of the agent's is never left on their screen."""
        from AppKit import NSRunningApplication
        from ...agent_screen.mac.service import AgentScreenError
        service = self.controller_service
        x, y, wide, high = self._exchange_place = screen.place

        def refused(message):
            return {"status": "error", "action": "app_exchange", "message": message}

        def on_agent_screen(box):
            return x <= (box[0] + box[2]) / 2 < x + wide and y <= (box[1] + box[3]) / 2 < y + high

        def on_top():
            # the front app, and the first ordinary window of the person's screens, front to back, is its
            if service.front_pid() != pid:
                return False
            for owner, _, _, box in _windows().values():
                if box[2] - box[0] >= 50 and box[3] - box[1] > 60 and not on_agent_screen(box):
                    return owner == pid
            return False

        def your_app_in_front(was):
            # their own app in front again, when the sent app still is: before it goes, so it takes no keys with it
            if service.front_pid() != pid:
                return
            finder = next((one.processIdentifier() for one in
                           NSRunningApplication.runningApplicationsWithBundleIdentifier_("com.apple.finder")), None)
            for other in (was, finder):
                if other and other != pid and service.bring_in_front(other):
                    return

        front = service.front_pid()
        try:
            kind = screen.send(pid)
        except AgentScreenError as error:
            return refused(f"'{name}' was not sent: {error}. Nothing changed.")
        if returning_only and kind != "returned":
            # The program did not have it as lent: it is the agent's own app, which goes to the
            # person's screen only after their Yes. It goes straight back.
            try:
                screen.back(pid)
            except AgentScreenError as error:
                logger.warning("take back: '%s' did not go back onto the Agent screen: %s", name, error)
            return refused(f"'{name}' is not an app of the user's that is lent to the agent.")
        shown = (_until(lambda: service.bring_in_front(pid) and on_top(), 3.0)
                 or _until(lambda: service.bring_in_front(pid, harder=True) and on_top(), 3.0))
        if kind == "returned":
            service.forget_key_window(pid)
            logger.info("app_exchange send: '%s', lent to the agent, is back on the user's screen", name)
            return {"status": "success", "action": "app_exchange", "app": name, "message":
                    f"'{name}' is back on the user's screen, in front: it is theirs again, and no longer on the "
                    "Agent screen."}
        if not shown:
            # They cannot work in what they cannot see: it comes back, and the agent is told.
            your_app_in_front(front)
            try:
                screen.back(pid)
            except AgentScreenError as error:
                logger.warning("app_exchange send: '%s' did not come back: %s", name, error)
            service.forget_key_window(pid)
            return refused(f"'{name}' could not be shown on the user's screen, so it is back on the Agent screen. "
                           "Nothing was done by the user.")
        logger.info("app_exchange send: '%s' is on the user's screen, in front, until Done", name)
        answer, back, problem = None, 0, ""
        cue = self._exchange_cue_on(pid, name)
        try:
            answer = self.ask("app_exchange", question, ["Done"], done=self.exchange_done)
        finally:
            # However the wait ended (Done, Stop, the chat left, an error): the app comes back by itself.
            self._exchange_cue_off(cue)
            your_app_in_front(front)
            try:
                back = screen.back(pid)
            except AgentScreenError as error:
                # The program has it as the agent's again, and its keeper brings a window that shows on
                # the person's screen every round: waited for a moment.
                problem = str(error)
                gone = _until(lambda: not any(owner == pid and not on_agent_screen(box)
                                              for owner, _, _, box in _windows().values()), 4.0)
                problem = "" if gone else problem
            service.forget_key_window(pid)
        if answer is None:
            return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
        if answer == "paused":
            return {"status": "stopped", "action": "app_exchange", "message":
                    f"The user has not pressed Done yet: the run paused here, and '{name}' is back on the Agent "
                    "screen. Their answer comes as the next request. If it is Yes, call app_exchange again with "
                    "the same values."}
        if back is None:
            return {"status": "success", "action": "app_exchange", "app": name, "message":
                    f"The user pressed Done. '{name}' was closed while it was with them: it runs no longer. "
                    "Look at the screen again before going on."}
        if problem:
            return refused(f"The user pressed Done, but '{name}' did not come back onto the Agent screen "
                           f"({problem}). Look at the screen again.")
        logger.info("app_exchange send: the user pressed Done, '%s' is back on the Agent screen", name)
        return {"status": "success", "action": "app_exchange", "app": name, "message":
                f"The user did it and pressed Done. '{name}' is back on the Agent screen, where it was. "
                "Look at the screen again before going on."}

    def _exchange_cue_on(self, pid, name):
        """app_exchange send: what shows on the person's screen while the app
        (`name`) is with them. The edges glow, as in a run on their own screen
        (utils/agent_glow.py), and a button, "Click when done", stands at the
        bottom middle of the screen the app is on, above the Dock and every
        window (agent_screen/mac/done_bar.rs, a program of its own, started by
        that folder's DoneBar): a click on it sets exchange_done, which is Done
        to the wait as much as Done in the app is. Both come at once, with no
        movement. Gives what _exchange_cue_off takes down. A cue never fails
        the tool: what cannot be shown is left out, and Done in the app (Enter
        in a terminal run) is there either way."""
        from Quartz import CGDisplayBounds, CGMainDisplayID
        screen_x, screen_y, wide, high = self._exchange_place
        self.exchange_done.clear()
        bar = glow = None
        try:
            from ...agent_screen.mac.service import DoneBar
            main = CGDisplayBounds(CGMainDisplayID())
            point = (main.origin.x + main.size.width / 2, main.origin.y + main.size.height / 2)
            for owner, _, _, box in _windows().values():
                middle = ((box[0] + box[2]) / 2, (box[1] + box[3]) / 2)
                on_agent_screen = screen_x <= middle[0] < screen_x + wide and screen_y <= middle[1] < screen_y + high
                if owner == pid and box[3] - box[1] > 60 and not on_agent_screen:
                    point = middle                  # the screen its window in front is on
                    break
            bar = DoneBar(point, name, self.exchange_done.set)
        except Exception as error:
            logger.warning("app_exchange: the Done button could not be shown: %s", error)
        try:
            from AutoCua.utils import agent_glow
            glow = agent_glow if agent_glow.start(cursor=False) else None
        except Exception as error:
            logger.warning("app_exchange: the glow could not be shown: %s", error)
        return bar, glow

    @staticmethod
    def _exchange_cue_off(cue):
        """app_exchange send: the button and the glow are taken down, at once."""
        bar, glow = cue
        for thing, down in ((bar, "close"), (glow, "stop")):
            if thing is not None:
                try:
                    getattr(thing, down)()
                except Exception as error:
                    logger.warning("app_exchange: a cue was not taken down: %s", error)

    def _exchange_take(self, screen, pid, name, open_what):
        """app_exchange take, after the Yes: see app_exchange."""
        from AppKit import NSRunningApplication
        from ...agent_screen.mac.service import AgentScreenError
        service = self.controller_service
        x, y, wide, high = screen.place

        def refused(message):
            return {"status": "error", "action": "app_exchange", "message": message}

        def on_agent_screen(box):
            return x <= (box[0] + box[2]) / 2 < x + wide and y <= (box[1] + box[3]) / 2 < y + high

        def real(box):             # not a strip of the menu bar, not a sliver
            return box[2] - box[0] >= 100 and box[3] - box[1] > 60

        def every():               # the app's windows on every Space: {id: (title, box, on show)}
            return {number: (title, box, shown) for number, (owner, _, title, box, shown) in _all_windows().items()
                    if owner == pid and real(box)}

        def top():                 # its window in front, of those on show on the person's screens
            return next((number for number, (owner, _, _, box) in _windows().items()
                         if owner == pid and real(box) and not on_agent_screen(box)), None)

        target = None
        if open_what:
            target = (Path.home() / ".Trash" if open_what.lower() in ("trash", "bin", "the trash")
                      else Path(os.path.expanduser(open_what)))
            if not target.exists():
                return refused(f"Nothing was taken: there is no {open_what} to open. `open` is the path of a file "
                               "or a folder, or \"trash\".")
        app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
        bundle = str(app.bundleURL().path()) if app is not None and app.bundleURL() is not None else ""
        front = service.front_pid()
        before, held, window, lent, opened_new = set(every()), False, None, set(), False
        try:
            if target is not None:
                # What opens may come up on the Agent screen by itself: the program leaves it there meanwhile.
                screen.hold()
                held = True
                opened = subprocess.run(["/usr/bin/open", "-g", *(["-a", bundle] if bundle else []), str(target)],
                                        capture_output=True, text=True, timeout=30)
                if opened.returncode != 0:
                    return refused(f"Nothing was taken: '{name}' did not open {open_what} "
                                   f"({(opened.stderr or '').strip() or 'open failed'}).")
                new = _until(lambda: [number for number in every() if number not in before], 6.0)
                window = new[0] if new else None      # none: it shows in a window the app had (a tab)
                opened_new = window is not None
            if window is None:
                window = top()
            if window is None:
                # Nothing of it on show: their screen shows another Space, or it has no window. In front
                # for a moment its Space comes up; an app with no window is asked for one first.
                if not every():
                    subprocess.run(["/usr/bin/open", "-g", *(["-a", bundle] if bundle else ["-a", name])],
                                   capture_output=True, text=True, timeout=30)
                    _until(every, 5.0)
                service.bring_in_front(pid)
                window = _until(top, 4.0)
            if window is None:
                return refused(f"Nothing was taken: '{name}' has no window on the user's screen to take.")
            about = every().get(window)
            if about is not None and about[2] and on_agent_screen(about[1]):
                lent = screen.lend()                  # it came up on the Agent screen by itself: it stays, lent
            else:
                if about is None or not about[2]:     # on a Space that is not up: in front, it shows
                    service.bring_in_front(pid)
                    _until(lambda: (every().get(window) or ("", (), False))[2], 4.0)
                lent = screen.take(window)
            held = False
        except AgentScreenError as error:
            return refused(f"'{name}' was not taken: {error}.")
        except (OSError, subprocess.SubprocessError) as error:
            return refused(f"Nothing was taken: {open_what} could not be opened ({error}).")
        finally:
            if held:
                try:
                    screen.lend()                     # the hold ends
                except AgentScreenError:
                    pass
            service.give_front_back(front)
        if pid not in lent:
            return refused(f"'{name}' did not come onto the Agent screen: its window is on the user's screen as before.")
        time.sleep(0.3)                # its window is at its new place in macOS's list
        if service.front_pid() == pid:
            # It was their front app, and still is: their keys would go to its window on the Agent
            # screen. Their next app comes in front: the one with the top window on their screens.
            agents = screen.pids()
            other = next((owner for owner, _, _, box in _windows().values()
                          if owner not in agents and real(box) and not on_agent_screen(box)), None)
            if other:
                service.bring_in_front(other)
        title = next((title for number, (_, _, title, _) in _windows().items() if number == window), "")
        logger.info("app_exchange take: '%s' is on the Agent screen, lent to the agent", name)
        return {"status": "success", "action": "app_exchange", "app": name, "message":
                f"'{name}'" + (f" ('{title}')" if title else "") + " is on the Agent screen now, lent to you: use it "
                "there with the screen tools, as your own apps. The loan ends when you give it back (app_exchange "
                "with action \"send\"), when the user takes it back, or when the run ends: then it is on their "
                "screen again."
                + (" This window was opened for you: close it there when you are done with it, unless the user "
                   "is to see it." if opened_new else "")}

    def lent_apps(self):
        """Take back: the person's apps that are lent to the agent now
        (app_exchange take), for the app's Take back buttons (ui/service.py):
        [{"pid": its process id, "name": its name}]. Empty when none is, and
        in a run that is not on the Agent screen."""
        from AppKit import NSRunningApplication
        from ...agent_screen.mac.service import running
        screen = running() if self._control == 'agent_screen' else None
        apps = []
        for pid in sorted(screen.lent()) if screen is not None else ():
            app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
            if app is not None and not app.isTerminated():
                apps.append({"pid": pid, "name": str(app.localizedName() or "") or f"App {pid}"})
        return apps

    def take_back(self, pid):
        """Take back: the person's own move in an Agent screen run, from the
        app's Take back button (ui/service.py), on a thread of its own. An app
        of theirs that is lent to the agent (app_exchange take) is theirs again
        at once, with no question: it goes back where it was on their screen,
        in front and on top, the way the agent's own send gives a lent app
        back (_exchange_send), and it is lent no longer. Only a lent app: one
        the agent started is not theirs to take.

        Nothing of the agent's follows the app onto their screen. No more keys
        go to it from this moment (ControllerService.leaving), the step in
        flight ends before it moves (`_acting`), and no step that sends input
        starts while it moves (route_action). The agent's next step and the
        rest of that turn are not run: their reply says the user took the app
        back (_taken_back_note), so the agent looks at the screen again and
        goes on without it.

        Gives {"ok": True, "app": its name}, or {"ok": False, "why": ...} with
        nothing moved."""
        from AppKit import NSRunningApplication
        from ...agent_screen.mac.service import running
        try:
            pid = int(pid)
        except (TypeError, ValueError):
            return {"ok": False, "why": "No app was named."}
        if self._control != 'agent_screen':
            return {"ok": False, "why": "This run is not on the Agent screen."}
        with self._back:
            screen = running()
            if screen is None or pid not in screen.lent():
                return {"ok": False, "why": "That app is not with the agent any more."}
            app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
            name = (str(app.localizedName() or "") if app is not None else "") or f"App {pid}"
            service = self.controller_service
            service.leaving.add(pid)
            held = self._acting.acquire(timeout=_TAKE_BACK_WAIT)
            try:
                result = self._exchange_send(screen, pid, name, "", returning_only=True)
                if result.get("status") != "success":
                    logger.warning("take back: '%s' was not given back: %s", name, result.get("message"))
                    return {"ok": False, "why": str(result.get("message") or "It could not be moved.")}
                with self._told:
                    self._taken_back.append(name)
                logger.info("take back: the user took '%s' back; it is on their screen, in front", name)
                return {"ok": True, "app": name}
            except Exception as error:
                logger.error("take back: '%s' was not given back: %s", name, error)
                return {"ok": False, "why": str(error)}
            finally:
                service.leaving.discard(pid)
                if held:
                    self._acting.release()

    def _taken_back_note(self):
        """Take back: the words for the agent about the apps the person took
        back since it was last told, or None. Told once (route_action)."""
        with self._told:
            names, self._taken_back = self._taken_back, []
        if not names:
            return None
        quoted = [f"'{name}'" for name in names]
        apps = quoted[0] if len(quoted) == 1 else ", ".join(quoted[:-1]) + " and " + quoted[-1]
        it, is_, them = ("It", "is", "it") if len(names) == 1 else ("They", "are", "them")
        return (f"Not run: the user took {apps} back with Take back. {it} {is_} on their own screen again and "
                f"{it.lower()} {is_} theirs: {it.lower()} {is_} no longer on the Agent screen, and you must not "
                f"use {them} in any way. Look at the Agent screen again, then go on with the task without "
                f"{them}. If the task cannot go on without {them}, ask for {them} again with app_exchange "
                "\"take\".")

    def give_back_lent(self):
        """The run's end, however it ended: the person's apps lent to the agent
        (app_exchange take) go back to their screen, each window where it was."""
        from ...agent_screen.mac.service import running, AgentScreenError
        screen = running()
        if screen is not None and screen.lent():
            try:
                screen.give_back()
            except AgentScreenError as error:
                logger.warning("The lent windows were not given back: %s", error)

    def _web_loading_animation(self):
        """Display animated loading indicator for web search.

        Skipped when stdout is NOT a TTY (i.e. piped subprocess) — the `\r`
        carriage-return overwrite trick only works in a real terminal; in a pipe
        all the partial writes accumulate and stream into the parent's reader as
        ugly text like "🌐 Web 🌐 Web. 🌐 Web..." which then floods the pill.
        """
        if not sys.stdout.isatty():
            return
        dots = ["", ".", "..", "..."]
        idx = 0
        while not self._stop_loading:
            sys.stdout.write(f"\r🌐 Web{dots[idx % len(dots)]}   ")
            sys.stdout.flush()
            idx += 1
            time.sleep(0.5)
    
    def _call_starts(self, place: int):
        """Tell the app's tool line that call number `place` (from 0) of this step starts now: it shows the one that runs."""
        if self.tool_callback:
            try:
                self.tool_callback("running", {"index": place})
            except Exception as e:
                logger.error(f"tool_callback(running) failed: {e}")

    def _safe_cli_emit(self, event_type: str, *args):
        """Invoke self.cli_callback safely; never let a callback exception bubble up."""
        if self.cli_callback:
            try:
                self.cli_callback(event_type, *args)
            except Exception as e:
                logger.error(f"cli_callback({event_type}) failed: {e}")

    def _spawn_cli_external_terminal(self, cli_cmd: list, task_description: str):
        """Spawn the CLI sub-agent in a new visible Terminal.app window on macOS.

        Uses osascript to open Terminal.app and run the same `cli_cmd` the
        piped path would run. The user sees the sub-agent's live output in
        its own window. Completion is still detected via the result-file
        watcher, so we don't need a Popen handle here. Returns None.
        """
        repo_root = os.getcwd()
        inner = " ".join(shlex.quote(arg) for arg in cli_cmd)
        shell_line = f"cd {shlex.quote(repo_root)} && {inner}"
        # Escape for the AppleScript string literal: backslashes then double-quotes.
        escaped = shell_line.replace("\\", "\\\\").replace('"', '\\"')
        title = task_description[:60].replace('"', "'")
        apple_script = (
            f'tell application "Terminal"\n'
            f'  activate\n'
            f'  do script "{escaped}"\n'
            f'  set custom title of front window to "CLI Agent: {title}"\n'
            f'end tell'
        )
        try:
            subprocess.Popen(["osascript", "-e", apple_script])
            debug_log(f"CLI sub-agent launched in external Terminal.app window: {task_description[:80]}")
        except Exception as e:
            debug_log(f"Failed to spawn external Terminal for CLI sub-agent: {e}", "ERROR")
        return None

    def _read_cli_stream(self, pipe, task_id: str, stream: str):
        """Reader thread: forwards each line from a subprocess pipe to the frontend.

        Loops until the pipe closes (subprocess exit). Each line emits a 'task_line'
        event tagged with task_id and stream ("out" or "err").
        """
        if pipe is None:
            logger.warning(f"_read_cli_stream({task_id}, {stream}): pipe is None")
            return
        logger.info(f"_read_cli_stream alive ({task_id}, {stream})")
        line_count = 0
        try:
            for raw in iter(pipe.readline, b""):
                if not raw:
                    break
                try:
                    line = raw.decode("utf-8", errors="replace").rstrip("\r\n")
                except Exception:
                    line = str(raw)
                if line == "" and stream == "err":
                    # don't spam empty stderr lines
                    continue
                if line.startswith(CODER_UI_MARKER):
                    self._handle_coder_marker(line, task_id)
                    continue
                line_count += 1
                if line_count <= 3 or line_count % 50 == 0:
                    logger.info(f"_read_cli_stream({task_id}, {stream}) line #{line_count}: {line[:120]}")
                self._safe_cli_emit("task_line", task_id, line, stream)
        except Exception as e:
            logger.error(f"_read_cli_stream({task_id}, {stream}) error: {e}")
        finally:
            logger.info(f"_read_cli_stream done ({task_id}, {stream}, total={line_count} lines)")
            try:
                pipe.close()
            except Exception:
                pass

    def _handle_coder_marker(self, line: str, task_id: str):
        """A marker line from a piped coder (AutoCua/coder/__main__.py), taken off
        its output and passed on: `token_usage` to Shell use's memory bar,
        `todo_update` to the coder card's checklist (tagged with its task_id),
        the coder's subagents as the card's subagent bots (subagent_start
        under this task_id, subagent_line, subagent_end), and Coder mode's
        `ask`, a question for the user (_answer_coder)."""
        try:
            payload = json.loads(line[len(CODER_UI_MARKER):])
        except Exception as e:
            logger.error(f"Bad coder marker: {e} | line={line[:200]!r}")
            return
        args = payload.get("args") or []
        event = payload.get("event")
        if event == "token_usage":
            self._safe_cli_emit("token_usage", args[0] if args else {})
        elif event == "todo_update":
            self._safe_cli_emit("todo_update", task_id, args[0] if args else "")
        # The coder's subagents, as the card's subagent bots: start (under
        # this coder's task_id), each output line, end.
        elif event == "subagent_start":
            self._safe_cli_emit("subagent_start", task_id, args[0] if args else "",
                                args[1] if len(args) > 1 else "")
        elif event == "subagent_line":
            self._safe_cli_emit("subagent_line", args[0] if args else "",
                                args[1] if len(args) > 1 else "", args[2] if len(args) > 2 else "out")
        elif event == "subagent_end":
            self._safe_cli_emit("subagent_end", args[0] if args else "",
                                args[1] if len(args) > 1 else "complete", args[2] if len(args) > 2 else "")
        # Coder mode's question, asked off this reader, so the coder's other
        # lines (its subagents') keep coming meanwhile.
        elif event == "ask":
            with self._cli_agent_lock:
                proc = next((t.get("subprocess") for t in self._cli_tasks
                             if t["result_file"].stem == task_id), None)
            threading.Thread(target=self._answer_coder, args=(proc, args), daemon=True).start()

    def _answer_coder(self, proc, args):
        """A coder's question (its `ask` marker: [tool, question, options]),
        asked through cli_ask, which holds till the user answers. The answer
        goes down the coder's stdin as one JSON line: {"pick", "text"}, or {}
        when none came (the run stopped, or the user left the question waiting)."""
        tool, question, options = (list(args) + ["", "", []])[:3]
        answer = None
        if self.cli_ask:
            try:
                answer = self.cli_ask(str(tool), str(question), [str(o) for o in options or []])
            except Exception as e:
                logger.error(f"cli_ask failed: {e}")
        line = {"pick": answer[0], "text": answer[1]} if isinstance(answer, tuple) else {}
        try:
            proc.stdin.write((json.dumps(line) + "\n").encode("utf-8"))
            proc.stdin.flush()
        except Exception:
            pass   # the coder is gone already (Stop)

    def _cli_agent_complete_callback(self, result: dict, result_file: Path):
        """Callback when CLI agent finishes execution"""
        task_id = result_file.stem
        with self._cli_agent_lock:
            # Move from active to completed
            agent_id = next((t.get("id") for t in self._cli_tasks if t["result_file"] == result_file), None)
            self._cli_tasks = [t for t in self._cli_tasks if t["result_file"] != result_file]
            self._report_sub_agent(agent_id, "coder_agent",
                                   result.get("task", "Unknown task"),
                                   result.get("summary", "Completed"),
                                   result.get("status", "complete"))
            logger.info(f"CLI Agent completed: {result.get('summary', 'No summary')}")

        # Notify frontend that this task ended
        self._safe_cli_emit("task_end", task_id, result.get("status", "complete"), result.get("summary", ""))
        self._end_await_if_idle()

    def _end_await_if_idle(self):
        """Close the streaming UI once no coder is left to show. A hold that ends
        early (another sub-agent finished first) leaves it open, so the coder
        still at work keeps its card."""
        with self._cli_agent_lock:
            if not self._cli_await_active or len(self._cli_tasks) > 0:
                return
            self._cli_await_active = False
        self._safe_cli_emit("await_end")

    def _report_sub_agent(self, agent_id, agent: str, task: str, summary: str, status: str):
        """A sub-agent is done: queue its report for the main agent, under the
        slot id it knows, and flip its row. The slot stays held until the report
        is handed over. Call with _cli_agent_lock held."""
        row = next((r for r in self._sub_agents if r["id"] == agent_id), None)
        self._cli_completed.append({
            "id": row["slot"] if row else agent_id,
            "agent": agent,
            "task": task,
            "summary": summary,
            "status": status
        })
        if row is not None:
            row["status"] = status
            row["reported"] = True

    def _end_sub_box(self, agent_id: int, status: str):
        """Close a browser / iOS / Android sub-agent's box in the chat, once: Stop and
        the run's watcher can both get here."""
        with self._cli_agent_lock:
            if agent_id in self._sub_ended:
                return
            self._sub_ended.add(agent_id)
        self._safe_cli_emit("sub_end", agent_id, status)

    def _relay_sub_agent(self, agent_id: int, live: dict):
        """One pass of a browser / iOS / Android run's live view to its box in the chat:
        the tool-flow events and the newest screen its child wrote to the run's
        folder (events.jsonl and frame.jpg, see universal_tool/browser_agent_child), and
        the new lines of its notes. Any read may fail: stop() and outcome()
        delete folders from other threads."""
        if self.cli_callback is None or agent_id in self._sub_ended:
            return   # no app to show it, or its box is already closed
        for line in _read_new_lines(live["dir"] / "events.jsonl", live, "events_at"):
            try:
                row = json.loads(line)
            except ValueError:
                continue
            if not isinstance(row, dict):
                continue
            if row.get("k") == "flow":
                self._safe_cli_emit("sub_flow", agent_id, str(row.get("ev") or ""), row.get("p") or "")
            elif row.get("k") == "frame":
                live["frame_due"] = True
        if live.get("frame_due"):
            # Only the newest screen: the child swaps frame.jpg in whole each time
            try:
                frame = base64.b64encode((live["dir"] / "frame.jpg").read_bytes()).decode("ascii")
            except OSError:
                frame = ""   # tried again on the next pass
            if frame:
                live["frame_due"] = False
                self._safe_cli_emit("sub_frame", agent_id, frame)
        try:
            fresh = live["notes"].stat().st_mtime >= live["since"]
        except OSError:
            fresh = False
        if fresh:
            for line in _read_new_lines(live["notes"], live, "notes_at"):
                self._safe_cli_emit("sub_note", agent_id, line)

    def _watch_browser_agent(self, agent_id: int, run: dict):
        """Watcher thread: shows one browser agent live in its box in the chat,
        about three times a second, then reports it"""
        from AutoCua.universal_tool.browser_agent import service as browser_agent
        live = {"dir": run["result_file"].parent, "since": 0,
                "notes": browser_agent._WEB_SCRATCHPAD / run["session_id"] / "milestone" / "milestone.md"}
        while True:
            exited = run["subprocess"].poll() is not None
            self._relay_sub_agent(agent_id, live)
            # outcome() clears the run's notes once the child is gone, so it is
            # asked only after a pass that came after the exit, or once time is up
            if exited or time.monotonic() > run["deadline"]:
                outcome = browser_agent.outcome(run)
                if outcome is not None:
                    break
            time.sleep(0.3)
        summary, status = outcome
        # Its box closes however the run ended, also when Stop or the end of
        # the request already cleared the list below
        self._end_sub_box(agent_id, status)
        with self._cli_agent_lock:
            task = next((t for t in self._browser_tasks if t["id"] == agent_id), None)
            if task is None:
                return   # the run was stopped and its list cleared: nobody is left to tell
            self._browser_tasks = [t for t in self._browser_tasks if t["id"] != agent_id]
            self._report_sub_agent(agent_id, "browser_agent", task["task"], summary, status)
            logger.info(f"Browser Agent {agent_id} finished: {status}")

    def _watch_ios_agent(self, agent_id: int, run: dict):
        """Watcher thread: shows one ios_agent run live in its box in the chat,
        about three times a second, then reports it. A phone that goes away
        mid-run ends the run at once."""
        from .tool import ios_agent
        # Its notes are the iOS agent's one shared scratchpad, wiped when the
        # child starts: a file older than this run is an earlier run's
        live = {"dir": run["result_file"].parent, "since": run["started"],
                "notes": ios_agent._IOS_SCRATCHPAD / "milestone" / "milestone.md"}
        while True:
            # Stop reaches the phone at once, not only when the run unwinds
            # (the main agent may be parked in a model call for a while).
            if self.stop_event and self.stop_event.is_set() and not run.get("stopped"):
                ios_agent.stop(run)
            self._relay_sub_agent(agent_id, live)
            outcome = ios_agent.outcome(run, phone_online=(self.phone_state() == "online"))
            if outcome is not None:
                break
            time.sleep(0.3)
        # The child is gone: the last of what it wrote (outcome() keeps the notes)
        self._relay_sub_agent(agent_id, live)
        summary, status = outcome
        # Its box closes however the run ended, also when Stop or the end of
        # the request already cleared the list below
        self._end_sub_box(agent_id, status)
        with self._cli_agent_lock:
            task = next((t for t in self._ios_tasks if t["id"] == agent_id), None)
            if task is None:
                return   # the run was stopped and its list cleared: nobody is left to tell
            self._ios_tasks = [t for t in self._ios_tasks if t["id"] != agent_id]
            self._report_sub_agent(agent_id, "ios_agent", task["task"], summary, status)
            logger.info(f"iOS Agent {agent_id} finished: {status}")

    def _watch_android_agent(self, agent_id: int, run: dict):
        """Watcher thread: shows one android_agent run live in its box in the
        chat, about three times a second, then reports it. A phone that goes
        away mid-run ends the run at once."""
        from AutoCua.universal_tool.android_agent import service as android_agent
        # Its notes are the Android agent's one shared scratchpad, wiped when
        # the child starts: a file older than this run is an earlier run's
        live = {"dir": run["result_file"].parent, "since": run["started"],
                "notes": android_agent._ANDROID_SCRATCHPAD / "milestone" / "milestone.md"}
        while True:
            # Stop reaches the phone at once, not only when the run unwinds
            # (the main agent may be parked in a model call for a while).
            if self.stop_event and self.stop_event.is_set() and not run.get("stopped"):
                android_agent.stop(run)
            self._relay_sub_agent(agent_id, live)
            outcome = android_agent.outcome(run, phone_online=(self.android_state() == "online"))
            if outcome is not None:
                break
            time.sleep(0.3)
        # The child is gone: the last of what it wrote (outcome() keeps the notes)
        self._relay_sub_agent(agent_id, live)
        summary, status = outcome
        # Its box closes however the run ended, also when Stop or the end of
        # the request already cleared the list below
        self._end_sub_box(agent_id, status)
        with self._cli_agent_lock:
            task = next((t for t in self._android_tasks if t["id"] == agent_id), None)
            if task is None:
                return   # the run was stopped and its list cleared: nobody is left to tell
            self._android_tasks = [t for t in self._android_tasks if t["id"] != agent_id]
            self._report_sub_agent(agent_id, "android_agent", task["task"], summary, status)
            logger.info(f"Android Agent {agent_id} finished: {status}")

    def phone_state(self) -> str:
        """ios_agent's line in <sub_agents>: online, checking or offline."""
        try:
            return self.phone.state() if self.phone is not None else "offline"
        except Exception:
            return "offline"

    def android_state(self) -> str:
        """android_agent's line in <sub_agents>: online, checking or offline."""
        try:
            return self.android.state() if self.android is not None else "offline"
        except Exception:
            return "offline"

    def release_android(self):
        """End of the main agent's request: android_agent runs stop and the
        phone check is let go."""
        with self._cli_agent_lock:
            android_runs = [t["run"] for t in self._android_tasks]
            self._android_tasks.clear()
        link, self.android = self.android, None
        if android_runs:
            from AutoCua.universal_tool.android_agent import service as android_agent
            for run in android_runs:
                android_agent.stop(run)
        if link is not None:
            link.release()

    def release_phone(self):
        """End of the main agent's request: ios_agent runs stop, the phone
        window closes and the phone is let go."""
        with self._cli_agent_lock:
            ios_runs = [t["run"] for t in self._ios_tasks]
            self._ios_tasks.clear()
        phone, self.phone = self.phone, None
        if ios_runs:
            from .tool import ios_agent
            for run in ios_runs:
                ios_agent.stop(run)
        if phone is not None:
            phone.release()

    def slot_ids(self) -> dict:
        """Every sub-agent type's slot ids, in id order. They are numbered on
        across the types: coder_agent 1-4, browser_agent 5-8, then the phones,
        9 and 10. The phone that came online first takes 9 (android_agent
        when both are there, or neither is yet) and keeps its id for the
        request."""
        for agent in PHONE_AGENTS:
            state = self.phone_state() if agent == "ios_agent" else self.android_state()
            if state == "online" and agent not in self._phones_online:
                self._phones_online.append(agent)
        phones = self._phones_online + [a for a in PHONE_AGENTS if a not in self._phones_online]
        ids, first = {}, 1
        for agent in [a for a in SUB_AGENT_TYPES if a not in PHONE_AGENTS] + phones:
            ids[agent] = list(range(first, first + SUB_AGENT_SLOTS[agent]))
            first += SUB_AGENT_SLOTS[agent]
        return ids

    def _free_slot(self, agent: str):
        """The lowest id of `agent` no row holds, or None when all are busy.
        Asked BEFORE a sub-agent starts, so a busy type starts nothing."""
        ids = self.slot_ids().get(agent, [])
        with self._cli_agent_lock:
            held = {r["slot"] for r in self._sub_agents if r["agent"] == agent and not r["seen"]}
        return next((n for n in ids if n not in held), None)

    def _slots_busy(self, agent: str) -> dict:
        """The sub_agent answer when every slot of `agent` is busy: nothing started."""
        ids = self.slot_ids().get(agent) or [0]
        message = (f"Not started: all {len(ids)} {agent} slots (ids {ids[0]}-{ids[-1]}) are busy. "
                   f"Wait for one of them to finish (agent_wait), then start this one." if len(ids) > 1 else
                   f"Not started: {agent} id {ids[0]} is busy. Wait for it to finish (agent_wait), "
                   f"then start this one.")
        return {"status": "error", "action": "tool", "tool": "sub_agent", "agent_type": agent,
                "message": message}

    def _register_sub_agent(self, agent: str, task: str, slot: int) -> int:
        """Add a started sub-agent to the registry in `slot` and return its hidden id"""
        with self._cli_agent_lock:
            self.sub_agent_last_id += 1
            self._sub_agents.append({"id": self.sub_agent_last_id, "agent": agent, "slot": slot,
                                     "task": task, "status": "pending", "reported": False, "seen": False})
            return self.sub_agent_last_id

    def get_sub_agents(self) -> list:
        """Rows of the sub-agent registry, for the main agent's <sub_agents> block"""
        with self._cli_agent_lock:
            return [dict(row) for row in self._sub_agents]

    def take_sub_agent_reports(self) -> list:
        """Hand over the finished reports the main agent has not seen yet, and
        forget them. Their slots are free from now on."""
        with self._cli_agent_lock:
            reports = list(self._cli_completed)
            self._cli_completed.clear()
            for row in self._sub_agents:
                if row.get("reported"):
                    row["seen"] = True
            return reports

    def phone_connecting(self, agent: str) -> bool:
        """The phone of `agent` (ios_agent / android_agent) is still being
        connected. An iPhone connect goes on past its first check (PhoneLink
        reads offline then), so its slot says connecting, not offline."""
        link = self.phone if agent == "ios_agent" else self.android
        try:
            if (self.phone_state() if agent == "ios_agent" else self.android_state()) == "checking":
                return True
            return bool(link is not None and getattr(link, "connecting", None) and link.connecting())
        except Exception:
            return False

    def stop_cli_agent(self):
        """Terminate all CLI agent subprocesses if running"""
        terminated_ids = []
        with self._cli_agent_lock:
            for task_entry in self._cli_tasks:
                proc = task_entry.get("subprocess")
                if proc and proc.poll() is None:
                    try:
                        proc.terminate()
                        logger.info(f"CLI Agent subprocess terminated: {task_entry.get('task', 'unknown')}")
                    except Exception as e:
                        logger.error(f"Error terminating CLI subprocess: {e}")
                rf = task_entry.get("result_file")
                if rf is not None:
                    terminated_ids.append(rf.stem)
            self._cli_tasks.clear()
            self._cli_completed.clear()
            # Every slot is free again: the runs go down below
            for row in self._sub_agents:
                if row["status"] == "pending":
                    row["status"] = "stopped"
                row["seen"] = True
            box_ids = [t["id"] for t in self._browser_tasks + self._ios_tasks + self._android_tasks]
            browser_runs = [t["run"] for t in self._browser_tasks]
            self._browser_tasks.clear()
            ios_runs = [t["run"] for t in self._ios_tasks]
            self._ios_tasks.clear()
            android_runs = [t["run"] for t in self._android_tasks]
            self._android_tasks.clear()

        # Their boxes in the chat close at once: a child can take seconds to stop
        for agent_id in box_ids:
            self._end_sub_box(agent_id, "stopped")

        # Browser agents go down with the run; the browser itself stays up
        if browser_runs:
            from AutoCua.universal_tool.browser_agent import service as browser_agent
            for run in browser_runs:
                browser_agent.stop(run)
        # So do ios_agent runs; the phone stays connected until the request ends
        if ios_runs:
            from .tool import ios_agent
            for run in ios_runs:
                ios_agent.stop(run)
        # And android_agent runs (their helper goes with the child)
        if android_runs:
            from AutoCua.universal_tool.android_agent import service as android_agent
            for run in android_runs:
                android_agent.stop(run)

        # Notify frontend that any pills for these tasks are done (stopped)
        for task_id in terminated_ids:
            self._safe_cli_emit("task_end", task_id, "stopped", "Stopped by user")
        if self._cli_await_active:
            self._safe_cli_emit("await_end")
            self._cli_await_active = False
        
    def _end_shell_card(self, card):
        """The app's terminal card shows the result of a shell command for 2
        seconds and then fades (screenshot slides up), while the agent works
        on: no tool waits for it. A newer command has the card by then: it
        stays."""
        time.sleep(2)
        if card == self._shell_card:
            self.shell_callback("end")

    def _elements_of(self, action):
        """The elements the tool call `action` works on, by their ids: those of
        Accessibility."""
        kind, known = action.get("type"), self.controller_service.elements_mapping
        ids = (str(action.get("value")).split(" to ") if kind == "drag_drop"
               else [str(action.get("id"))] if kind in ("left_click", "right_click", "input", "scroll") else [])
        found = {i.strip(): known.get(i.strip()) or {} for i in ids}
        return {i: info for i, info in found.items() if info.get("ax_element") is not None}

    def _note_places(self, actions):
        """Before the first tool of a step: what takes a press at the place of
        each element that a later one works on (what_takes), for the watchdog.
        About 1 ms an element, 0.3 s at most. Chrome, Brave and Electron apps
        can answer with an old place first: when it is not the element that is
        named, it is asked again two frames later, twice at most."""
        self._takes, late, service = {}, time.monotonic() + 0.3, self.controller_service
        for action in actions[1:]:
            for i, info in self._elements_of(action).items() if action.get("type") != "scroll" else ():
                element = info["ax_element"]
                for rest in (0.0, 0.03, 0.03) if i not in self._takes else ():
                    if time.monotonic() < late and self._takes.get(i) != element and frame_now(element, 0.3):
                        time.sleep(rest)
                        self._takes[i] = what_takes(element, *service._get_click_coords_for_element(info))

    def watchdog(self, action, before, ended, scrolled=False):
        """The tools of a step run one after another. The one `before`, done at
        `ended`, can move the element that the next one, `action`, works on (a
        part of the page opens, the page scrolls), or leave something on top of
        it (a menu that fades out). So right before `action` starts, its element
        is looked at live, through Accessibility, until a press lands on it:
          - it stands, or moves so slowly that the press stays on it. The press
            takes its place at that very moment, and follows it until the button
            is let go (_live_rects and _let_go in service.py).
          - its app names it as what is at that place. What took a press there
            before the step began (_note_places) will do after 0.6 s: a link
            laid over it stays, a list that closes is gone by then. Where the
            app names nothing, it goes after 0.3 s.
        A look takes about 1 ms, and after 1 s nothing more is waited for. A
        key or a point has no element: only _rest_between. Text
        goes where the cursor is, so for it the cursor is looked at
        (_wait_for_cursor).

        Gives None, or the error of a tool that is not to run: its element is
        out of view or covered by now, and a press would land on something
        else. So is one that is gone after a scroll in this step (`scrolled`):
        a long list drops the rows that leave the view."""
        after, service = action.get("type"), self.controller_service
        elements, began = self._elements_of(action), time.monotonic()
        rest = _rest_between(before, after, bool(elements))
        for i, info in elements.items() if not before == after == "scroll" else ():
            element, takes, there, still = info["ax_element"], self._takes.get(i), False, False
            at, seen, since, point = frame_now(element), None, 0.0, None
            while at and not (self.stop_event and self.stop_event.is_set()):
                now = time.monotonic()
                if at != seen or point is None:
                    point = service._get_click_coords_for_element(info)
                there = is_at(element, *point)
                still = not there and (takes is None or (takes != element and is_at(takes, *point)))
                near = min(10, (at.right - at.left) / 4, (at.bottom - at.top) / 4)
                if seen is None or max(abs(at.left - seen.left), abs(at.top - seen.top)) > near:
                    seen, since = at, now
                elif now - since >= 0.03 and now - ended >= rest and (
                        there or after == "scroll" or (still and now - began >= (0.3 if takes is None else 0.6))):
                    break
                if now - began > 1.0:
                    there = there or still or service.nothing_new_over(info, *point)
                    break
                time.sleep(0.005)
                at = frame_now(element)
            if after != "scroll" and (not (there or still) if at else scrolled):
                return {"status": "error", "action": after, "index": i,
                        "message": f"Element {i} is not in view any more: the tools before it scrolled it away or "
                                   "covered it. Nothing was done on it. Scroll to make it visible first."}
        time.sleep(max(0.0, ended + rest - time.monotonic()))
        if after == "typewrite":
            self._wait_for_cursor(before, ended)
        elif before == "right_click" and after == "hotkey" and not service.agent_screen:
            service.wait_for_context_menu(ended + 1.0)
        return None

    def _clicked_field(self, ended):
        """Before an input into the element that the tool before it, done at
        `ended`, clicked: the text field that has the cursor since then, or
        None. input writes there and does not click again: what the first
        click opened can lie over the element by now, with the cursor in a box
        of its own (the calendar of Google Flights: the second click chose a
        day in it)."""
        time.sleep(max(0.0, ended + _rest_between("left_click", "typewrite", False) - time.monotonic()))
        field = self.controller_service.cursor_field()
        new = field is not None and (field != self._cursor[0] or self.controller_service.was_clicked(field))
        return field if new else None

    def _wait_for_cursor(self, before, ended):
        """Before typewrite: until a text field has the cursor. After a click,
        1 s at most: the field clicked, or another one than had it before
        (`_cursor`): a box that opens takes it when it is there, and until then
        the text would go into the field it was in. After a key, 0.5 s at most:
        any field, when one had it before or the key is a combination (Cmd+F).
        A calculator and a spreadsheet have none: a plain key is not waited
        for there."""
        clicked, service = before in ("left_click", "right_click"), self.controller_service
        field, keys = self._cursor
        late = ended + (1.0 if clicked else 0.5 if before == "hotkey" and (field is not None or "+" in keys) else 0.0)
        while time.monotonic() < late and not (self.stop_event and self.stop_event.is_set()):
            now = service.cursor_field()
            if now is not None and (not clicked or now != field or service.was_clicked(now)):
                break
            time.sleep(0.01)

    def route_action(self, action_data):
        """
        Route actions to appropriate service based on action type
        
        Args:
            action_data (list): The action list from LLM response
            
        Returns:
            dict: Result of the action execution
        """
        acting = False           # `_acting` is held: a step that sends input to the Agent screen is in flight
        sent = None              # the last tool of this step that worked on the screen or ran a command, and when it was done
        scrolled = False         # one of them was a scroll
        menu = False             # the last one closes the menu that is open, if one is
        try:
            # Kept on the controller too: a turn that ends early (a failed action, Stop) returns that
            # one result, and the loop gives the other calls theirs from here (each_result, computer/service.rs).
            results = self.turn_results = []
            skip_reason = None   # set by agent_wait: the rest of the turn is not run
            self._cursor = (None, "")
            self._note_places(action_data)

            for place, action_item in enumerate(action_data, 1):
                if acting:       # the step before this one is over
                    self._acting.release()
                    acting = False
                # Check stop before every action
                if self.stop_event and self.stop_event.is_set():
                    self.controller_service.release_all_inputs()
                    return {"status": "stopped", "action": "stop", "message": "Stopped by user"}

                if skip_reason:
                    results.append({"status": "skipped", "action": action_item.get("type"),
                                    "message": skip_reason})
                    continue
                
                action_type = action_item.get("type")
                
                if not action_type:
                    logger.warning(f"Action item missing 'type' field: {action_item}")
                    continue

                # An Agent screen run: a tool that does not work on the Agent
                # screen yet says so. The ones that do (shell so far) have
                # their Agent screen branch where the tool is.
                if self._control == 'agent_screen':
                    refused = self._not_on_agent_screen(action_item)
                    if refused:
                        return refused
                    # Take back (take_back): the person takes an app of theirs back from the agent.
                    # A step that sends input waits while one leaves, and holds `_acting` so the next
                    # one to leave waits for it. Once an app has left, this step and the rest of the
                    # turn were planned on the old look: not run, and their reply says why.
                    if action_type in _SCREEN_INPUT:
                        late = time.monotonic() + 2 * _TAKE_BACK_WAIT
                        while not acting:
                            if self.stop_event and self.stop_event.is_set():
                                self.controller_service.release_all_inputs()
                                return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
                            if self.controller_service.leaving and time.monotonic() < late:
                                time.sleep(0.01)       # an app is leaving: its move takes `_acting` first
                            else:
                                acting = self._acting.acquire(timeout=0.05)
                    skip_reason = self._taken_back_note()
                    if skip_reason:
                        if acting:
                            self._acting.release()
                            acting = False
                        results.append({"status": "skipped", "action": action_type, "message": skip_reason})
                        continue

                self._call_starts(place - 1)

                # One after another: the app has taken the tool before this one, and what this one works on is there
                field = None
                if sent and (action_type in _SCREEN_INPUT or action_type in ("shell", "screenshot")):
                    if menu and self.controller_service.wait_for_menu():
                        sent = (sent[0], time.monotonic())       # the app hears of the choice only now
                    if _input_after_click(action_data, place - 1):
                        field = self._clicked_field(sent[1])
                    lost = self.watchdog(action_item, *sent, scrolled) if field is None else None
                    if self.stop_event and self.stop_event.is_set():
                        self.controller_service.release_all_inputs()
                        return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
                    if lost:
                        results.append(lost)
                        return lost
                if _input_after_click(action_data, place) or action_type in ("left_click", "right_click", "hotkey") and any(
                        later.get("type") == "typewrite" for later in action_data[place:]):
                    self._cursor = (self.controller_service.cursor_field(), str(action_item.get("value")))

                if action_type == "left_click":
                    element_id = action_item.get("id")
                    clicks = action_item.get("clicks", 1)
                    if clicks == 3:
                        result = self.controller_service.triple_click(element_id)
                    elif clicks == 2:
                        result = self.controller_service.double_click(element_id)
                    else:
                        result = self.controller_service.click(element_id)
                    results.append(result)
                    if result.get("status") == "error":
                        return result
                
                elif action_type == "input":
                    element_id = action_item.get("id")
                    text_value = action_item.get("value")
                    result = self.controller_service.input(element_id, text_value, field)
                    results.append(result)
                    if result.get("status") == "error":
                        return {
                            "status": "error",
                            "action": "input",
                            "results": results,
                            "message": f"Input insertion in element {element_id} failed"
                        }
                
                elif action_type == "scroll":
                    element_id = action_item.get("id")
                    direction = action_item.get("direction")
                    result = self.controller_service.scroll(element_id, direction)
                    results.append(result)
                    if result.get("status") == "error":
                        return {
                            "status": "error",
                            "action": "scroll",
                            "results": results,
                            "message": f"Scroll on element {element_id} failed"
                        }
                
                elif action_type == "typewrite":
                    text_value = action_item.get("value")
                    result = self.controller_service.typewrite(text_value)
                    results.append(result)
                    if result.get("status") == "error":
                        return result
                        
                        
                elif action_type == "right_click":
                    element_id = action_item.get("id")
                    result = self.controller_service.right_click(element_id)
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                elif action_type == "hotkey":
                    combo_value = action_item.get("value")
                    # An Agent screen run: pressed in the agent's app there
                    # (ControllerService.hotkey_on_agent_screen), never on the
                    # person's keyboard, which the hotkey service presses.
                    if self._control == 'agent_screen':
                        result = self.controller_service.hotkey_on_agent_screen(combo_value)
                    else:
                        result = self.hotkey_service.send(combo_value)
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                elif action_type == "switch_app":
                    # An app of <switch_app> on top, by its id there: on your screen made the front app
                    # (tool/switch_app.rs), on the Agent screen its window raised over the agent's other
                    # windows there (ControllerService.switch_app_on_agent_screen).
                    if self._control == 'agent_screen':
                        result = self.controller_service.switch_app_on_agent_screen(action_item.get("id"))
                    else:
                        result = switch_app(action_item.get("id"))
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                elif action_type == "ask_user":
                    # The Agent screen only: a question the person answers in the app (the method ask_user).
                    result = self.ask_user(action_item.get("value"))
                    results.append(result)
                    if result.get("status") in ("error", "stopped"):
                        return result
                    # The rest of the turn was chosen before the answer: held, and decided again with it.
                    skip_reason = "Not run: the user was asked meanwhile. Decide it again with their answer."

                elif action_type == "app_exchange":
                    # The Agent screen only: an app of it goes to the person's screen for something they
                    # do in it, or an app of theirs comes onto it (the method app_exchange).
                    result = self.app_exchange(action_item.get("action"), action_item.get("app"),
                                               action_item.get("value"), action_item.get("open"))
                    results.append(result)
                    if result.get("status") in ("error", "stopped"):
                        return result
                    # Another app is on the Agent screen now: the rest of the turn is not run on the old look.
                    skip_reason = "Not run: app_exchange changed what is on the Agent screen. Look at it again first."
                        
                elif action_type == "screenshot":
                    element_id = str(action_item.get("id"))
                    logger.info(f"Taking screenshot of element: {element_id}")
                    
                    if element_id not in self.controller_service.elements_mapping:
                        return {
                            "status": "error",
                            "action": "screenshot",
                            "index": element_id,
                            "message": f"Element index {element_id} not found"
                        }
                    
                    element_info = self.controller_service.elements_mapping[element_id]
                    rect = element_info.get('visible_rect') or element_info['rect']
                    
                    # An Agent screen run: cut from the Agent screen's picture
                    # (ControllerService.screenshot_on_agent_screen), into the
                    # same folder the screenshot service saves in.
                    if self._control == 'agent_screen':
                        result = self.controller_service.screenshot_on_agent_screen(
                            rect, element_id, self.screenshot_service.sandbox_workspace)
                    else:
                        result = self.screenshot_service.capture_element(rect, element_id)
                    result["index"] = element_id
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                elif action_type == "drag_drop":
                    raw_value = action_item.get("value", "")
                    parts = raw_value.split(" to ")
                    if len(parts) != 2 or not parts[0].strip().isdigit() or not parts[1].strip().isdigit():
                        return {
                            "status": "error",
                            "action": "drag_drop",
                            "message": f"Invalid drag_drop format: '{raw_value}'. Expected: '<from_id> to <to_id>' (e.g. '8 to 15')"
                        }
                    from_id = parts[0].strip()
                    to_id = parts[1].strip()
                    result = self.controller_service.drag_drop(from_id, to_id)
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                # The two for what has no element: no watchdog, as nothing there can be followed.
                elif action_type == "ground_click":
                    result = self.controller_service.ground_click(action_item.get("x"), action_item.get("y"),
                                                                  action_item.get("button"), action_item.get("clicks", 1))
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                elif action_type == "ground_drag":
                    result = self.controller_service.ground_drag(action_item.get("from_x"), action_item.get("from_y"),
                                                                 action_item.get("to_x"), action_item.get("to_y"))
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                elif action_type == "wait":
                    wait_time = float(action_item.get("value", "1"))
                    logger.info(f"Waiting for {wait_time} seconds...")
                    elapsed = 0.0
                    while elapsed < wait_time:
                        if self.stop_event and self.stop_event.is_set():
                            self.controller_service.release_all_inputs()
                            return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
                        time.sleep(min(0.5, wait_time - elapsed))
                        elapsed += 0.5
                    logger.info(f"Wait completed")
                    result = {"status": "success", "action": "tool", "tool": "wait", "duration": wait_time}
                    results.append(result)
                    sent = ("wait", 0.0)     # the step had its wait: the next tool only looks where its element is
                        
                elif action_type == "scan":
                    # Set here, as the call runs: a later action of the batch
                    # failing cannot lose it, and the last scan call wins.
                    value = str(action_item.get("value", "")).strip().lower()
                    if value not in ("on", "off"):
                        results.append({"status": "error", "action": "tool", "tool": "scan",
                                        "message": 'scan takes "on" or "off".'})
                        continue
                    if self.scan_on == (value == "on"):
                        message = f"Scan is already {value}."
                    elif value == "off":
                        message = ("Scan off: from the next step no screenshot, no <element_tree> "
                                   "and no screen tools, until you call scan on.")
                    else:
                        message = "Scan on: the screenshot, the <element_tree> and every tool come back from the next step."
                    self.scan_on = value == "on"
                    results.append({"status": "success", "action": "tool", "tool": "scan",
                                    "value": value, "message": message})

                elif action_type == "web":
                    query = action_item.get("value")
                    logger.info(f"Performing web search: {query}")

                    if self.web_callback:
                        self.web_callback("start")

                    self._stop_loading = False
                    loading_thread = threading.Thread(target=self._web_loading_animation)
                    loading_thread.daemon = True
                    loading_thread.start()

                    try:
                        web_service = WebService(self.provider, self.model, self.api_key,
                                                 stop_event=self.stop_event)
                        web_result = web_service.search(query)
                    finally:
                        self._stop_loading = True
                        loading_thread.join(timeout=1)
                        # Clear the in-place text only in TTY mode — in piped subprocess
                        # this would just dump 50 spaces + carriage returns into the
                        # parent's reader buffer.
                        if sys.stdout.isatty():
                            sys.stdout.write("\r" + " " * 50 + "\r")
                            sys.stdout.flush()

                        if self.web_callback:
                            self.web_callback("end")

                    # The browser-agent fallback can run for minutes and honours
                    # stop by returning early — take the normal stopped path.
                    if self.stop_event and self.stop_event.is_set():
                        self.controller_service.release_all_inputs()
                        return {"status": "stopped", "action": "stop", "message": "Stopped by user"}

                    # WebService reports a failed search inside its text
                    failed = str(web_result).startswith("{\ntool: web,\nstatus: error,")
                    result = {
                        "status": "error" if failed else "success",
                        "action": "tool",
                        "tool": "web",
                        "query": query,
                        "result": web_result
                    }
                    results.append(result)

                elif action_type == "agent_wait":
                    # AWAIT MODE: hold the pipeline for ONE sub-agent, by its slot. The
                    # hold also ends when another sub-agent finishes first, so a report
                    # is never kept back; the main agent then holds again if it needs to.
                    agent_type = action_item.get("agent_type", "coder_agent")
                    try:
                        agent_id = int(action_item.get("agent_id", 0))
                    except (TypeError, ValueError):
                        agent_id = 0
                    reason = action_item.get("value", "")
                    logger.info(f"Agent wait triggered for {agent_type} {agent_id}: {reason}")

                    ids = self.slot_ids()
                    # The run in that slot now, until its report is handed over
                    row = next((r for r in self.get_sub_agents() if r["agent"] == agent_type
                                and r["slot"] == agent_id and not r["seen"]), None)
                    if agent_id not in ids.get(agent_type, []):
                        own = ids.get(agent_type)
                        if not own:
                            message = f"Unknown agent_type '{agent_type}'. Use one of: {', '.join(SUB_AGENT_TYPES)}."
                        else:
                            message = (f"{agent_type} has ids {own[0]}-{own[-1]}." if len(own) > 1 else
                                       f"{agent_type} has id {own[0]}.")
                            other = next((t for t, n in ids.items() if agent_id in n), None)
                            if other:
                                message += f" Id {agent_id} is {other}."
                        results.append({
                            "status": "error",
                            "action": "tool",
                            "tool": "agent_wait",
                            "message": message
                        })
                        skip_reason = "Not run: the agent_wait before it failed, so nothing was held for."
                    elif row is None:
                        results.append({
                            "status": "success",
                            "action": "agent_wait",
                            "agent_type": agent_type,
                            "agent_id": agent_id,
                            "reason": reason,
                            "completed": [],
                            "message": f"No {agent_type} run holds id {agent_id}: nothing to wait for."
                        })
                    else:
                        run_key = row["id"]   # the hidden id of the run in that slot
                        # Notify frontend only if a coder is in flight (its card lives in
                        # the streaming UI), so any other hold doesn't flash it.
                        if row["status"] == "pending" and agent_type == "coder_agent" and not self._cli_await_active:
                            self._cli_await_active = True
                            self._safe_cli_emit("await_start", reason)

                        # Hold until that sub-agent is done, or any report is ready
                        while True:
                            if self.stop_event and self.stop_event.is_set():
                                self.stop_cli_agent()
                                self.controller_service.release_all_inputs()
                                return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
                            with self._cli_agent_lock:
                                still_running = any(r["id"] == run_key and r["status"] == "pending"
                                                    for r in self._sub_agents)
                                if not still_running or len(self._cli_completed) > 0:
                                    break
                            time.sleep(1)

                        # The reports stay queued: the main driver takes them for the
                        # report step that follows. This is a copy for the tool result.
                        with self._cli_agent_lock:
                            completed = list(self._cli_completed)

                        logger.info(f"Agent wait over: {len(completed)} report(s) ready")

                        self._end_await_if_idle()

                        result = {
                            "status": "success",
                            "action": "agent_wait",
                            "agent_type": agent_type,
                            "agent_id": agent_id,
                            "reason": reason,
                            "completed": completed
                        }
                        if still_running:
                            result["message"] = (f"{agent_type} id {agent_id} is still running; another sub-agent "
                                                 f"finished first. Call agent_wait again to keep holding for it.")
                            skip_reason = (f"Not run: the hold ended before {agent_type} id {agent_id} "
                                           f"finished. Call it again once that sub-agent is done.")
                        elif not completed:
                            result["message"] = (f"{agent_type} id {agent_id} already finished ({row['status']}) "
                                                 f"and its report was delivered earlier.")
                        results.append(result)

                elif action_type == "sub_agent" and action_item.get("agent_type", "coder_agent") not in SUB_AGENT_TYPES:
                    results.append({
                        "status": "error",
                        "action": "tool",
                        "tool": "sub_agent",
                        "message": (f"Unknown agent_type '{action_item.get('agent_type')}'. "
                                    f"Use one of: {', '.join(SUB_AGENT_TYPES)}.")
                    })

                elif action_type == "sub_agent" and action_item.get("agent_type") == "browser_agent":
                    # DISPATCH MODE: start a browser agent in the first free slot
                    # (each one works in a tab of its own, universal_tool/browser_agent_child)
                    task_description = action_item.get("value", "")
                    slot = self._free_slot("browser_agent")
                    from AutoCua.universal_tool.browser_agent import service as browser_agent
                    run = None
                    if slot is None:
                        results.append(self._slots_busy("browser_agent"))
                    else:
                        logger.info(f"Starting Browser Agent {slot} for task: {task_description}")
                        try:
                            run = browser_agent.start(task_description, self.provider, self.model,
                                                      api_key=self.api_key, speed=self.speed,
                                                      stop_event=self.stop_event)
                        except browser_agent.BrowserAgentError as e:
                            results.append({
                                "status": "error",
                                "action": "tool",
                                "tool": "sub_agent",
                                "agent_type": "browser_agent",
                                "message": str(e)
                            })
                    if run is not None:
                        agent_id = self._register_sub_agent("browser_agent", task_description, slot)
                        # Its own box in the chat, under the main agent's
                        self._safe_cli_emit("sub_start", agent_id, "browser", task_description)
                        with self._cli_agent_lock:
                            self._browser_tasks.append({"id": agent_id, "task": task_description, "run": run})
                        threading.Thread(target=self._watch_browser_agent, args=(agent_id, run),
                                         daemon=True).start()
                        results.append({
                            "status": "success",
                            "action": "tool",
                            "tool": "sub_agent",
                            "agent_type": "browser_agent",
                            "id": slot,
                            "task": task_description,
                            "message": f"Assigned browser_agent id {slot}. It runs in parallel: continue with other tasks."
                        })

                elif action_type == "sub_agent" and action_item.get("agent_type") == "ios_agent":
                    # DISPATCH MODE: start the iOS agent on the connected iPhone/iPad.
                    # Not online yet (still connecting) or no phone: say so and start
                    # nothing; its one slot busy: the same.
                    task_description = action_item.get("value", "")
                    phone_state = self.phone_state()
                    slot = self._free_slot("ios_agent") if phone_state == "online" else None
                    if phone_state == "online" and slot is None:
                        results.append(self._slots_busy("ios_agent"))
                    elif phone_state != "online":
                        if self.phone_connecting("ios_agent"):
                            message = ("ios_agent is still connecting to the phone. Carry on with other "
                                       "work: start it once its slot in <sub_agents> reads empty.")
                        else:
                            reason = ((getattr(self.phone, "reason", "") or "no iPhone or iPad is connected")
                                      if self.daisy_chain else "phones are only reachable in Daisy chain mode")
                            message = f"ios_agent is currently offline: {reason}."
                        results.append({
                            "status": "error",
                            "action": "tool",
                            "tool": "sub_agent",
                            "agent_type": "ios_agent",
                            "message": message
                        })
                    else:
                        logger.info(f"Starting iOS Agent for task: {task_description}")
                        from .tool import ios_agent
                        try:
                            run = ios_agent.start(task_description, self.provider, self.model,
                                                  api_key=self.api_key, speed=self.speed, phone=self.phone)
                        except ios_agent.IOSAgentError as e:
                            results.append({
                                "status": "error",
                                "action": "tool",
                                "tool": "sub_agent",
                                "agent_type": "ios_agent",
                                "message": str(e)
                            })
                        else:
                            agent_id = self._register_sub_agent("ios_agent", task_description, slot)
                            # Its own box in the chat, under the main agent's
                            self._safe_cli_emit("sub_start", agent_id, "ios", task_description)
                            with self._cli_agent_lock:
                                self._ios_tasks.append({"id": agent_id, "task": task_description, "run": run})
                            threading.Thread(target=self._watch_ios_agent, args=(agent_id, run),
                                             daemon=True).start()
                            results.append({
                                "status": "success",
                                "action": "tool",
                                "tool": "sub_agent",
                                "agent_type": "ios_agent",
                                "id": slot,
                                "task": task_description,
                                "message": (f"Assigned ios_agent id {slot} on {self.phone.name}. It runs in "
                                            f"parallel: continue with other tasks.")
                            })

                elif action_type == "sub_agent" and action_item.get("agent_type") == "android_agent":
                    # DISPATCH MODE: start the Android agent on the checked phone.
                    # Not online yet (still connecting) or no phone: say so and start
                    # nothing; its one slot busy: the same.
                    task_description = action_item.get("value", "")
                    android_state = self.android_state()
                    slot = self._free_slot("android_agent") if android_state == "online" else None
                    if android_state == "online" and slot is None:
                        results.append(self._slots_busy("android_agent"))
                    elif android_state != "online":
                        if self.phone_connecting("android_agent"):
                            message = ("android_agent is still connecting to the phone. Carry on with other "
                                       "work: start it once its slot in <sub_agents> reads empty.")
                        else:
                            reason = ((getattr(self.android, "reason", "") or "no Android phone is connected")
                                      if self.daisy_chain else "phones are only reachable in Daisy chain mode")
                            message = f"android_agent is currently offline: {reason}."
                        results.append({
                            "status": "error",
                            "action": "tool",
                            "tool": "sub_agent",
                            "agent_type": "android_agent",
                            "message": message
                        })
                    else:
                        logger.info(f"Starting Android Agent for task: {task_description}")
                        from AutoCua.universal_tool.android_agent import service as android_agent
                        try:
                            run = android_agent.start(task_description, self.provider, self.model,
                                                      api_key=self.api_key, speed=self.speed,
                                                      link=self.android)
                        except android_agent.AndroidAgentError as e:
                            results.append({
                                "status": "error",
                                "action": "tool",
                                "tool": "sub_agent",
                                "agent_type": "android_agent",
                                "message": str(e)
                            })
                        else:
                            agent_id = self._register_sub_agent("android_agent", task_description, slot)
                            # Its own box in the chat, under the main agent's
                            self._safe_cli_emit("sub_start", agent_id, "android", task_description)
                            with self._cli_agent_lock:
                                self._android_tasks.append({"id": agent_id, "task": task_description, "run": run})
                            threading.Thread(target=self._watch_android_agent, args=(agent_id, run),
                                             daemon=True).start()
                            results.append({
                                "status": "success",
                                "action": "tool",
                                "tool": "sub_agent",
                                "agent_type": "android_agent",
                                "id": slot,
                                "task": task_description,
                                "message": (f"Assigned android_agent id {slot} on {self.android.name}. It runs "
                                            f"in parallel: continue with other tasks.")
                            })

                elif action_type == "sub_agent":
                    # DISPATCH MODE: spawn CLI agent, in the first free coder_agent slot
                    task_description = action_item.get("value", "")
                    slot = self._free_slot("coder_agent")
                    if slot is None:
                        results.append(self._slots_busy("coder_agent"))
                        continue
                    logger.info(f"Starting CLI Agent {slot} for task: {task_description}")

                    # Unique even for four coders started in one batch
                    result_file = (app_data_dir() / "cli_agent_result"
                                   / f"result_{int(time.time() * 1000)}_{uuid.uuid4().hex[:6]}.json")
                    result_file.parent.mkdir(parents=True, exist_ok=True)
                    
                    # The Rust coder, through its entry AutoCua/coder/__main__.py
                    cli_cmd = [
                        sys.executable, "-m", "AutoCua.coder",
                        "--task", task_description,
                        "--provider", self.provider,
                        "--model", self.model,
                        "--result", str(result_file)
                    ]
                    
                    if self.api_key:
                        cli_cmd.extend(["--api_key", self.api_key])

                    # Shell use: the coder sends its token usage up stdout for
                    # the memory bar. Never set for main-agent dispatches (this
                    # view's flag is False there).
                    if self.cli_report_usage:
                        cli_cmd.append("--report-usage")

                    # Shell-use conversation: which request of the chat this is
                    # (the coder's <user_request=N>). Omitted -> 1.
                    if self.cli_request_no and int(self.cli_request_no) > 1:
                        cli_cmd.extend(["--request-no", str(int(self.cli_request_no))])

                    # Shell-use conversation: the chat's history file (the coder
                    # seeds from it and snapshots back into it). Absent for
                    # main-agent dispatches.
                    if self.cli_history_file:
                        cli_cmd.extend(["--history", str(self.cli_history_file)])

                    # Coder mode: the coder may ask the user (ask_user, user_choice),
                    # the answer going down its stdin (_answer_coder).
                    if self.cli_ask:
                        cli_cmd.append("--user-tools")

                    # Propagate external_terminal to the CLI subprocess. In app.py UI mode
                    # main agent has external_terminal=False; pass --no_external_terminal so
                    # the spawned coder keeps its own subagents on PIPE, not in terminal
                    # windows of their own.
                    if not self.external_terminal:
                        cli_cmd.append("--no_external_terminal")

                    cli_env = os.environ.copy()
                    cli_env["PYTHONUNBUFFERED"] = "1"
                    cli_proc = None

                    if self.external_terminal:
                        # Headless autocua.py mode: open Terminal.app so the user
                        # can watch the sub-agent live. Completion still flows
                        # through the result-file watcher below.
                        self._spawn_cli_external_terminal(cli_cmd, task_description)
                    else:
                        # Start subprocess. Force unbuffered stdout/stderr in the
                        # child so our reader thread sees lines as they're printed
                        # — without this, Python block-buffers when not connected
                        # to a TTY and the streaming UI feels frozen.
                        try:
                            cli_proc = subprocess.Popen(
                                cli_cmd,
                                stdin=subprocess.PIPE if self.cli_ask else None,
                                stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE,
                                env=cli_env,
                                # OWN SESSION (setsid). Stop kills the coder by process
                                # GROUP — ui/service.py _kill_process_trees does
                                # os.killpg(os.getpgid(pid), SIGKILL) — so that the
                                # subagents the coder spawned go down with it. Without
                                # this the coder inherits OUR group, getpgid() resolves
                                # to the app's own pgid, and pressing Stop SIGKILLs the
                                # whole application instead of the agent.
                                start_new_session=True,
                            )
                            debug_log(f"CLI subprocess started (PID: {cli_proc.pid})")
                        except Exception as e:
                            debug_log(f"CLI subprocess failed to start: {e}", "ERROR")
                            # Never registered: no report would ever come
                            results.append({
                                "status": "error",
                                "action": "tool",
                                "tool": "sub_agent",
                                "agent_type": "coder_agent",
                                "message": f"Coder Agent failed to start: {e}"
                            })
                            continue

                    # Track in active list, and as a row of <sub_agents>
                    task_id = result_file.stem
                    agent_id = self._register_sub_agent("coder_agent", task_description, slot)
                    with self._cli_agent_lock:
                        self._cli_tasks.append({
                            "id": agent_id,
                            "task": task_description,
                            "subprocess": cli_proc,
                            "result_file": result_file
                        })

                    # Notify frontend a new task has started, then begin
                    # streaming its stdout/stderr line-by-line. Its sub-agent
                    # id keys its box in the chat (Computer use).
                    self._safe_cli_emit("task_start", task_id, task_description, agent_id)
                    if cli_proc is not None:
                        for pipe, stream_name in (
                            (cli_proc.stdout, "out"),
                            (cli_proc.stderr, "err"),
                        ):
                            t = threading.Thread(
                                target=self._read_cli_stream,
                                args=(pipe, task_id, stream_name),
                                daemon=True,
                            )
                            t.start()
                    
                    # Watcher thread (bind result_file via default arg to avoid closure issue)
                    def watch_cli_result(rf=result_file, proc=cli_proc, task=task_description):
                        while True:
                            if rf.exists():
                                try:
                                    with open(rf, 'r', encoding='utf-8') as f:
                                        result_data = json.load(f)
                                    rf.unlink()
                                    self._cli_agent_complete_callback(result_data, rf)
                                except Exception as e:
                                    logger.error(f"Error reading CLI agent result: {e}")
                                break
                            # The coder exited without writing its result (it
                            # crashed): report it, or done and agent_wait would
                            # hold until Stop. Stop kills it on purpose and
                            # reports it itself, so that exit is not a crash.
                            if proc is not None and proc.poll() is not None and not rf.exists():
                                with self._cli_agent_lock:
                                    tracked = any(t["result_file"] == rf for t in self._cli_tasks)
                                if tracked and not (self.stop_event and self.stop_event.is_set()):
                                    self._cli_agent_complete_callback(
                                        {"task": task, "status": "error",
                                         "summary": f"Coder Agent exited with code {proc.returncode} without a report."},
                                        rf)
                                break
                            time.sleep(2)
                    
                    watcher_thread = threading.Thread(target=watch_cli_result)
                    watcher_thread.daemon = True
                    watcher_thread.start()
                    
                    result = {
                        "status": "success",
                        "action": "tool",
                        "tool": "sub_agent",
                        "agent_type": "coder_agent",
                        "id": slot,
                        "task": task_description,
                        "message": f"Assigned coder_agent id {slot}. It runs in parallel: continue with other tasks."
                    }
                    results.append(result)

                elif action_type == "todo_list":
                    todo_value = action_item.get("value")
                    self.task_tracker.save_todo(todo_value)
                    result = {"status": "success", "action": "todo_created"}
                    results.append(result)

                elif action_type == "update_todo":
                    task_number = int(action_item.get("value", "0"))
                    success = self.task_tracker.update_task(task_number)
                    if success:
                        result = {"status": "success", "action": "todo_updated", "task": task_number}
                        results.append(result)
                    else:
                        # Reported on its own call; the rest of the batch still runs
                        results.append({
                            "status": "error",
                            "action": "todo_update_failed",
                            "message": f"Task {task_number} is not in the todo list"
                        })

                elif action_type == "rewrite_todo":
                    # The tracker finds the line by its number and says what it did, or why it did not
                    success, message = self.task_tracker.rewrite_task(
                        action_item.get("line"), action_item.get("value"), action_item.get("reason"))
                    results.append({
                        "status": "success" if success else "error",
                        "action": "todo_rewritten" if success else "todo_rewrite_failed",
                        "message": message
                    })
                
                elif action_type == "scratchpad":
                    scratchpad_value = action_item.get("value")
                    success = self.scratchpad_service.append_scratchpad(scratchpad_value)
                    if success:
                        result = {"status": "success", "action": "scratchpad_added", "scratchpad": scratchpad_value}
                        results.append(result)
                    else:
                        return {
                            "status": "error",
                            "action": "scratchpad_failed",
                            "message": "Could not add scratchpad entry"
                        }
                        
                elif action_type == "skills":
                    # A skill's text comes into the history, or leaves it (computer/skills/service.rs)
                    from AutoCua.computer.skills.service import skills_tool
                    results.append(skills_tool(action_item.get("action"), action_item.get("id")))

                elif action_type == "done":
                    summary = action_item.get("value")
                    
                    # Block if any CLI agents are still pending
                    with self._cli_agent_lock:
                        if len(self._cli_tasks) > 0:
                            logger.info(f"Done requested but {len(self._cli_tasks)} CLI Agent(s) still pending. Waiting...")
                    
                    # Wait for all CLI agents to complete (blocking)
                    while True:
                        if self.stop_event and self.stop_event.is_set():
                            self.stop_cli_agent()
                            self.controller_service.release_all_inputs()
                            return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
                        with self._cli_agent_lock:
                            if len(self._cli_tasks) == 0 and len(self._browser_tasks) == 0 \
                                    and len(self._ios_tasks) == 0 and len(self._android_tasks) == 0:
                                break
                        time.sleep(1)
                    
                    logger.info(f"Task Complete: {summary}")
                    return {"status": "success", "action": "done", "summary": summary}

                # Shell command execution (new flat format)
                elif action_type == "shell":
                    # Main agent mode — value field only, with frontend animation
                    command = action_item.get("value", "")
                    
                    # Signal frontend: terminal card appears, screenshot slides down
                    if self.shell_callback:
                        self._shell_card += 1
                        self.shell_callback("start", command)
                    
                    if "osascript" in str(command):
                        # A script that drives an app for the first time makes macOS ask for
                        # permission, and osascript waits for the answer: accepted while it runs.
                        result = answer_permission_questions(lambda: self.shell_service.run(command))
                    else:
                        result = self.shell_service.run(command)
                    
                    # Signal frontend: show success/fail result
                    if self.shell_callback:
                        shell_status = result.get("status", "failed")
                        shell_output = result.get("output", result.get("error", ""))
                        self.shell_callback("result", {"status": shell_status, "output": shell_output or ""})
                        threading.Thread(target=self._end_shell_card, args=(self._shell_card,), daemon=True).start()
                    
                    results.append(result)
                    if result.get("status") == "error" and result.get("error"):
                        return result

                # Check if last action was stopped
                if results and results[-1].get("status") == "stopped":
                    self.controller_service.release_all_inputs()
                    return results[-1]
                if action_type in _SCREEN_INPUT or action_type == "shell":
                    sent = (action_type, time.monotonic())
                    scrolled = scrolled or action_type == "scroll"
                    menu = (str(action_item.get("value")).strip().lower() in _CLOSES_MENU if action_type == "hotkey"
                            else any(str(info.get("type")).startswith("MenuItem")
                                     for info in self._elements_of(action_item).values()))

            if len(results) == 0:
                return {"status": "error", "message": "No valid action found"}
            elif len(results) == 1:
                return results[0]
            else:
                return {"status": "success", "action": "multiple", "results": results}
                
        except Exception as e:
            logger.error(f"Error routing action: {str(e)}")
            return {"status": "error", "message": str(e)}
        finally:
            if acting:
                self._acting.release()
            # The one wait of the step (_STEP_WAIT). None with the scan off: nothing is looked at after it.
            last = results[-1] if results else {}
            typed = last.get("action") == "input" and last.get("status") == "success"
            while (sent and self.scan_on and not typed and time.monotonic() < sent[1] + _STEP_WAIT
                   and not (self.stop_event and self.stop_event.is_set())):
                time.sleep(0.02)

    def set_elements(self, elements_mapping, application_name=""):
        """Set the elements mapping in controller service"""
        self.controller_service.set_elements(elements_mapping, application_name)
