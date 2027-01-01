import base64
import ctypes
import json
import logging
import time
import sys
import os
import threading
import subprocess
import uuid
from pathlib import Path

from .service import ControllerService
from .task_tracker.service import TaskTrackerService
from .scratchpad.service import ScratchpadService
from .tool import ShellService
from .hotkey.service import HotkeyService
from AutoCua.universal_tool.web import WebService
from .tool.screenshot import ScreenshotService
try:
    from app import debug_log, app_data_dir
except ImportError:
    def debug_log(message, level="INFO"):
        pass
    def app_data_dir():
        return Path(".")

# Configure logger
logger = logging.getLogger(__name__)


# Agent types the `sub_agent` tool can start on this platform, each with its
# number of slots, so at most that many of a type run at once. Every slot has
# an id of its own, numbered on across the types (slot_ids): coder_agent 1-4,
# browser_agent 5-8, then the phone, 9. android_agent can start only while the
# request's Android phone checked out (android_state), and only in Daisy chain
# mode (daisy_chain): in This PC it is offline and refused.
SUB_AGENT_SLOTS = {"coder_agent": 4, "browser_agent": 4, "android_agent": 1}
SUB_AGENT_TYPES = tuple(SUB_AGENT_SLOTS)
# The phones, after every other slot
PHONE_AGENTS = ("android_agent",)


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


