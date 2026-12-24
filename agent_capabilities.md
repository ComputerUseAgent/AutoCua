# Agent Capabilities — every `run_agent` setting

Reference for anyone (human or AI agent) editing [main.py](main.py). Everything
`main.py` does is one call to `run_agent(...)`, and this file covers every
argument that call takes.

**Pass every flag straight into the call:** `save_conversation=True`,
`headless=True`, `speed="fast"`. There is no need to define a variable first
and pass that in. The only values worth a variable of their own are the task
strings of a parallel run (Part 2), and `mode` if you switch it often.

**Flag names take any letter case:** `Fullscreen=True` and `HEADLESS=True` are
`fullscreen=True` and `headless=True`. Only the names: a value is used as you
write it.

## The four required arguments

```python
from dotenv import load_dotenv
from AutoCua.agent_launcher import run_agent

load_dotenv()  # the .env beside this script, for any install

run_agent(
    mode="computer use",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open Google Chrome and click the second search result",
)
```

| Argument | What it is |
|---|---|
| `mode` | Which agent runs: `"computer use"` drives this desktop (Windows, macOS or Linux, detected automatically), `"computer use, daisy chain"` does the same and can also hand work to the phone sub-agents when a phone is connected (Android everywhere, iPhone on macOS; plain `"computer use"` lists them offline), `"coder"` runs the coding agent straight in your terminal, `"browser"` drives Chrome, `"mobile use, ios"` drives an iPhone/iPad or an iOS Simulator, `"mobile use, android"` an Android emulator or your Android phone. Case, underscores and commas don't matter; hyphens do: `"computer-use"` raises `ValueError`. |
| `provider` | `"openrouter"`, `"groq"`, `"openai"`, `"anthropic"`, `"google"`, `"perplexity"`, `"together"`, `"cerebras"`, `"requesty"`, `"aws"`, `"hcompany"` or `"ollama"`. The key comes from `<PROVIDER>_API_KEY` in the environment or `.env` (e.g. `OPENROUTER_API_KEY`, or `AWS_API_KEY` for a Bedrock API key), or from `api_key=` (Part 9). Google's `-vertex` models take no key: they use `VERTEX_PROJECT_ID` / `VERTEX_LOCATION` and your Google Cloud credentials. `"ollama"` takes none either: it runs a model on this machine (Part 5). |
| `model` | A model name from [model_list.txt](model_list.txt), copied exactly. It isn't checked up front: an unknown name is sent to the provider as-is and fails at the first request. |
| `task` | What the agent should do. |

All four are required even with `ui=True`, where the app ignores them (Part 7).
The one exception: a run on several real devices (paired iPhones and iPads, or
Android phones) gives its tasks in `devices` instead of `task` (Part 2).

## Optional flags