class _StartedPrograms:
    """The programs a shell command starts on the Agent screen, watched while it runs
    (_SecondDesktopShell.run). An app that allows one copy of itself, started there
    while it is open on the user's own screen, hands its start to that copy and
    ends: nothing opens on the Agent screen, and the command still says it worked
    (measured with NVIDIA App). `left` names such an app, so the shell's reply can
    say it. Only what comes from the command's own PowerShell counts: nothing else
    this program starts meanwhile, such as the app's own terminal."""

    EVERY = 0.03        # seconds between two looks at the list of processes, while the command runs
    SETTLE = 3.0        # a program the command started is given this long to show a window there
    AFTER_END = 2.0     # once all of them have ended with none, another program of the app may still show one
    # Never judged: the console's host comes and goes with every command, and File Explorer always hands
    # its start to another Explorer and ends.
    NOT_JUDGED = ("conhost.exe", "explorer.exe")
    HERE, USERS = "AutoCuaAgent", "Default"                       # the two desktops, by name
    NOT_APPS = ("Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd")

    def __init__(self):
        import psutil
        self._psutil = psutil
        self._seen = set(psutil.pids())
        self._new = {}              # process id: (its parent's id, its program file, the process), as they come
        self._windows = set(self._app_windows(self.HERE))         # what is open there before the command
        self._with_windows = {}     # program file: whether it is a program with windows (_has_windows)
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._watch, daemon=True)
        self._thread.start()

    def _watch(self):
        while not self._stop.is_set():
            self._look()
            self._stop.wait(self.EVERY)

    def _look(self):
        """Note the processes that are new since the last look, each with its parent and its program file."""
        now = set(self._psutil.pids())
        for pid in now - self._seen:
            try:
                process = self._psutil.Process(pid)
                self._new[pid] = (process.ppid(), process.exe(), process)
            except (self._psutil.Error, OSError):
                pass                # gone already, or one that may not be read
        self._seen |= now

    def stop(self):
        self._stop.set()
        self._thread.join()

    def _started(self, shell):
        """What the command started: {process id: (program file, process)}, all that came from its shell, the
        shell not. `shell`: the PowerShell run_on_desktop (Win_CUA.rs) started for it, by its process id."""
        ours, grew = {shell}, True
        while grew:
            grew = False
            for pid, (parent, _, _) in self._new.items():
                if parent in ours and pid not in ours:
                    ours.add(pid)
                    grew = True
        return {pid: self._new[pid][1:] for pid in self._new if pid in ours and pid != shell}

    def _has_windows(self, program):
        """Whether a program file is a program with windows of its own, not a console program (git, python):
        its file says which (the subsystem in its header). One that cannot be read is taken for none, and so
        are the two of NOT_JUDGED."""
        if program not in self._with_windows:
            found = False
            if os.path.basename(program).lower() in self.NOT_JUDGED:
                self._with_windows[program] = False
                return False
            try:
                with open(program, "rb") as file:
                    start = file.read(0x40)
                    if start[:2] == b"MZ":
                        file.seek(int.from_bytes(start[0x3C:0x40], "little"))
                        header = file.read(0x5E)
                        found = header[:4] == b"PE\0\0" and int.from_bytes(header[0x5C:0x5E], "little") == 2
            except OSError:
                pass
            self._with_windows[program] = found
        return self._with_windows[program]

    @classmethod
    def _app_windows(cls, desktop):
        """The app windows on show on a desktop, minimized ones too: {window: its process's id}. Asked by the
        desktop's name, so from any thread. An app window has a title and is not small; the desktop, the
        taskbars and this program's own windows are none."""
        user32 = ctypes.WinDLL("user32")
        handle, each_window = ctypes.c_void_p, ctypes.WINFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)
        user32.OpenDesktopW.restype = handle
        user32.OpenDesktopW.argtypes = (ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32)
        user32.EnumDesktopWindows.argtypes = (handle, each_window, ctypes.c_void_p)
        user32.CloseDesktop.argtypes = user32.IsWindowVisible.argtypes = user32.IsIconic.argtypes = (handle,)
        user32.GetWindowTextLengthW.argtypes = (handle,)
        user32.GetClassNameW.argtypes = (handle, ctypes.c_wchar_p, ctypes.c_int)
        user32.GetWindowRect.argtypes = (handle, ctypes.POINTER(ctypes.c_long * 4))
        user32.GetWindowThreadProcessId.argtypes = (handle, ctypes.POINTER(ctypes.c_uint32))
        desk = user32.OpenDesktopW(desktop, 0, False, 0x0041)     # DESKTOP_READOBJECTS | DESKTOP_ENUMERATE
        if not desk:
            return {}
        found = {}

        def each(hwnd, _):
            if user32.IsWindowVisible(hwnd) and user32.GetWindowTextLengthW(hwnd) > 0:
                name, place, pid = ctypes.create_unicode_buffer(64), (ctypes.c_long * 4)(), ctypes.c_uint32()
                user32.GetClassNameW(hwnd, name, 64)
                user32.GetWindowRect(hwnd, ctypes.byref(place))
                user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
                big = place[2] - place[0] >= 100 and place[3] - place[1] >= 100
                if (big or user32.IsIconic(hwnd)) and name.value not in cls.NOT_APPS and pid.value != os.getpid():
                    found[hwnd] = pid.value
            return 1

        try:
            user32.EnumDesktopWindows(desk, each_window(each), None)
        finally:
            user32.CloseDesktop(desk)
        return found

    def left(self, shell, printed):
        """After the command: the name of an app it started that did not open on the Agent screen because it
        is open on the user's own screen, or None. `shell`: the command's PowerShell, by its process id (the
        reply's pid). `printed`: whether the command printed anything. One that did used a program with
        windows as a tool on the command line (code --version), and nothing is said. Else it is only when all
        of this holds: the command started
        a program with windows; no new app window came on the Agent screen; every such program has ended (one
        still running is still loading, and nothing is said); and the same program, not started by this
        command, has an app window on the user's own screen and none on the Agent screen. A command that
        starts no program with windows is not held up."""
        self.stop()
        if not shell or printed:
            return None
        deadline, ended = time.monotonic() + self.SETTLE, None
        while True:
            self._look()
            started = {pid: row for pid, row in self._started(shell).items() if self._has_windows(row[0])}
            if not started or any(window not in self._windows for window in self._app_windows(self.HERE)):
                return None
            now = time.monotonic()
            if any(process.is_running() for _, process in started.values()):
                ended = None
                if now >= deadline:
                    return None
            else:
                ended = ended or now
                if now - ended >= self.AFTER_END:
                    break
            time.sleep(0.1)
        here, users = set(self._app_windows(self.HERE).values()), set(self._app_windows(self.USERS).values())
        others = {}                 # program file: the processes of it that this command did not start
        for process in self._psutil.process_iter(["exe"]):
            if process.info["exe"] and process.pid not in self._new:
                others.setdefault(os.path.normcase(process.info["exe"]), []).append(process.pid)
        for program, _ in started.values():
            same = others.get(os.path.normcase(program), [])
            on_users_screen = [pid for pid in same if pid in users]
            if on_users_screen and not any(pid in here for pid in same):
                from ...agent_screen.windows.service import _described
                return _described(on_users_screen[0], program)
        return None