| Flag | Applies to | Default | Part |
|---|---|---|---|
| `ui` | every mode | `False` (run `task` in the terminal) | 7 |
| `save_conversation` | every mode | `False` | 4 |
| `speed` | `"computer use"`, `"browser"`, `"mobile use, ios"` | `"quality"` | 3 |
| `thinking` | every mode | the model's lowest level that thinks (`"off"` only when you set it) | each model's levels: [thinking.json](AutoCua/llm_provider/thinking.json) |
| `external_terminal` | `"computer use"`, `"coder"` | `False` | 8 |
| `headless` | `"browser"` | `False` (visible Chrome) | 1 |
| `fullscreen` | `"browser"` | `False` (a normal window) | 1 |
| `browser_port` | `"browser"` | `9222` | 1 |
| `browser_profile` | `"browser"`, single task | the `"default"` profile | 1 |
| `extra_tasks` | `"browser"`; `"mobile use, ios"` and `"mobile use, android"` with `device="simulation"` | none (one task) | 2 |
| `devices` | `"mobile use, ios"` or `"mobile use, android"` + `device="hardware"` | none | 2 |
| `device` | `"mobile use, ios"`, `"mobile use, android"` | `"simulation"` | 6, 10 |
| `ios_version` | `"mobile use, ios"` + simulation | newest installed runtime | 6 |
| `android_version` | `"mobile use, android"` + simulation | newest one already here (Android Studio's images count), else `"17"` | 10 |
| `sim_device` | `"mobile use, ios"` or `"mobile use, android"` + simulation | `"iphone"` on iOS, `"phone"` on Android | 6, 10 |
| `app_build` | `"mobile use, ios"` or `"mobile use, android"` + simulation | `None` (install nothing) | 6, 10 |
| `api_key` | every mode, single task | `None` (key from `.env`) | 9 |
| `os` | `mode="mobile use"` written without a device | `None` | 9 |

> A flag the chosen mode doesn't use is **silently ignored**, never an error, so
> it is safe to leave in when you switch `mode`; it just does nothing there. The
> exceptions raise `ValueError`: `extra_tasks` in any other mode,
> `extra_tasks` or `app_build` together with `device="hardware"`, and `devices`
> anywhere but `"mobile use, ios"` or `"mobile use, android"` with
> `device="hardware"`, or beside `task` or
> `extra_tasks`. With `ui=True` every other argument is ignored (Part 7).

---

# Part 1 — Browser: headless, port and profile

## Headless (`headless`)

`"browser"` drives a real Chrome via CDP. **Headless** means Chrome runs
**without a visible window**: the agent still loads pages, clicks, types and
takes screenshots exactly the same way, you just don't see a browser on screen.

| | Headful (default) | Headless |
|---|---|---|
| Chrome window | Visible on screen | Hidden, no window at all |
| You can watch the agent | ✅ Yes | ❌ No (check `conversation/` + logs) |
| Screen clutter / tab flicker | Yes, esp. with parallel tasks | None |
| Agent behaviour | Same | Same |

**Default: `headless=False`**, a visible window. The browser `AgentService` and
`launch_chrome` both default to it, so if you don't pass `headless` you get a
headful browser.

```python
run_agent(
    mode="browser",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="find the cheapest flight from London to Paris next Friday",
    headless=True,          # "browser" only: Chrome without a window
)
```

Pass a real `True` / `False`. Remove the argument (or pass `False`) to see the
browser again.

⚠️ **The flag only applies when Chrome is launched.** Chrome deliberately stays
up after a run, and the next run **attaches** to whatever is already on the
port, headless or not, ignoring the flag (you'll see "Attached to Chrome
already on port 9222"). So if you switch between headless and headful, quit
the old Chrome first. macOS / Linux:

```
pkill -f "remote-debugging-port=9222"
```

Windows (PowerShell):

```powershell
Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" | Where-Object { $_.CommandLine -match 'remote-debugging-port=9222' } | ForEach-Object { Stop-Process -Id $_.ProcessId }
```

When to use which:

- **Headful (default)**: first runs, debugging, demos where you want to watch
  the agent work.
- **Headless**: long unattended runs, servers/CI, and **parallel tasks** (see
  Part 2), where N agents share one window, each in a background tab of its own.

## Full screen (`fullscreen`)

`fullscreen=True` puts the browser window in the system's own full screen when
the agent starts on its tab, on macOS, Windows and Linux alike. No size is
named, so it fills whatever display the window is on. When the run ends, the
window is a normal window again. Without the flag nothing changes: the window
stays a normal window, never the whole screen. Headless has no screen, so the
flag does nothing there.

```python
run_agent(
    mode="browser",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="check the weather in Tokyo",
    fullscreen=True,        # "browser" only: the window in full screen
)
```

## DevTools port (`browser_port`)

The port the agent launches Chrome on, or attaches to when a Chrome is already
listening there. **Default: `9222`.** Pass a whole number:

```python
run_agent(
    mode="browser",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="check the weather in Tokyo",
    browser_port=9223,      # another tool already holds 9222
)
```

Use it when something else already owns `9222`. Avoid `9333`: that is the
headless browser behind the `web` tool on Together, Cerebras, Requesty, AWS, H Company and Ollama (Part 5). A
parallel run (Part 2) launches its one shared Chrome on this port too.

## Chrome profile (`browser_profile`)

Names a Chrome profile that **persists between runs**, so logins, cookies and
site settings survive: it lives in
`AutoCua_data/browser_profiles/<name>/chrome/`. **Default: the `"default"`
profile**, which persists the same way.

```python
run_agent(
    mode="browser",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="check my unread messages on LinkedIn",
    browser_profile="work",   # logins kept apart from the default profile
)
```

- Names use letters (lowercased), digits, `.`, `_` and `-`, at most 64
  characters, not starting with `.`; `_tmp` is reserved. An invalid name does
  not raise: Chrome silently gets `~/.AutoCua/chrome-<port>` instead.
- It is chosen when Chrome is **launched**. Attaching to a Chrome already on
  the port keeps whatever profile that Chrome has open.
- Single task only: parallel runs always use `"default"`.

---

# Part 2 — Running multiple tasks in parallel

Works in three modes, with the same `extra_tasks` flag:

| | `"browser"` | `"mobile use, ios"` + `device="simulation"` | `"mobile use, android"` + `device="simulation"` |
|---|---|---|---|
| What each task gets | Its own browser agent, pinned to **its own tab** | Its own **iOS Simulator** + its own WebDriverAgent | Its own **copy of the emulator** (read-only) + its own phone helper |
| Shared resource | **Your own Chrome**, through the AutoCua extension (headless: one browser of the agent's own) | Nothing shared, since a phone screen can't be split | The saved first boot, which every copy starts from and none changes |
| Ports | None with a window (each agent has a line of its own to the extension); one DevTools port headless | One WDA port per task (8100, 8101, 8102, …) | One emulator per task (`emulator-5554`, `emulator-5556`, …) |
| Limit | Practical (tabs + RAM) | Practical (RAM): a simulator is created when every installed one is taken | 16 emulators (adb's ports), and RAM: 2 to 4 GB each |

`extra_tasks` is not supported with `device="hardware"` and raises a
`ValueError`. For several real devices at once (paired iPhones and iPads, or
Android phones) use `devices` instead (see "Several real devices" below).

## How it works

When you pass extra tasks, **all** tasks, including the main `task`, run in
parallel, each as its own child process.

- Live terminal output is prefixed per task: `[task 1] ...`, `[task 2] ...`
- On the web, the browser's front tab shows a cover page for the whole run (the AutoCua
  video and "Multiple agents running", with the number of agents). The agents work in
  tabs behind it and never switch the front; click a tab to watch one.
- One `Ctrl+C` stops every task at once.
- A summary prints when every task has finished.
- On iOS the parent boots every simulator and starts every WebDriverAgent
  **before** any agent runs, and shuts them all down at the end: success,
  error, or `Ctrl+C`. On Android it boots every copy of the emulator first,
  all at once, and stops them all at the end the same way.

## How to write it in main.py

Write each task as its own string, then pass the first as `task` and the rest
as a list in `extra_tasks`. There is no `task_2=` argument: the extras only
reach the agent through `extra_tasks`. `None` and empty strings in the list
are skipped, and it must be a list (a bare string would be split into single
characters).

```python
task = """
find the price of the iPhone 17 on apple.com
"""
task_2 = """
search for the current weather in London and note the temperature
"""
task_3 = """
open github.com and find the trending Python repositories today
"""

run_agent(
    mode="browser",
    provider="openrouter",
    model="gemini-3.8-flash",
    task=task,                      # task 1, runs in parallel with the rest
    extra_tasks=[task_2, task_3],   # tasks 2..N: add more strings for more tasks
    headless=True,                  # recommended for parallel runs (Part 1)
)
```

On iOS, give it the simulator flags instead of `headless`:

```python
run_agent(
    mode="mobile use, ios",
    provider="openrouter",
    model="gemini-3.8-flash",
    task=task,
    extra_tasks=[task_2, task_3],
    device="simulation",            # the default, and what parallel needs ("hardware" raises)
    sim_device="iphone",            # optional: "iphone", "ipad" or an exact simulator name
    app_build="MyApp-Simulator.ipa",  # optional: installed on every simulator at once (Part 6)
)
```

On Android the same, with the emulator flags:

```python
run_agent(
    mode="mobile use, android",
    provider="openrouter",
    model="gemini-3.8-flash",
    task=task,
    extra_tasks=[task_2, task_3],
    device="simulation",            # the default, and what parallel needs ("hardware" raises)
    android_version="16",           # optional: "11" to "17"
    sim_device="phone",             # optional: "phone" or "tablet"
    app_build="MyApp.apk",          # optional: installed on every emulator at once (Part 10)
)
```

Only some flags reach the parallel tasks. Browser: `save_conversation`, `speed`,
`headless` and `browser_port`. iOS: `save_conversation`, `speed`,
`ios_version`, `sim_device` and `app_build`. Android: `save_conversation`,
`speed`, `android_version`, `sim_device` and `app_build`. Everything else
(`external_terminal`, `api_key`, `browser_profile`) is dropped, and each task
reads its API key from `.env`.

## Several real devices (`devices`)

With `device="hardware"`, `devices` runs one task on each paired iPhone or iPad,
or each Android phone, all at the same time. Name each device as Settings →
Connect Device saved it (case doesn't matter) and give it its task. The tasks go
only in `devices`: leave `task` and `extra_tasks` out.

```python
run_agent(
    mode="mobile use, ios",
    provider="openrouter",
    model="gemini-3.8-flash",
    device="hardware",
    devices={
        "My iPhone": "open Settings and read the iOS version",
        "Work iPad": "open Notes and write a note saying hello",
    },
)
```

On Android the same, with `mode="mobile use, android"`. A phone is saved under
its model, so two phones of one model share a name: name those by their serial
instead (the "not connected" error lists every phone with its serial).

```python
run_agent(
    mode="mobile use, android",
    provider="openrouter",
    model="gemini-3.8-flash",
    device="hardware",
    devices={
        "moto g77": "open Settings and read the Android version",
        "R5CT12ABCDE": "open Chrome and search for the weather",   # a serial
    },
)
```

- Every device must be connected in Settings and plugged in by **cable**. A
  name that matches no device, two plugged-in devices with the same name, or a
  device that is not plugged in stops the run before anything starts, and says
  what to do.
- On iOS the parent connects every device first, all at once (each may ask for
  its passcode), each on its own WebDriverAgent port (8100, 8101, …), then
  starts one agent per device, and closes every device at the end: success,
  error, or `Ctrl+C`. On Android each agent connects its own phone (adb and the
  phone helper) and closes it when it ends.
- Output is prefixed by device name (`[My iPhone] ...`), each device works in a
  folder named after it, with spaces and signs made `_` (`./parallel/My_iPhone/`),
  and each entry of `results` also has a `"device"` key.
- `save_conversation` and `speed` reach the tasks. One entry works too: it
  picks that device when several are plugged in.
- Don't run it while the desktop app has a phone connected. On iOS the run
  takes over port 8100, which the app's phone connection uses, as a single
  terminal run does; on Android a phone the app holds can't take a second
  helper.

## Where results and logs go

Each task runs inside its own working directory under `./parallel/`:

```
parallel/
├── task_1/
│   ├── result.json        # {"status": "success"|"incomplete"|"error"|"stopped", "message": ...}
│   ├── conversation/      # if save_conversation=True
│   ├── raw_reasoning/
│   └── debug/
├── task_2/
└── task_3/
```

⚠️ `./parallel/` is **deleted and recreated on every parallel run**, so copy
out anything you want to keep before running again.

`run_agent` returns a combined dict:

```python
{"status": "success"|"error", "message": "...",
 "results": [{"task": "...", "status": "...", "message": "..."}, ...]}
```

## Tips

- **Headless (browser):** with a visible window, N agents share one browser window,
  each in a background tab of its own; the window keeps showing whatever tab
  was in front, so click a tab to watch that agent. Pass `headless=True`
  (Part 1) for unattended runs.
- **One task = simpler path:** if every entry in `extra_tasks` is `None` or
  empty, the normal single-agent path runs, with no `parallel/` folder and no
  child processes.
- **Independent tasks only:** the agents don't talk to each other. Write each
  task so it stands alone; don't make task 3 depend on task 2's result.
- **iOS: how many tasks can I run?** As many as the Mac has RAM for. With
  `sim_device="iphone"` (the default) or `"ipad"`, each task claims a free
  simulator of that kind and one is created when all are taken. An exact
  simulator name can only be claimed once, so asking for more tasks than there
  are simulators by that name stops with "Not enough simulators".
- **iOS: the first parallel run is slower.** Each task builds WebDriverAgent into
  its own folder (`build-sim`, `build-sim-2`, …) because concurrent builds
  sharing one folder re-sign the same app underneath each other and kill one
  another's test runner. Task 1 reuses the build you already have, so only the
  extra tasks pay, and only once (~270 MB each, all gitignored).
- **iOS: watch them work.** Every simulator shows in one "iOS Simulator"
  window, side by side, instead of Simulator.app windows stacked on top of
  each other. They are all shut down when the run ends.
- **iOS: your own app on every simulator.** Pass `app_build` (Part 6). Each
  simulator starts installing it the moment it has booted, all at the same
  time, never one after another, and no agent starts until every simulator
  has it.
- **Android: every task starts the same.** Each copy of the emulator starts
  from the saved first boot, a fresh phone, and keeps nothing of its own, so
  the tasks can't change each other's start, or the next run's.
- **Android: watch them work.** Every copy shows in the one "Android Emulator"
  window, side by side, the way the iOS simulators do; the emulators
  themselves run with no window.
- **Android: your own app on every emulator.** Pass `app_build` (Part 10): each
  copy installs it as soon as it has started, and no agent starts until every
  copy has it.

## Under the hood

Implemented in [AutoCua/agent_launcher.py](AutoCua/agent_launcher.py):
`run_agent(..., extra_tasks=[...])` filters out empty entries and, if any
remain, hands `[task] + extras` to either `run_parallel_web_agents()`, with one
`python -m AutoCua.browser.agent` child per task against the shared Chrome port,
or `run_parallel_sim_agents()`, with one simulator + one WebDriverAgent
(`WDA_PORT` 8100, 8101, …) + one `python -m AutoCua.ios.agent` child per task.
Each iOS child gets its port via `AutoCua_WDA_PORT` and its own
`AutoCua/ios/scratchpad/task_N/` via `AutoCua_IOS_SESSION`, so parallel agents
never share a screen, a port, or a notes folder. Android goes to
`run_parallel_emulator_agents()`, with one read-only emulator copy + one
`python -m AutoCua.android.agent` child per task; each child gets its
emulator via `AutoCua_ANDROID_SERIAL` and its own
`AutoCua/android/scratchpad/task_N/` via `AutoCua_ANDROID_SESSION`. You can
also call any of these functions directly from your own script.

---

# Part 3 — Speed mode (`speed`)

## What it is

`speed` picks between two ways of running the main agent loop:

| | `"quality"` (default) | `"fast"` |
|---|---|---|
| System prompt | `system_prompt.md` (full) | `fast_system_prompt.md` (leaner) |
| Per-step notes | `thinking` + `memory` + `next_goal` (the `reasoning` tool) | `next_goal` only (the `memory` tool) |
| Reasoning per step | More deliberate | Lighter: fewer tokens, quicker steps |
| Best for | Complex / multi-step / unfamiliar tasks | Simple, well-defined tasks where latency matters |

Both modes have the same action tools. `fast` swaps the notes the model writes
each step for `next_goal` alone and uses a shorter prompt, so each step is
cheaper and quicker. In the `"browser"` mode it goes further: the model gets the
element tree without the screenshot, and the on-page cursor no longer glides
between actions.

## Which modes support it

| Mode | `speed` supported? |
|---|---|
| `"computer use"` (Windows, macOS, Linux) | ✅ `"quality"` / `"fast"` |
| `"browser"` | ✅ `"quality"` / `"fast"` |
| `"mobile use, ios"` | ✅ `"quality"` / `"fast"` |
| `"coder"` | ❌ Ignored |

The coding agents that `"computer use"` hands work to don't take `speed`
either; it applies to the main agent only.

## Default

**`speed="quality"`.** Only `"fast"` (any case) selects fast mode; any other
value means quality. If you don't pass `speed` at all, you get quality mode.

```python
run_agent(
    mode="computer use",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open Notepad and type hello",
    speed="fast",           # "quality" (the default) or "fast"
)
```

## When to use which

- **`"quality"` (default)**: first runs, anything multi-step, tasks where the
  agent needs to plan or recover from surprises. Start here.
- **`"fast"`**: short, well-defined tasks you've seen the agent do reliably
  ("open X and click Y", "read the number on this screen") where you want
  lower latency and fewer tokens per step.

## Under the hood

Each platform's `AgentService.__init__` (e.g.
[AutoCua/windows/agent/computer_use/service.py](AutoCua/windows/agent/computer_use/service.py))
normalises `speed`, loads `fast_system_prompt.md` or `system_prompt.md` from
the same folder, and passes the mode to `LLMManager`, which sends the
`MAIN_TOOLS_FAST` registry (notes tool `memory`) or `MAIN_TOOLS` (notes tool
`reasoning`). The browser agent does the same in Rust
([AutoCua/browser/agent/main_driver/service.rs](AutoCua/browser/agent/main_driver/service.rs)),
and falls back to quality only if its `fast_system_prompt.md` is missing.

---

# Part 4 — Conversation saving (`save_conversation`)

## What it is

`save_conversation` makes the agent write a readable log of **exactly what it
sent to the LLM at every step**: the system prompt, the interleaved
assistant/user turns, and the response it got back. It's the tool for
debugging "why did the agent do that?" and for reviewing a run after the fact.

Works in **every mode**.

## Default

**`save_conversation=False`: no conversation log.** Two things still touch the
disk either way: every `"computer use"`, `"browser"` and `"mobile use"` run
clears `./debug/` when it starts, so don't keep your own files there; and the
coding agents that `"computer use"` hands work to always log under
`./cli_conversation/`. A run leaves `./conversation/` and `./raw_reasoning/`
alone unless it saves its own conversation: with `True` it clears them first.

## What it writes (when `True`)

Files land in the **current working directory**, wherever you ran
`python main.py` from:

```
conversation/
├── conversation.txt        # session header, started fresh each run
├── conversation_1.txt      # step 1: full payload sent + response received
├── conversation_2.txt      # step 2 ...
└── ...
raw_reasoning/              # raw LLM outputs per step (cleared each saving run)
```

Each `conversation_N.txt` is a "memory snapshot", a faithful peek at what the
agent could see at step N. You'll also see
`Memory snapshot saved: conversation_N.txt` in the terminal after each step.

⚠️ Both folders are **reset at the start of every run that saves its
conversation** (a run without it leaves them), so copy anything you want to
keep before the next one.

- **`"coder"`** writes `./cli_conversation/<session id>/conversation_N.txt`
  with a `raw_reasoning/` folder inside it instead, one folder per run, and
  never clears old ones.
- **Parallel runs** (Part 2) write each task's copy under
  `./parallel/task_N/` (a `devices` run: under each device's folder, e.g.
  `./parallel/My_iPhone/`).

## How to turn it on in main.py

```python
run_agent(
    mode="computer use",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open Notepad and type hello",
    save_conversation=True,   # writes conversation/ + raw_reasoning/
)
```

Remove the argument (or pass `False`) to stop writing logs.

## When to use which

- **`False` (default)**: normal runs and demos; skips the per-step file
  writes.
- **`True`**: debugging a task that goes wrong, tuning prompts, or when you
  need an audit trail of what the agent saw and decided at each step.

## Under the hood

Each `AgentService.__init__` (e.g.
[AutoCua/windows/agent/computer_use/service.py](AutoCua/windows/agent/computer_use/service.py))
resets `conversation/` and `raw_reasoning/` only when the flag is on, then calls
`_save_conversation_snapshot()` after every LLM step to write
`conversation_N.txt`. The browser agent does the same in Rust
(`save_conversation_snapshot` in
[AutoCua/browser/agent/main_driver/service.rs](AutoCua/browser/agent/main_driver/service.rs)).

---

# Part 5 — Together AI provider (`provider="together"`)

## What it is

Together AI is an OpenAI-compatible provider with native tool calling and
image input. Available in every mode, on every platform. Set
`TOGETHER_API_KEY` in `.env` for a terminal run; a key saved in the app's
Settings → API Keys is used too, after `.env`.

| `model=` | Together model id |
|---|---|
| `inkling` | `thinkingmachines/Inkling` |
| `muse-glimmer-30b` | `meta-models/Muse-Glimmer-30B` |
| `minimax-m3` | `MiniMaxAI/MiniMax-M3` |

## How the `web` tool works on Together

Together has no native web search. When `SPECSTREAM_API_KEY` is set in `.env` or
Settings -> API Keys, the `web` tool queries SpecStream's Search API
(`https://api.specstream.ai/v1/web-search`) directly (`AutoCua/universal_tool/web/specstream_search.rs`).
When only `SOFYA_API_KEY` is set, it queries Sofya's Search API
(`https://sofya.co/v1/search`) the same way (`AutoCua/universal_tool/web/sofya_search.rs`).
Otherwise, when an agent calls the `web` tool with `provider="together"`, the
query is handed to the **browser agent** (`AutoCua/browser`) running **headless on
the same model**, and its final `done` report comes back as the web result. Expect
that step to take a few minutes rather than seconds.

- Runs in its own headless Chrome on port **9333** (`AutoCua_WEB_FALLBACK_PORT`)
  with its own profile **web_fallback** (`AutoCua_WEB_FALLBACK_PROFILE`), never
  the visible one the `"browser"` mode uses, so it can't disturb the desktop agent's
  screen.
- Wall-clock cap **15 min** (`AutoCua_WEB_FALLBACK_TIMEOUT`, seconds); the
  Stop button / Ctrl+C interrupts it.
- Each run's `result.json` + `agent.log` are kept under
  `AutoCua_data/web_fallback/<run-id>/` for inspection.

Implementation: `AutoCua/universal_tool/web/web_agent.rs`. The `web` tool is one shared
Rust tool, in `AutoCua/universal_tool/web`, used by every agent: computer use on macOS,
Windows and Linux, the iPhone and Android agents, and the coder.

## Cerebras (`provider="cerebras"`)

Cerebras works the same way: an OpenAI-compatible provider with native tool calling and image
input on every platform, and no native web search, so its `web` tool also goes to the headless
browser agent described above. Set `CEREBRAS_API_KEY` in `.env` for a terminal run; a key
saved in the app's Settings → API Keys is used too, after `.env`.

| `model=` | Cerebras model id |
|---|---|
| `qwen-3.8-27b` | `qwen-3.8-27b` |

Every request sends `temperature` 1, `top_p` 0.95, `seed` 42 and `max_completion_tokens` 32768 (10000 for the memory-compression handoff).
`reasoning_effort` is `high` for the coder and its minions and `low` for every other agent.

## Requesty (`provider="requesty"`)

Requesty is an OpenAI-compatible router: one key for models from many labs, with `vendor/model`
ids. Native tool calling and image input on every platform, and its `web` tool also goes to the
headless browser agent described above. Set `REQUESTY_API_KEY` in `.env` for a terminal run (keys
at https://app.requesty.ai/api-keys); a key saved in the app's Settings → API Keys is used too,
after `.env`.

| `model=` | Requesty model id |
|---|---|
| `claude-opus-5.6` | `anthropic/claude-opus-5-6` |
| `claude-sonnet-5.6` | `anthropic/claude-sonnet-5-6` |
| `claude-haiku-5.5` | `anthropic/claude-haiku-5-5` |
| `gemini-3.6-flash` | `google/gemini-3.6-flash` |
| `gemini-4-argon` | `vertex/gemini-4-argon` |
| `gpt-6.3-astra` | `openai/gpt-6.3-astra` |
| `grok-4.7` | `xai/grok-4.7` |
| `particle-1` | `particle/particle-1` |
| `minimax-m3.1-flash` | `minimaxi/minimax-m3.1-flash` |
| `deepseek-v4.1-flash-1017` | `deepseek/deepseek-v4.1-flash-1017` |

Any other id from https://router.requesty.ai/v1/models can be passed as `model=` and is sent as is.
Every request sends `temperature` 0.2, the model's own `max_tokens` (its line in
[view.rs](AutoCua/llm_provider/requesty/view.rs); 10000 for the memory-compression handoff) and
Requesty's prompt caching (`requesty.auto_cache`). A model with a level in the table also gets it as
`reasoning_effort`; the others keep their own default.

## AWS Bedrock (`provider="aws"`)

Amazon Bedrock through its Converse API, with native tool calling and image input on every
platform. It has no native web search, so its `web` tool also goes to the headless browser
agent described above. Set `AWS_API_KEY` (a Bedrock API key) in `.env` for a terminal run; a
key saved in the app's Settings → API Keys is used too, after `.env`.

Every model is a `global.` cross-Region inference profile: the call goes in through one
regional endpoint, `AWS_BEDROCK_REGION` in `.env` (default `eu-west-2`), and AWS runs it in
whichever region has capacity.

| `model=` | Bedrock model id |
|---|---|
| `kimi-k3` | `global.moonshotai.kimi-k3` |
| `grok-4.7` | `global.xai.grok-4.7` |
| `claude-opus-5.6` | `global.anthropic.claude-opus-5-6` |
| `claude-sonnet-5.6` | `global.anthropic.claude-sonnet-5-6` |
| `claude-haiku-5.5` | `global.anthropic.claude-haiku-5-5` |

Claude gets `effort` `low` and prompt caching, Kimi K3 and Grok 4.7 get reasoning `low`. The output
cap is 32768 tokens on all five, 10000 for the memory-compression handoff.
No sampling parameter is sent.

Claude Opus 5.6 needs one step in the AWS account first, once per region: AWS serves it only when the
account's data retention mode is `aws_review`, which lets AWS keep and review what is sent to that
model. There is no console page for it:
`aws bedrock put-account-data-retention --mode aws_review --region eu-west-2`

## H Company (`provider="hcompany"`)

H Company's Models API serves the Holo models, vision models made for GUI and computer-use agents,
through an OpenAI-compatible endpoint (`https://api.hcompany.ai/v1`), with native tool calling and
image input on every platform. It has no native web search, so its `web` tool also goes to the
headless browser agent described above. Set `HCOMPANY_API_KEY` in `.env` for a terminal run (keys
at https://platform.hcompany.ai/settings/api-keys); a key saved in the app's Settings → API Keys is
used too, after `.env`.

| `model=` | H Company model id | Account | Context |
|---|---|---|---|
| `holo4-27b` | `holo4-27b` | paid | 262,144 |
| `holo4-35b-a3b` | `holo4-35b-a3b` | paid | 262,144 |
| `holo3-1-35b-a3b` | `holo3-1-35b-a3b` | free or paid | 65,537 |

A free account may call only `holo3-1-35b-a3b`, at 10 requests a minute. The Holo4 models answer
`402 insufficient_credit` until credits are added at https://platform.hcompany.ai/settings/billing.
Over the requests a minute the API answers `429` with the seconds to wait: the request waits that
long and is sent again, up to three times, so a run on a free account slows down instead of ending.
`holo3-122b-a10b`, the fourth model the API serves, takes no tools, so no agent can run on it.

Every request sends `temperature` 0.8 (0 for the memory-compression handoff: H Company's own
figures for an agent loop and for a single call) and as `max_tokens` the model's own maximum
(16384 on Holo4, 8192 on Holo3.1; 10000 for the memory-compression handoff on Holo4). Thinking stays
as the API has it, on. Each screenshot goes in `<observation>` tags, as Holo is trained to get one,
and a request holds 5 images at most.

`holo3-1-35b-a3b` has a 65,537-token context, below the 110k tokens at which memory compression
starts, so a long run on it ends at the API's context limit. `AutoCua_COMPRESS_THRESHOLD` (for
example `45000`) in the environment makes compression start earlier for computer use, the phone
agents and most browser and coder steps. It does not reach the browser agent's scrape mode or the
coder's sub-agents, which never compress: long scrapes and long coding tasks need a Holo4 model.

## Ollama (`provider="ollama"`)

A model running on your own machine through [Ollama](https://ollama.com): no API key and nothing
billed per call. Start the Ollama app (or `ollama serve`), pull a model, and pass the name
`ollama list` shows. Requests go to Ollama's OpenAI-compatible endpoint at
`http://127.0.0.1:11434/v1`; set `OLLAMA_HOST` (as for Ollama's own CLI: `host`, `host:port` or a
URL) to use an Ollama elsewhere, and `OLLAMA_API_KEY` only if that one sits behind a key. It has
no native web search, so its `web` tool also goes to the headless browser agent described above.

| `model=` | thinking | coder |
|---|---|---|
| `qwen3.8:27b` | off (`none`) | `medium` |
| `qwen3.6:35b-a3b-nvfp4` | off (`none`) | `medium` |
| `ornith-1.5:35b` | off (`none`) | `medium` |

`qwen3.6:35b-a3b-nvfp4` and `ornith-1.5:35b` are mixtures of experts (about 3B of their 35-36B
parameters active per token) and read a prompt about four times as fast as `qwen3.8:27b`: on an
M5 Pro a computer-use step took 4 to 6 seconds against 17 to 27. Ornith, trained further for
agents, acted on the very first step, as `qwen3.8:27b` did, which suits computer use; Qwen3.6 was
the quickest at a small coder task (22 seconds, Ornith 33, `qwen3.8:27b` 76). Run local models in
quality mode: in fast mode most other local models tested answered without any tool call.

Any other pulled model can be passed as `model=` and is sent as is, thinking at its own default.
The app's model list shows every pulled model that can call tools, read when the app opens (reopen
it after pulling another or starting Ollama); Telegram reads it on every pick, and offers Ollama
only while it runs. A model needs `tools` in `ollama show <model>` for every agent, and `vision`
for computer use, the browser agent and mobile use: without either, the run stops at once and says why. The lists
mark a model without vision, which suits the coder only. Thinking levels are the model's own:
Qwen3.8 has off, `low`, `medium` and `xhigh`, and a level a model does not have is ignored without
an error.

Every request sends `max_tokens` 32768 (10000 for the memory-compression handoff) and no sampling
parameter, so the model's own settings apply. A model on your machine reads a prompt slowly: Qwen3.8 27B reads about
400 tokens a second on an M5 Pro. A run's first step reads the whole prompt (about 20k tokens,
roughly 50 seconds); after that Ollama reuses what it read, so a coder step takes about 4 to 15
seconds and a computer-use step about 30 (each brings a new screenshot and element list, about 9k
tokens). Each call may therefore take up to 15 minutes instead of the usual 3. Ollama answers one
call at a time and keeps one prompt read: two agents on it at once (the coder's subagents, a
parallel run, the `web` tool's browser agent) wait for each other, and each makes the other read
its whole prompt again. Ollama takes `tool_choice` `required` without enforcing it, so a model can
answer in text; the agents answer that with a "no tool called" nudge to act, and stop after three
in a row.

A run's prompt grows until memory compression starts at 110k tokens, so the model's context window
must hold that plus some room; the run checks it after the first answer. A window too small for
even a first step stops the run with what to change. A smaller one only says so: on Ollama's
llama.cpp engine (GGUF models) the window is `OLLAMA_CONTEXT_LENGTH` (else a default Ollama sizes
to the machine's memory) and a longer prompt is cut from the start without an error, so it names
the `OLLAMA_CONTEXT_LENGTH` to restart Ollama with; on its MLX engine (Apple Silicon builds such as
`qwen3.8:27b`, with a 262144-token window) a model gets its own maximum. Either way it names the
`AutoCua_COMPRESS_THRESHOLD` that makes compression start in time, where the window allows one.

---

# Part 6 — iOS device target (`"mobile use, ios"`)

## What it is

`device` picks WHAT the iOS agent drives:

| | `"simulation"` (default) | `"hardware"` |
|---|---|---|
| Runs on | An iOS Simulator on this Mac | The paired iPhone or iPad (the most recently paired one, or each one `devices` names) |
| iOS version | `ios_version` picks the runtime (e.g. `"26.5"`) | Whatever the device runs; `ios_version` is ignored |
| Needs | Full Xcode plus its iOS simulator platform, a separate one-time download of about 8.5 GB (`bash setup_mac.sh --ios` offers it, or `xcodebuild -downloadPlatform iOS`): no signing, no Apple account, no pairing | One-time pairing in Settings → Connect Device (Team ID signing, WDA install) |
| First start | Builds WebDriverAgent for the simulator once, a few minutes; later runs boot + attach in under a minute | Seconds (WDA is pre-installed at pairing) |
| Agent behaviour | Same: identical WDA endpoints, tree, taps, screenshots | Same |

`"simulator"` is accepted as another spelling of `"simulation"`; any other
value raises `ValueError`.

## Default

**`device="simulation"`.** Omitting it boots the best installed simulator.
Hardware is the explicit opt-in.

## Choosing the simulator (`ios_version`, `sim_device`)

Both apply to `device="simulation"` only; with `"hardware"` they are ignored
with a printed notice.

- **`ios_version`** picks the runtime, matched by prefix: `"26"` takes any 26.x,
  `"26.5"` takes 26.5. **Default:** an already-booted simulator if one fits,
  otherwise the newest runtime your Xcode can build for. Naming a version
  that isn't installed **asks on the terminal, then downloads it**
  (`xcodebuild -downloadPlatform`, several GB, up to
  `AutoCua_IOS_DOWNLOAD_TIMEOUT` = 5400 s); `AutoCua_IOS_AUTO_DOWNLOAD=1` skips
  the question, `=0` makes it an error instead.
- **`sim_device`** picks the simulator: `"iphone"` (the default) or `"ipad"`
  take any free simulator of that kind and create one if there is none, or
  pass an exact simulator name such as `"iPad Pro 11-inch (M5)"` (any case).
  A partial name is treated as an exact one and fails.

## How to use it in main.py

```python
run_agent(
    mode="mobile use, ios",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open Settings and turn on Dark Mode",
    device="simulation",    # or "hardware" for the paired iPhone/iPad
    ios_version="26.5",     # simulation only; leave out for the newest installed
    sim_device="iphone",    # simulation only: "iphone", "ipad" or an exact simulator name
)
```

These flags are ignored by every other mode, so they're safe to leave in place
when you switch `mode`.

`device="simulation"` is also what unlocks **parallel tasks** on iOS with
`extra_tasks`, since each task gets its own simulator. On real devices,
`devices` runs one task per paired iPhone or iPad instead. See Part 2.

## Installing your own app (`app_build`), simulation only

> ⚠️ **`app_build` works with `device="simulation"` ONLY.** It installs onto an
> iOS Simulator. With `device="hardware"` the run stops straight away with a
> `ValueError`; it never touches your paired device.

Want the agent to test **your** app? Drop the build into
`AutoCua_data/app_build/` and name the file in `app_build`. It is installed on
the simulator before the agent starts, so the agent finds it on the home screen
like any other app.

**1. Put the build in the folder:**

```
AutoCua_data/
└── app_build/
    └── MyApp-Simulator.ipa      # or MyApp.app
```

`AutoCua_data/` sits next to `main.py` when you run `python main.py` from the
repo (in your home folder for the packaged app, in the working directory for a
pip install).

**2. Name it in `main.py`:**

```python
run_agent(
    mode="mobile use, ios",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open MyApp and sign up with a test account",
    device="simulation",                 # required: app_build is simulation only
    app_build="MyApp-Simulator.ipa",     # exact file name in AutoCua_data/app_build/
)
```

Leaving `app_build` out (the default, `None`) installs nothing.

| | |
|---|---|
| Accepted files | `.ipa` or `.app` |
| Must be | A **simulator** build (built for `iphonesimulator`). An App Store / device `.ipa` is built for a real iPhone and won't run on the simulator. |
| When it installs | The moment the simulator has booted, **at the same time** as WebDriverAgent starts, not after it |
| Agent starts | Only once WebDriverAgent is ready **and** the app is installed |
| Parallel tasks (Part 2) | Every simulator installs it at once, each as soon as it has booted |
| After the run | The simulator shuts down; the app stays on it, and the next run installs over it |

### No app, no run

The agent never starts on a simulator that doesn't have the app. Each of these
stops the run with a clear message (and shuts the simulator down if it had
already booted):

- the file isn't in `AutoCua_data/app_build/`, caught **before** any simulator
  boots, so you don't wait minutes to find out
- the `.ipa` has no `.app` inside, or the app has no bundle id
- `xcrun simctl install` fails
- the simulator still doesn't list the app 2 minutes after installing
- `app_build` is set together with `device="hardware"`

### How to get a simulator build

In Xcode, pick an iOS Simulator as the run destination and build (⌘B); the
`.app` is under *Products* (right-click → Show in Finder). From the command
line:

```
xcodebuild -scheme MyApp -sdk iphonesimulator -configuration Debug -derivedDataPath build
# → build/Build/Products/Debug-iphonesimulator/MyApp.app
```

Copy that `.app` into `AutoCua_data/app_build/`, or an `.ipa`, which is just
the `.app` zipped inside a `Payload/` folder.

## When to use which

- **`"simulation"` (default)**: day-to-day runs, testing tasks, no phone on
  the desk, or when you need a specific iOS version.
- **`"hardware"`**: anything that needs the real device: real apps with your
  logins, camera, cellular, notifications, App Store apps not in the simulator.
  With several devices paired, the most recently paired one is used, unless
  `devices` names them (Part 2).

## Under the hood

The launcher branches in [AutoCua/agent_launcher.py](AutoCua/agent_launcher.py):
hardware keeps the existing `wda_session` (pymobiledevice3 USB forward +
xcuitest launch of the pre-installed WDA). Simulation uses
[AutoCua/ios_connector/sim_session.py](AutoCua/ios_connector/sim_session.py):
`xcrun simctl` resolves/boots the device, then one unsigned
`xcodebuild test -destination "platform=iOS Simulator,id=<udid>"` serves WDA on the same
`localhost:8100` the agent already talks to, so the whole agent stack is
unchanged. App scanning switches from `pymobiledevice3 apps list` to
`xcrun simctl listapps` automatically. The simulator runs headless: the run
is shown in our own window ([sim_view.py](AutoCua/utils/sim_view.py)),
one device in the middle or several side by side, each screen being that
WDA's live MJPEG stream (port 9100, 9101, ...). On teardown the window
closes, WDA is stopped and the simulator is **shut down**: it's not a real
device, so nothing is left running after the agent terminates.

`app_build` lives in [AutoCua/agent_launcher.py](AutoCua/agent_launcher.py): `_unpack_app_build()` finds the build and
unpacks an `.ipa` once, before any simulator boots; as soon as
`sim_session.activate()` returns (simulator booted, WDA starting),
`_install_in_background()` runs `xcrun simctl install` on its own thread and
polls `xcrun simctl get_app_container` until the app is listed. The launcher
waits for that thread before the agent starts and re-raises any failure. For
parallel tasks each simulator's boot thread starts its own install.

---

# Part 7 — UI mode (`ui`)

## What it is

`main.py` is the only entry point. By default it runs `task` in the terminal;
with `ui=True` it opens the **desktop app** instead (the native window with
the chat, stages, skills and settings) and returns when that window closes.

| | `ui=False` (default) | `ui=True` |
|---|---|---|
| What runs | `task` from `main.py`, in the terminal | The desktop app |
| Mode / model / task | From `main.py` | Chosen inside the app |
| Other flags in `run_agent(...)` | Honoured | Ignored |
| Needs | An API key | An API key (Settings → API Keys works too). For the Chromium window, Electron: the first launch asks whether to download it (120 to 160 MB, once); without it the app opens in pywebview |

## Default

**`ui=False`: terminal.** Nothing opens; the agent prints its steps to the
terminal exactly as described in the parts above.

## How to turn it on in main.py

```python
run_agent(
    mode="computer use",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="",                # still required, but the app has its own task box
    ui=True,                # open the desktop app instead of running the task
)
```

`mode`, `provider`, `model` and `task` are still required, but the app ignores
them, along with every other flag (`speed`, `save_conversation`,
`external_terminal`, …). The app has its own mode, model, task and speed
controls, but nothing for `save_conversation`, `external_terminal`,
`headless`, parallel tasks or the iOS simulator options: those work only in a
terminal run.

## Under the hood

`run_agent` checks `ui` before anything else. When it is `True` it imports
`AutoCua.ui.service` and calls its `main()`; the order-sensitive process
bootstrap runs at that import. `main()` then looks for Electron, which runs the
Chromium window (`AutoCua/desktop`): the copy a checkout's `npm install` put
there, else the one `AutoCua/utils/electron.py` fetched into a per-user cache.
When there is neither, it asks on the terminal whether to fetch it (the
official release zip, 120 to 160 MB, checked against a pinned SHA-256; no
Node.js needed) and downloads nothing without a `y`: `n` is remembered,
Enter means not now, and with no terminal nothing is asked.
`python -m AutoCua.utils.electron` fetches it any time. With Electron,
`main()` starts the shell and waits for it to quit: the shell runs the backend
as a process of its own (`python -m AutoCua.ui.service --desktop`), which
tells the launcher once it is serving. On a Linux that keeps Chromium's
sandbox from starting (Ubuntu 24.04 and newer, unless Electron's
`chrome-sandbox` is owned by root and setuid), the shell starts with
`--no-sandbox` and says how to turn the sandbox on. Without Electron, with
`AUTOCUA_UI=webview`, on a machine Electron cannot run on (macOS older than
13), or when the shell
fails before the backend is serving (it exits with an error), Flask starts in
a daemon thread and the pywebview window opens on the main thread. While the
Chromium window is open, a second launch only brings it to the front. Either way Flask serves on AutoCua's own port,
27321 (`127.0.0.1` on every OS, never the LAN, and it refuses requests from
other hostnames or websites, and any `/api/` call without that run's secret
token, which only the app's window gets); when another program holds that port, the app
takes a free one for that run and stops nothing. The call returns once the
window is closed. The import only happens in UI mode, so a terminal run never
loads Flask or pywebview.

---

# Part 8 — Coding agents in their own windows (`external_terminal`)

## What it is

`"computer use"` hands coding work to a **coding agent**, which can split it
further across **minions**. By default they run hidden in the background and
their output is not shown in the `main.py` terminal. With
`external_terminal=True` each one opens in **its own terminal window**, so you
can watch it work:

| Platform | Window |
|---|---|
| Windows | A new console window |
| macOS | A Terminal.app window |
| Linux | The first of `gnome-terminal`, `ptyxis`, `konsole`, `xfce4-terminal`, `x-terminal-emulator`, `xterm` that is installed |

In the `"coder"` mode the coding agent already runs in your terminal, so the flag
only opens its minions in their own windows.

## Default

**`external_terminal=False`**: coding agents and minions run in the
background.

```python
run_agent(
    mode="computer use",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="build a small website about cats and open it in the browser",
    external_terminal=True,   # watch each coding agent and minion in its own window
)
```

- Ignored by `"browser"`, `"mobile use, ios"`, parallel runs and `ui=True`.
- A run that never hands work to a coding agent opens no windows.
- Linux needs one of the terminals listed above installed: with none of them,
  the run waits on a coding agent that never started.
- On macOS and Linux the windows stay open after the coding agent or minion
  finishes, so its output can still be read; close them yourself. On Windows
  each console window closes as soon as its agent exits.

---

# Part 9 — `api_key` and `os`

## `api_key`

Gives the provider's key for this run only, instead of reading
`<PROVIDER>_API_KEY` from the environment or `.env`:

```python
run_agent(
    mode="computer use",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open Notepad and type hello",
    api_key="sk-or-...",      # overrides OPENROUTER_API_KEY for this run
)
```

- **Default: `None`**, so the key comes from `.env`. Prefer `.env`: a key in
  `main.py` is easy to commit by accident, and this one is also passed on the
  command line of every coding agent and minion the run starts, where other
  programs on the machine can see it.
- Single task only: parallel runs drop it, and each task reads `.env`.
- Google models served through Vertex use their own credentials and ignore it.

## `os`

Only for `mode="mobile use"` written **without** the device:
`mode="mobile use", os="ios"` is the same as `mode="mobile use, ios"`. A
device written in `mode` wins, and `os` never picks the host OS for
`"computer use"` or `"coder"`, which is always detected automatically.
**Default: `None`.** Writing `mode="mobile use, ios"` is simpler.

---

# Part 10 — Android device target (`"mobile use, android"`)

## What it is

`device` picks WHAT the Android agent drives:

| | `"simulation"` (default) | `"hardware"` |
|---|---|---|
| Runs on | Google's Android emulator on this computer | Your Android phone on USB (from the desktop app also over Wi-Fi) |
| Android version | `android_version` picks it, `"11"` to `"17"` | Whatever the phone runs; `android_version` is ignored |
| Phone or tablet | `sim_device`: `"phone"` (default) or `"tablet"` | Whatever it is; `sim_device` is ignored |
| Needs | The computer's hypervisor (below). Nothing to install by hand: no Java, no Android Studio | USB debugging on, and **Allow** tapped once |
| First start | Asks you to accept Google's SDK terms, fetches the emulator (about 420 MB) and that Android (1.2 to 2.1 GB), once, then one first boot of 15 to 30 s that is saved | Seconds |
| Later starts | About 5 s (12 s when several start at once): a fresh copy, from the saved first boot | Seconds |
| Between runs | Nothing is kept. Every run is a fresh phone: Google's apps, your `app_build`, nothing else | Everything stays on the phone |
| Agent behaviour | Same: the same phone helper, tree, taps and screenshots | Same |

`"simulator"` is accepted as another spelling of `"simulation"`; any other
value raises `ValueError`.

## Default

**`device="simulation"`**, as on iOS. A script that should drive your phone
says `device="hardware"`.

## Choosing the emulator (`android_version`, `sim_device`)

Both apply to `device="simulation"` only; with `"hardware"` they are ignored
with a printed notice.

- **`android_version`**: `"11"`, `"12"`, `"13"`, `"14"`, `"15"`, `"16"` or
  `"17"` (`16`, `"16.0"` and `"Android 16"` work too). **Default:** the newest
  one already downloaded, else `"17"`. A version that isn't here yet is
  **downloaded** first. Android 10 isn't offered yet: not tried with the
  helper's screenshots (a real Android 10 phone is fine).
- **`sim_device`**: `"phone"` (the default, a 1080 × 2400 screen) or `"tablet"`
  (2560 × 1600, landscape).

Each Android version and kind is a virtual device of its own,
`AutoCua_Android_<version>_<kind>`, made on its first run: one normal boot to
the home screen, then a stop that saves that moment. Every run after that,
single or parallel, starts a read-only copy from that moment, so a run can
never leave anything behind for the next one. A tester's device: the same
start every time, a login done by the agent during the run (the vault fills
the password) and gone after it.

## Google's terms, and what it downloads

The emulator and the images are Google's, under Google's
[Android SDK terms](https://developer.android.com/studio/terms). Nothing of
them is in this repository or in the pip wheel. Before the first download,
AutoCua asks you once, on the terminal, to accept the terms, the way Android
Studio's `sdkmanager --licenses` does; your yes is remembered in a small file
in the folder below. With no terminal to ask on (an IDE's run button, CI) the
run stops and says the two ways to accept: run
`python -m AutoCua.android_connector.emulator` once on a terminal, or set
`AutoCua_ANDROID_ACCEPT_SDK_TERMS=1`.

Everything comes from Google's SDK repository, the one Android Studio uses,
pinned by release, size and SHA-1 (the checksum Google's manifest lists):

| | Size | When |
|---|---|---|
| Android Emulator 37.2.12 | about 420 MB | once |
| A Google APIs system image | 1.2 to 2.1 GB, 4 to 6 GB unpacked, plus about 5 GB for its virtual device after the first boot | once per Android version |

Google APIs images have Google's apps and services and no Play Store. They go
into a per-user cache, with the virtual devices and the emulator's logs:

```
macOS     ~/Library/Caches/AutoCua/android-sdk/
Windows   %LOCALAPPDATA%\AutoCua\android-sdk\
Linux     ~/.cache/AutoCua/android-sdk/
```

A virtual device takes about 5 GB more once it has its first boot (its data
and the saved moment, 4 GB of it, which is what makes a start take about 5 s
instead of a cold boot's 15 to 30). Deleting the folder removes everything,
and the next run fetches it again. If Android Studio's SDK (`ANDROID_HOME`,
or its default folder) already has the emulator and that version's Google APIs
image, it is used as it is and nothing is downloaded or asked; AutoCua's
virtual devices still live in its own folder, apart from yours.

## Setting it up ahead of time

The first emulator run does everything itself, but it takes minutes. To do it
before, with a check of the computer first:

```
python -m AutoCua.android_connector.emulator              # the newest Android already here, else 17, as a phone
python -m AutoCua.android_connector.emulator 15 tablet    # a version and kind of your choice
```

It prints one line per item: the computer (supported, hypervisor, disk), adb,
the phone helper, the Rust Android agent (built, on a checkout), then the
terms question, the downloads with their progress, and the first boot. A
failed item says what to do. Exit code 0 when the emulator is ready. From a
checkout, `setup_mac.sh`, `setup_linux.sh` and `setup_windows.bat` build the
Android agent next to the browser agent, and download none of the rest.

## The hypervisor

The emulator needs the computer's virtualization:

- **macOS**, Apple Silicon or Intel: built in, nothing to do.
- **Windows x64**: turn on **Windows Hypervisor Platform** (Control Panel →
  Programs → Turn Windows features on or off), then restart.
- **Linux x64**: KVM. `sudo apt install qemu-kvm`, `sudo usermod -aG kvm $USER`,
  then log out and back in. In a virtual machine, turn on nested
  virtualization.

When it's missing, the run stops before booting and says which of these to
do. Google builds no emulator for Windows or Linux on ARM.

## How to use it in main.py

```python
run_agent(
    mode="mobile use, android",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open Settings and turn on Dark theme",
    device="simulation",       # or "hardware" for your phone
    android_version="16",      # simulation only; leave out for the newest one here
    sim_device="phone",        # simulation only: "phone" or "tablet"
)
```

These flags are ignored by every other mode, so they're safe to leave in
place when you switch `mode`.

`device="simulation"` is also what unlocks **parallel tasks** on Android with
`extra_tasks`, since each task gets its own copy of the emulator. On real
phones, `devices` runs one task per phone instead. See Part 2.

## Installing your own app (`app_build`), simulation only

> ⚠️ **`app_build` works with `device="simulation"` ONLY.** With
> `device="hardware"` the run stops straight away with a `ValueError`; it
> never installs anything on your phone.

Put the `.apk` in `AutoCua_data/app_build/` (the same folder as iOS builds)
and name the file:

```python
run_agent(
    mode="mobile use, android",
    provider="openrouter",
    model="gemini-3.8-flash",
    task="open MyApp and sign up with a test account",
    app_build="MyApp.apk",       # exact file name in AutoCua_data/app_build/
)
```

| | |
|---|---|
| Accepted files | One `.apk`. An `.aab` is a store bundle, not an app: build an APK, e.g. `./gradlew assembleDebug` |
| Must be | Any APK; one with native code must carry the emulator's CPU: arm64-v8a on Apple Silicon, x86_64 elsewhere |
| When it installs | As soon as Android has started, before the agent starts, on every run |
| Parallel tasks (Part 2) | Every copy installs it as soon as it has started, all at once |
| After the run | Gone, with everything else the run did: the next run starts fresh and installs it again |

### No app, no run

Each of these stops the run with the reason, and stops the emulator if it had
started:

- the file isn't in `AutoCua_data/app_build/`, or isn't an `.apk`, caught
  **before** the emulator boots
- `adb install` doesn't answer Success
- `app_build` is set together with `device="hardware"`

## When to use which

- **`"simulation"` (default)**: testing your own app, any Android from 11 to
  17, phone or tablet, parallel tasks, no phone on the desk.
- **`"hardware"`**: anything that needs the real phone: your apps and logins,
  Play Store apps, camera, cellular, notifications. From a script it uses the
  cable; the desktop app can use Wi-Fi (README, Android).

## Under the hood

[AutoCua/android_connector/emulator.py](AutoCua/android_connector/emulator.py)'s
`prepare()` asks for the terms, fetches the emulator and the image, writes the
virtual device's `config.ini` itself (what avdmanager would write, without
Java), checks the hypervisor with the emulator's `-accel-check`, and does the
first boot: a normal boot, a wait for Android's `sys.boot_completed` and for
its start-up broadcasts to settle, Home, then `adb emu kill`, which makes the
emulator save that moment as its quick-boot snapshot. The save is checked
(the emulator's log and the snapshot's files; the emulator writes an empty
snapshot record the moment it starts, so the record alone proves nothing) and
marked in the device's folder; a first boot that fails or is interrupted
leaves no half snapshot behind and is done again next time. One process at a
time per device, with a lock file beside it. Every run then starts a copy with
`-read-only` on a free console port (5554, 5556, …), with `ANDROID_AVD_HOME`
pointing at the folder's `avd/`; the copy loads the snapshot and writes
nothing back. The launcher then starts the same phone helper a real phone
gets ([session.py](AutoCua/android_connector/session.py)) on
`emulator-<port>`, and pins that serial in `AutoCua_ANDROID_SERIAL` for the
run, so the agent never lands on a phone that is plugged in at the same time;
`device="hardware"` in turn never takes an emulator. At the end `adb emu kill`
stops the copy, in about a second since there is nothing to save. Ctrl+C
doesn't reach the emulator itself (a session of its own), only the run, which
then stops it that way. Each emulator also gets a small watcher process: when
the run dies without stopping it (a closed terminal, an IDE's Stop), the
watcher stops it the same way. Each port is claimed with a lock file in the
cache, so two runs starting at the same moment never share one. It runs with
`-no-window`, `-no-metrics` and `-crash-report-mode never`: the run's window
([sim_view.py](AutoCua/utils/sim_view.py), the iOS simulators' one, over
the same background video) shows the screen from an MJPEG preview the Android
agent serves on `AutoCua_ANDROID_PREVIEW_PORT` (JPEGs the phone helper takes,
about three a second while the window is open), the way WebDriverAgent's
stream shows a simulator.