class _SecondDesktopShell:
    """What the shell tool (ShellService) runs its commands through on the
    Agent screen, in place of its own sandbox: a PowerShell on the agent's own desktop
    (AgentScreen.run, agent_screen/windows/service.py), in the same folder. A
    program a command starts opens there, never on the user's screen. The
    tool's reply reads as it does on the user's screen. One thing more is said
    there: an app the command started that did not open, because it is open on
    the user's own screen (_StartedPrograms). A Store app, which Windows opens
    only on the user's desktop, is the Agent screen's own matter (AgentScreen.run)."""

    # The shell's rule on the user's screen (is_command_safe in coder/sandbox/service.rs).
    BLOCKED = ("c:\\windows", "c:/windows")

    def __init__(self, folder):
        self.folder = folder

    def run(self, command, input_text=None):
        """input_text: the shell tool sends none; a command there reads NUL."""
        for blocked in self.BLOCKED:
            if blocked in command.lower():
                return {"success": False, "error": f"BLOCKED: Access to system folder not allowed - {blocked}"}
        from ...agent_screen.windows.service import agent_screen
        screen = agent_screen()
        try:
            watch = _StartedPrograms()
        except Exception as e:      # the command runs all the same, unwatched
            logger.warning(f"shell on the Agent screen: the programs it starts are not watched: {e!r}")
            watch = None
        app = None
        try:
            result = screen.run(command, self.folder)
            if watch is not None and isinstance(result, dict) and not result.get("timeout") and not result.get("error"):
                printed = any(str(result.get(stream) or "").strip() for stream in ("stdout", "stderr"))
                try:
                    app = watch.left(result.get("pid"), printed)
                except Exception as e:
                    logger.warning(f"shell on the Agent screen: what it started could not be looked at: {e!r}")
        finally:
            if watch is not None:
                watch.stop()
        result = screen.store_came(result)      # a Store app it opened there is named in the reply
        if app:
            logger.info(f"shell on the Agent screen: {app} is open on the user's own screen and did not open there")
            result["success"] = False
            result["error"] = (f"{app} did not open on the Agent screen: it is open on the user's own screen, and "
                               "an app that allows one copy of itself hands a new start to the copy that is open. "
                               "Ask the user with ask_user: either they quit it there (from its icon by the clock "
                               "too, when it stays there), so that you can start it here, or they do this step in "
                               "it themselves, on their own screen.")
        return result

    def get_cwd(self):
        return self.folder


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
            external_terminal: If True, dispatched CLI sub-agents are launched in their own visible cmd console (CREATE_NEW_CONSOLE) instead of having their stdout/stderr piped back. Used by autocua.py headless mode so the user can watch sub-agent progress live.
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
        self.screenshot_service = ScreenshotService(self.controller_service)
        self.shell_service = ShellService()
        self._full_shell = self.shell_service.sandbox   # what runs its commands on your screen (see `control`)
        self.provider = provider
        self.model = model
        self.web_callback = web_callback
        self.shell_callback = shell_callback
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
        self._android_tasks = []      # android_agent runs at work: [{"id": int, "task": str, "run": dict}]
        self._sub_ended = set()       # Browser / Android ids whose box in the chat got its sub_end (sent once)
        self.android = None           # The request's AndroidLink (universal_tool/android_agent), set by the main driver
        self._phones_online = []      # The phones in the order they came online: their ids (slot_ids)
        self.daisy_chain = False      # Daisy chain mode: the phone sub-agent is reachable; set by the main driver (off = This PC)
        self.speed = None             # The main agent's speed, so a browser agent runs the same way
        self.scan_on = True           # The `scan` tool's switch; the main driver reads it each step
        self.tool_callback = None     # The app's tool line hears each call as it starts (_call_starts); set by the main driver
        self._control = 'full'        # Agent screen or your own screen: the main driver sets `control`
        # push_screen's question to the user, Yes or No, and ask_user's, which has no options (they write
        # the answer): ask(tool, question, options) gives (row picked, its words), None once the run is
        # stopped, or "paused". Set by the app (ui/service.py ask_in_page) on the Agent screen only; None
        # where nobody can answer (a terminal run).
        self.ask = None

    @property
    def control(self):
        """Where the agent works: 'agent_screen' (Agent screen, a desktop of its own,
        agent_screen/windows/service.py) or 'full' (the user's own screen). The
        main driver sets it. On the Agent screen each screen tool does its work
        there, by the Agent screen branch in the tool itself (left_click,
        right_click, ground_click, ground_drag, input, typewrite, hotkey,
        switch_app so far), the shell's
        commands run in a PowerShell there (_SecondDesktopShell), and the
        user's mouse, keys and buttons are never touched, on Stop either."""
        return self._control

    @control.setter
    def control(self, value):
        self._control = 'agent_screen' if value == 'agent_screen' else 'full'
        self.controller_service.agent_screen = self.hotkey_service.agent_screen = self._control == 'agent_screen'
        self.shell_service.sandbox = (_SecondDesktopShell(self._full_shell.get_cwd()) if self._control == 'agent_screen'
                                      else self._full_shell)

    def _not_on_agent_screen(self, action_item):
        """Agent screen: the refusal for a tool that does not work on the
        agent's own desktop yet, or None for one that does. Such a tool never
        falls back to the user's screen, mouse or keys. The coder's shell and
        the browser agent's browser would work on the user's screen."""
        kind = action_item.get("type")
        if kind in ("scroll", "screenshot"):
            message = (f"{kind} does not work on the Agent screen yet. shell, switch_app, left_click, right_click, "
                       "ground_click, ground_drag, input, typewrite and hotkey work there so far.")
        elif kind == "sub_agent" and action_item.get("agent_type", "coder_agent") in ("coder_agent", "browser_agent"):
            message = (f"The {action_item.get('agent_type', 'coder_agent')} sub-agent does not work on the Agent screen "
                       "yet: it would work on the user's own screen.")
        else:
            return None
        return {"status": "error", "action": kind, "message": message}

    def push_screen(self, what):
        """push_screen, on the Agent screen only: the user does one thing there that the agent cannot (`what`,
        the model's value), asked Yes or No in the question box of the app (`ask`). Yes: the user's real screen
        goes to the Agent screen (service.py _agent_screen_push), where they work with their own mouse and
        keyboard till they press the button there, which brings their own screen back.
        No: nothing is done, and the agent is to recommend Full control."""
        from ...agent_screen.windows.service import running
        from .service import _agent_screen_push, _agent_screen_push_way, _NotDone

        def refused(message):
            return {"status": "error", "action": "push_screen", "message": message}

        what = str(what or "").strip()
        if self._control != 'agent_screen':
            return refused("push_screen is for the Agent screen only.")
        if not what:
            return refused("Nothing to ask: write in `value` exactly what the user is to do on the Agent screen.")
        if self.ask is None:
            return refused("Not asked: nobody is here to take the screen in this run. End with `done`: this cannot "
                           "be done on the Agent screen, and Full control is recommended for it.")
        if running() is None:
            return refused("Not asked: the Agent screen is not on.")
        app, way = _agent_screen_push_way()
        answer = self.ask("push_screen", f"{what}\n\n{way}", ["Yes", "No"])
        if answer is None:
            return {"status": "stopped", "action": "stop", "message": "Stopped by user"}
        if answer == "paused":     # left waiting (ui/service.py ask_in_page): the answer is the chat's next request
            return {"status": "stopped", "action": "push_screen", "message":
                    "The user has not answered yet: the run paused here, and their answer comes as the next request. "
                    "If it is Yes, call push_screen again with the same value: their screen then goes to the Agent screen at once."}
        if answer[0] != 1:
            logger.info("push_screen: the user said No")
            return refused("The user said No. End with `done`: tell them this cannot be done on the Agent screen, "
                           "and recommend Full control (their own screen) for it, to avoid mistakes.")
        try:
            _agent_screen_push(app, self.stop_event)
        except _NotDone as e:
            logger.warning(f"push_screen: not switched: {e}")
            return refused(f"The user said Yes, but their screen could not be put on the Agent screen: {e}. End with "
                           "`done`: tell them this cannot be done on the Agent screen, and recommend Full control "
                           "(their own screen) for it.")
        logger.info("push_screen: the user handed the screen back")
        return {"status": "success", "action": "push_screen",
                "message": "The user had the Agent screen and handed it back. Look at the screen again and check that "
                           "it was done before going on."}

    def ask_user(self, question):
        """ask_user, on the Agent screen only: a question to the user (`question`, the model's value), asked
        as the browser agent's ask_user is (`ask`): the app shows it above the chat box and opens the chat
        box, and what they write there is the answer. Nothing runs, and the run holds, with no time limit,
        till they answer. The reply is "User replied: ..."."""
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
        reply = str(answer[1] or "").strip()
        if not reply:
            return refused("The user sent no answer.")
        logger.info("ask_user: the user answered the question")
        return {"status": "success", "action": "ask_user",
                "message": f'User replied: "{reply}". Keep this answer in mind.'}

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
            return

    def _read_cli_stream(self, pipe, task_id: str, stream: str):
        """Reader thread: forwards each line from a subprocess pipe to the frontend.

        Loops until the pipe closes (subprocess exit). Each line emits a 'task_line'
        event tagged with task_id and stream ("out" or "err").
        """
        if pipe is None:
            return
        try:
            for raw in iter(pipe.readline, b""):
                if not raw:
                    break
                try:
                    line = raw.decode("utf-8", errors="replace").rstrip("\r\n")
                except Exception:
                    line = str(raw)
                if line == "" and stream == "err":
                    continue
                if line.startswith(CODER_UI_MARKER):
                    self._handle_coder_marker(line, task_id)
                    continue
                self._safe_cli_emit("task_line", task_id, line, stream)
        except Exception as e:
            logger.error(f"_read_cli_stream({task_id}, {stream}) error: {e}")
        finally:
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
        """Close a browser / Android sub-agent's box in the chat, once: Stop and the
        run's watcher can both get here."""
        with self._cli_agent_lock:
            if agent_id in self._sub_ended:
                return
            self._sub_ended.add(agent_id)
        self._safe_cli_emit("sub_end", agent_id, status)

    def _relay_sub_agent(self, agent_id: int, live: dict):
        """One pass of a browser / Android run's live view to its box in the chat: the
        tool-flow events and the newest screen its child wrote to the run's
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

    def slot_ids(self) -> dict:
        """Every sub-agent type's slot ids, in id order. They are numbered on
        across the types: coder_agent 1-4, browser_agent 5-8, then the
        phone, 9."""
        for agent in PHONE_AGENTS:
            if self.android_state() == "online" and agent not in self._phones_online:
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
            box_ids = [t["id"] for t in self._browser_tasks + self._android_tasks]
            browser_runs = [t["run"] for t in self._browser_tasks]
            self._browser_tasks.clear()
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
        # So do android_agent runs (their helper goes with the child)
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

    def route_action(self, action_data):
        """
        Route actions to appropriate service based on action type
        
        Format: [{"type": "click", "id": 8}, {"type": "wait", "value": "2"}, ...]
        
        Args:
            action_data (list): The action list from LLM response
            
        Returns:
            dict: Result of the action execution
        """
        try:
            # Kept on the controller too: a turn that ends early (a failed action, Stop) returns that
            # one result, and the loop gives the other calls theirs from here (each_result, computer/service.rs).
            results = self.turn_results = []
            skip_reason = None   # set by agent_wait: the rest of the turn is not run

            for place, action_item in enumerate(action_data):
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

                # Agent screen: a tool that does not work on the agent's own
                # desktop yet says so. The ones that do (left_click, right_click,
                # typewrite, hotkey, switch_app) have their Agent screen branch where the tool is.
                if self._control == 'agent_screen':
                    refused = self._not_on_agent_screen(action_item)
                    if refused:
                        return refused

                self._call_starts(place)

                # The watchdog: the element a later tool of the step presses on is looked at live first, and one
                # that is out of view or covered by then is not pressed (ControllerService.watchdog).
                lost = self.controller_service.watchdog(action_data, place)
                if lost:
                    results.append(lost)
                    return lost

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
                    text_value = action_item.get("text")
                    result = self.controller_service.input(element_id, text_value)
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
                    text_value = action_item.get("text")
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

                # The two for what has no element: a point of the screenshot, with no element to look up or check.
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

                elif action_type == "hotkey":
                    combo_value = action_item.get("value")
                    result = self.hotkey_service.send(combo_value)
                    results.append(result)
                    if result.get("status") == "error":
                        return result
                        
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
                    
                    result = self.screenshot_service.capture_element(rect)
                    result["index"] = element_id
                    results.append(result)
                    if result.get("status") == "error":
                        return result

                elif action_type == "switch_app":
                    # An app of <switch_app> on top, by its id there: on your screen, or on the Agent screen on
                    # the agent's own desktop (tool/switch_app/service.rs).
                    result = self.controller_service.switch_app(action_item.get("id"))
                    results.append(result)
                    if result.get("status") == "error":
                        return result
                
                elif action_type == "push_screen":
                    # The Agent screen only: the user does one thing there themselves (the method push_screen).
                    result = self.push_screen(action_item.get("value"))
                    results.append(result)
                    if result.get("status") in ("error", "stopped"):
                        return result
                    # The user changed the screen meanwhile: the rest of the turn is not run on the old look.
                    skip_reason = "Not run: the user had the Agent screen meanwhile. Look at it again first."

                elif action_type == "ask_user":
                    # The Agent screen only: a question the user answers in the app (the method ask_user).
                    result = self.ask_user(action_item.get("value"))
                    results.append(result)
                    if result.get("status") in ("error", "stopped"):
                        return result
                    # The rest of the turn was chosen before the answer: held, and decided again with it.
                    skip_reason = "Not run: the user was asked meanwhile. Decide it again with their answer."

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
                        web_service = WebService(self.provider, self.model, self.api_key, stop_event=self.stop_event)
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
                            # Wait for CSS fade-out to complete before next action
                            time.sleep(0.7)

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
                        if android_state == "checking":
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
                    
                    # Start the Rust coder (AutoCua/coder/__main__.py)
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
                    # the coder keeps its own subagents out of new terminal windows.
                    if not self.external_terminal:
                        cli_cmd.append("--no_external_terminal")

                    cli_env = os.environ.copy()
                    cli_env["PYTHONUNBUFFERED"] = "1"
                    cli_proc = None

                    if self.external_terminal:
                        # Headless autocua.py mode: give the sub-agent its own
                        # visible cmd console so the user can watch it live.
                        # Output is inherited (no PIPE) — it appears in the
                        # new console window. CREATE_NEW_CONSOLE keeps the
                        # Popen handle so stop_cli_agent() can still terminate.
                        try:
                            new_console_flag = (
                                subprocess.CREATE_NEW_CONSOLE
                                if sys.platform == "win32"
                                else 0
                            )
                            cli_proc = subprocess.Popen(
                                cli_cmd,
                                creationflags=new_console_flag,
                                env=cli_env
                            )
                            debug_log(f"CLI sub-agent launched in new console (PID: {cli_proc.pid})")
                        except Exception as e:
                            debug_log(f"CLI sub-agent failed to start in new console: {e}", "ERROR")
                            # Never registered: no report would ever come
                            results.append({
                                "status": "error",
                                "action": "tool",
                                "tool": "sub_agent",
                                "agent_type": "coder_agent",
                                "message": f"Coder Agent failed to start: {e}"
                            })
                            continue
                    else:
                        # Start subprocess. Force unbuffered stdout/stderr in the
                        # child so our reader thread sees lines as they're printed
                        # — without this, Python block-buffers when not connected
                        # to a TTY and the streaming UI feels frozen.
                        try:
                            cli_proc = subprocess.Popen(
                                cli_cmd,
                                creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0,
                                stdin=subprocess.PIPE if self.cli_ask else None,
                                stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE,
                                env=cli_env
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
                    # streaming its stdout/stderr line-by-line. (Skipped when
                    # the sub-agent has its own console — its stdout isn't a
                    # PIPE we can read from.) Its sub-agent id keys its box in
                    # the chat (Computer use).
                    self._safe_cli_emit("task_start", task_id, task_description, agent_id)
                    if cli_proc is not None and not self.external_terminal:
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
                                    and len(self._android_tasks) == 0:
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
                        self.shell_callback("start", command)
                    
                    result = self.shell_service.run(command)
                    
                    # Signal frontend: show success/fail result
                    if self.shell_callback:
                        shell_status = result.get("status", "failed")
                        shell_output = result.get("output", result.get("error", ""))
                        self.shell_callback("result", {"status": shell_status, "output": shell_output or ""})
                        # Hold result on screen for 2 seconds
                        time.sleep(2)
                        # Signal frontend: terminal card fades out, screenshot slides up
                        self.shell_callback("end")
                        # Wait for CSS fade-out to complete before next action
                        time.sleep(0.7)
                    
                    results.append(result)
                    if result.get("status") == "error" and result.get("error"):
                        return result

                # Check if last action was stopped
                if results and results[-1].get("status") == "stopped":
                    self.controller_service.release_all_inputs()
                    return results[-1]

            if len(results) == 0:
                return {"status": "error", "message": "No valid action found"}
            elif len(results) == 1:
                return results[0]
            else:
                return {"status": "success", "action": "multiple", "results": results}
                
        except Exception as e:
            logger.error(f"Error routing action: {str(e)}")
            return {"status": "error", "message": str(e)}
    
    def set_elements(self, elements_mapping, application_name=""):
        """Set the elements mapping in controller service"""
        self.controller_service.set_elements(elements_mapping, application_name)
