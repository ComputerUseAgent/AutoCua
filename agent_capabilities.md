# Agent Capabilities — every agent, and every `run_agent` setting

Reference for anyone (human or AI agent) editing [autocua.py](autocua.py). Everything
`autocua.py` does is one call to `run_agent(...)`, and this file covers every
argument that call takes.

**Two halves.** Parts 1 to 10 are the settings.
[Part 11, the full guide](#part-11--the-full-guide), is what the agents can do: the Agent
screen, the AI Browser, the agent team, phones, skills, saved sign-ins and
Telegram, and what each one needs.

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
| `provider` | `"openrouter"`, `"groq"`, `"openai"`, `"anthropic"`, `"google"`, `"perplexity"`, `"together"`, `"cerebras"`, `"requesty"`, `"xindu"`, `"aws"`, `"hcompany"`, `"inco"`, `"copilot"` or `"ollama"`. The key comes from `<PROVIDER>_API_KEY` in the environment or `.env` (e.g. `OPENROUTER_API_KEY`, or `AWS_API_KEY` for a Bedrock API key), or from `api_key=` (Part 9). Google's `-vertex` models take no key: they use `VERTEX_PROJECT_ID` / `VERTEX_LOCATION` and your Google Cloud credentials. `"copilot"` and `"ollama"` take none either: Copilot uses your GitHub sign-in, and Ollama runs a model on this machine (Part 5). |
| `model` | A model name from [model_list.txt](model_list.txt), copied exactly. It isn't checked up front: an unknown name is sent to the provider as-is and fails at the first request. |
| `task` | What the agent should do. |

All four are required for a run in the terminal. The desktop app needs none of
them: `run_agent(ui=True)` is enough (Part 7).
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
| `control` | `"computer use"` | your own screen (`"agent_screen"`: a screen of the agent's own) | 11, [The Agent screen](#the-agent-screen) |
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
headless browser behind the `web` tool on Together, Cerebras, Requesty, Xindu, AWS, H Company, Inco, GitHub Copilot and Ollama (Part 5). A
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

## How to write it in autocua.py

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
`python autocua.py` from:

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

## How to turn it on in autocua.py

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
| `deepseek-v4.1-flash-1214` | `deepseek-ai/DeepSeek-V4.1-Flash-1214` |
| `glm-5.3-flash` | `zai-org/GLM-5.3-Flash` |
| `muse-glimmer-30b` | `meta-models/Muse-Glimmer-30B` |

## How the `web` tool works on Together

Together has no native web search. When the key of a search service is set in
`.env` or Settings -> API Keys, the `web` tool asks that service: SpecStream
(`SPECSTREAM_API_KEY`), Sofya (`SOFYA_API_KEY`) or SearchApi
(`SEARCHAPI_API_KEY`), the first one in this order that has a key.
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
`reasoning_effort` is `low`, for the coder too, unless you pick another level (`off`, `medium` or `high`).

## Xindu (`provider="xindu"`)

[Xindu](https://xindu.xyz/en) is an OpenAI-compatible gateway (`https://xindu.xyz/v1`): one key for
models from many labs. It is an independent relay, not one of the labs: the conversation, the tool
results and the screenshots go through it on their way to the model, so read its
[privacy policy](https://xindu.xyz/en/legal/privacy) before you use it with sensitive data.

Native tool calling and image input on every platform, and its `web` tool also goes to the headless
browser agent described above. Set `XINDU_API_KEY` in `.env` for a terminal run (keys at
https://xindu.xyz/console/keys); a key saved in the app's Settings → API Keys is used too, after
`.env`.

| `model=` | Xindu model id |
|---|---|
| `gpt-6.3-astra` | `gpt-6.3-astra` |
| `claude-opus-5.6` | `claude-opus-5-6` |
| `gemini-4-neon` | `gemini-4-neon` |
| `gemini-4-carbon` | `gemini-4-carbon` |
| `gemini-4-hydrogen` | `gemini-4-hydrogen` |

Any other id from https://xindu.xyz/en/models can be passed as `model=` and is sent as is. A key can
be limited to some models, and then answers `403` for the others. GPT-6.3 Astra uses Responses for
tool calls; text-only handoffs and the other models use Chat Completions. Thinking is `low`, for the
coder too, unless you pick another level. Every request sends `max_tokens` 32768 (10000 for the
memory-compression handoff) and no sampling parameter. Xindu is prepaid: before each request it sets
an estimated cost aside, more for a larger `max_tokens`, and answers `402` when the balance does not
cover it.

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
| `gemini-4-carbon` | `vertex/gemini-4-carbon` |
| `gemini-4-hydrogen` | `vertex/gemini-4-hydrogen` |
| `gemini-4-neon` | `vertex/gemini-4-neon` |
| `gemini-4-helium` | `vertex/gemini-helium` |
| `gpt-6.3-astra` | `openai/gpt-6.3-astra` |
| `grok-4.7` | `xai/grok-4.7` |
| `particle-1` | `particle/particle-1` |
| `minimax-m3.1-flash` | `fireworks/minimax-m3.1-flash` |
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

## Inco (`provider="inco"`)

[Inco](https://inco.ai) serves a few open models through an OpenAI-compatible endpoint
(`https://api.inco.ai/v1`). AutoCua has the quick version of DeepSeek's newest model there, with
native tool calling and image input on every platform. Inco has no web search of its own, so the
`web` tool also goes to the headless browser agent described above. Set `INCO_API_KEY` in `.env`
for a terminal run (keys at https://platform.inco.ai/keys); a key saved in the app's Settings →
API Keys is used too, after `.env`.

| `model=` | Inco model id | Account | Context |
|---|---|---|---|
| `deepseek-v4.1-flash:fast` | `deepseek-v4.1-flash:fast` | paid | 1,048,576 |

Inco is prepaid. Per million tokens this model costs $0.60 in, $0.012 for input it has read before
and $2.40 out (December 2026). With no credit left it answers `402 credit_balance_exhausted` until
you add some at https://platform.inco.ai/billing.

Thinking is `low` unless you pick another level (`off`, `low`, `high` or `max`). Every step has to
be a tool call, also while the model thinks, and what it thought is sent back with every later step,
as DeepSeek asks. Every request sends `max_tokens` 65536 (10000 for the memory-compression handoff)
and no sampling parameter. Over Inco's rate limit the API answers `429` with the seconds to wait:
the request waits that long, a minute at most, and is sent again, up to three times.

## GitHub Copilot (`provider="copilot"`)

For everyone who has [GitHub Copilot](https://github.com/features/copilot), on their own plan or
through their company. Every agent runs on it, and there is no API key. AutoCua is not an add-on
(MCP) inside Copilot: Copilot gives the model, and AutoCua is the whole agent, with its own prompt,
tools and screenshots. This is GitHub Copilot, not Microsoft 365 Copilot.

1. Install the Copilot CLI, GitHub's own program. On macOS and Linux:
   `curl -fsSL https://gh.io/copilot-install | bash`. On Windows: `winget install GitHub.Copilot`.
2. Sign in once: `copilot login`.
3. Pick a Copilot model in the app or the extension, or pass `provider="copilot"` with a name from
   [model_list.txt](model_list.txt).

The app and the extension show only the models your account has. Your plan decides that, and in a
company its Copilot admin. AutoCua knows 21 models of Claude, GPT, Gemini and Grok there. A run with
one your account does not have stops and names the ones it has. While the program is not installed
or not signed in, the app says "Setup needed" and the extension "Set up": a click says what to do.
A sign-in shows without a restart. A model that is turned on later shows after you open the app
again.

A GitHub token in `COPILOT_GITHUB_TOKEN` takes the place of the sign-in. `COPILOT_CLI_PATH` says
where the program is, should AutoCua not find it. Thinking is `low` unless you pick another level.
Copilot has no web search for AutoCua, so the `web` tool also goes to the headless browser agent
described above. Telegram does not offer Copilot.

GitHub bills this use by its own rules. It also marks the connection AutoCua uses as experimental,
so an update of its program may change it.

## Ollama (`provider="ollama"`)

A model running on your own machine through [Ollama](https://ollama.com): no API key and nothing
billed per call. Start the Ollama app (or `ollama serve`), pull a model, and pass the name
`ollama list` shows. Requests go to Ollama's OpenAI-compatible endpoint at
`http://127.0.0.1:11434/v1`; set `OLLAMA_HOST` (as for Ollama's own CLI: `host`, `host:port` or a
URL) to use an Ollama elsewhere, and `OLLAMA_API_KEY` only if that one sits behind a key. It has
no native web search, so its `web` tool also goes to the headless browser agent described above.

| `model=` | thinking, for the coder too | levels you can pick |
|---|---|---|
| `qwen3.8:27b` | `low` | `off`, `low`, `medium`, `xhigh` |
| `qwen3.6:35b-a3b-nvfp4` | `on` | `off`, `on` |
| `ornith-1.5:35b` | `on` | `off`, `on` |
| `qwen4:35b-a3b` | `low` | `off`, `low`, `high`, `xhigh` |
| `qwen4:35b-a3b-dflash2-nvfp4` | `low` | `off`, `low`, `high`, `xhigh` |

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
answer in text; the agents answer that with a reminder to use the right tool, and stop after three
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

## How to use it in autocua.py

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

`AutoCua_data/` sits next to `autocua.py` when you run `python autocua.py` from the
repo (in your home folder for the packaged app, in the working directory for a
pip install).

**2. Name it in `autocua.py`:**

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

`autocua.py` is the only entry point. By default it runs `task` in the terminal;
with `ui=True` it opens the **desktop app** instead (the native window with
the chat, stages, skills and settings) and returns when that window closes.

| | `ui=False` (default) | `ui=True` |
|---|---|---|
| What runs | `task` from `autocua.py`, in the terminal | The desktop app |
| Mode / model / task | From `autocua.py` | Chosen inside the app |
| Other flags in `run_agent(...)` | Honoured | Ignored |
| Needs | An API key | An API key (Settings → API Keys works too). For the Chromium window, Electron: the first launch asks whether to download it (120 to 160 MB, once); without it the app opens in pywebview |

## Default

**`ui=False`: terminal.** Nothing opens; the agent prints its steps to the
terminal exactly as described in the parts above.

## How to turn it on in autocua.py

```python
run_agent(ui=True)          # open the desktop app instead of running a task
```

`mode`, `provider`, `model` and `task` are not needed. If they are there, the
app ignores them, along with every other flag (`speed`, `save_conversation`,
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
their output is not shown in the `autocua.py` terminal. With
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
  `autocua.py` is easy to commit by accident, and this one is also passed on the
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

## How to use it in autocua.py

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
  cable; the desktop app can use Wi-Fi ([Android](#android)).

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

---

# Part 11 — The full guide

What every agent can do, how it works, what it needs, and its limits.

- [What makes it special](#what-makes-it-special)
- [Where it works](#where-it-works)
- [The Agent screen](#the-agent-screen)
- [The AI Browser](#the-ai-browser)
- [Pick a surface](#pick-a-surface)
- [Why it holds up on real software](#why-it-holds-up-on-real-software)
- [Quick start](#quick-start)
- [How it sees a screen](#how-it-sees-a-screen)
- [How it acts on a screen](#how-it-acts-on-a-screen)
- [The agent team](#the-agent-team)
- [The browser agent](#the-browser-agent)
- [iPhone and iPad](#iphone-and-ipad)
- [Android](#android)
- [Windows, UAC and the kernel driver](#windows-uac-and-the-kernel-driver)
- [Automation testing and workflows](#automation-testing-and-workflows)
- [Running tasks in parallel](#running-tasks-in-parallel)
- [The desktop app](#the-desktop-app)
- [Memory, vault, chats and skills](#memory-vault-chats-and-skills)
- [Remote control from Telegram](#remote-control-from-telegram)
- [Providers and models](#providers-and-models)
- [Requirements and setup](#requirements-and-setup)
- [Limits and safety](#limits-and-safety)
- [Project layout](#project-layout)
- [Roadmap](#roadmap)
- [Licence, credits and citation](#licence-credits-and-citation)

## What makes it special

**Computer use, designed for people.** Most computer-use agents take over your screen while you
sit and watch. AutoCua is made to work beside you: it keeps out of your way, asks you before a
step that needs you, and stops the moment you press Stop.

**A dedicated Agent screen.** The agent gets a screen of its own, on Windows, macOS and Linux. It
opens apps, clicks and types there, while your mouse, keyboard and screen stay yours. You watch it
live in the app. [Turn it on](#the-agent-screen).

**You and the agent, on one task.** When a step needs a person, such as a sign-in, a code from
your phone or a payment, the agent asks you in the chat. Say yes and you do that step yourself,
then hand the work back with one click, and the agent carries on from there.

**Your own browser, as an app.** The AI Browser opens your own Chrome, signed in as you are, with
AutoCua in its side panel. [Set it up](#the-ai-browser).

**The highest score on WebVoyager.** 99.84% on WebVoyager, the top of the chart below, and 98.7%
on Online-Mind2Web.

**Every screen, one install.** Mac, Windows and Linux desktops, Chrome, iPhone and iPad, Android,
and a coding agent in a real terminal, all from `pip install AutoCua`.

<p align="center">
  <a href="https://github.com/ComputerUseAgent/Benchmark">
    <img alt="Web agent accuracy, top ten agents on each benchmark. WebVoyager: AutoCua 99.84% with Gemini 4 Neon (Alumnium vanilla judge on GPT-5.5), the highest. Online-Mind2Web: AutoCua 98.7% (Browser Use judge prompt)." src="assets/benchmarks/web_agent_accuracy.png">
  </a>
</p>

## Where it works

| | Windows | Linux | macOS |
|:--|:--:|:--:|:--:|
| **Computer use** on your own screen: any desktop app, with real mouse and keyboard input | ✓ | ✓ | ✓ |
| **Agent screen**: computer use on a screen of the agent's own | ✓ | ✓ | ✓ |
| **AI Browser**: your own Chrome as an app, with AutoCua in its side panel | ✓ | ✓ | ✓ |
| **Browser agent**: your own Chrome, through the AutoCua extension | ✓ | ✓ | ✓ |
| **Browser skills**: Chrome, Firefox, Edge, Brave and Opera | ✓ | ✓ | ✓ |
| **Coder**: a coding agent in a real terminal | ✓ | ✓ | ✓ |
| **iPhone and iPad**: the iOS Simulator, or your own device over USB, or Wi-Fi in the app | | | ✓ |
| **Android**: the emulator, or your own phone over USB, or Wi-Fi in the app | ✓ | ✓ | ✓ |

## The Agent screen

A screen of the agent's own. The agent opens apps, clicks and types there, while your mouse,
keyboard and screen stay yours, so you can keep working while it works. It is there on Windows,
macOS and Linux.

**Turn it on.** In the desktop app it is on from the start: with **Computer use** picked, the
strip just above the chat box says **Agent screen**. Click it to pick **Full control**, your own
screen, instead. From a script, your own screen is the default: add
`control="agent_screen"`:

```python
from AutoCua.agent_launcher import run_agent

run_agent(mode="computer use", provider="openrouter", model="gemini-3.8-flash",
          control="agent_screen", task="Open Calculator and work out 12% of 4,250.")
```

The app shows the Agent screen live and is where you answer the agent, so `ui=True` is the easy
way to use it.

**When it needs you**, it asks in the chat first, and waits for your answer.

- **A question**: answer it in the chat box.
- **A step only you can do**, such as a sign-in or a code from your phone. On Windows, say Yes
  and your own screen switches to the Agent screen: do the step with your own mouse and
  keyboard, then press the white button at the bottom to come back. On Linux it is the same, with
  the Agent screen shown in AutoCua's own window, full screen. On a Mac, that one app comes
  to your screen instead, and goes back when you press **Click when done**.

**Good to know**

- It lives as long as the app: when you close AutoCua, the apps on it close too.
- Windows: it is a second desktop. Some apps cannot open on it, such as apps from the Microsoft
  Store, and an app that allows only one copy cannot open there while it is open on your screen.
  The agent is told when that happens.
- macOS: it is a display of its own inside your session, shown on no monitor, and your pointer
  cannot go onto it. Its helper is built on the first run with Rust's `rustc`, in about two
  seconds: `setup_mac.sh` installs Rust, or get it from [rustup.rs](https://rustup.rs).
- Linux: it is a display of its own, shown on no monitor, made by Xvfb (`sudo apt install xvfb`).
  When Xvfb is missing, the app asks once in the terminal at its start and, after your yes,
  downloads it from your Linux's own packages, about 1 MB and with no password (Ubuntu and
  Debian). `python -m AutoCua.agent_screen.linux.service` asks any time. As on Windows, an app that allows only one copy, such as Chrome, cannot open there
  while it is open on your screen.

## The AI Browser

AutoCua as an app of its own, inside your own Chrome. It opens Chrome with your sign-ins and
tabs, and the AutoCua extension's side panel is the whole app: type a task there and the browser
agent does it in your browser. There is no other window and no terminal.

**Set it up once**

1. Install [Google Chrome](https://www.google.com/chrome/), if you do not have it.
2. Open the desktop app (`ui=True`) and click **AI Browser** at the bottom of the left bar. It
   adds an **AI Browser** app: to the Dock on macOS, to the Start menu and the desktop on
   Windows, and to the app menu on Linux (and to the dock on GNOME).
3. Open **AI Browser** from there. Chrome comes up with the AutoCua extension. Click its icon in
   Chrome's toolbar, or in the puzzle-piece Extensions menu, to open the chat in the side panel.

**Good to know**

- It uses the keys (`.env`) and the `AutoCua_data` folder the desktop app had when you clicked
  the button. If you move them, or change your Python, click the button again.
- If Chrome is already open without the extension, it is closed and opened again with your tabs.
- While Chrome runs with the extension, your other extensions are off until you start Chrome
  again without it.
- Closing Chrome ends the AI Browser. Opening it again while it runs brings Chrome to the front.

## Pick a surface

One string decides what the agent drives. Everything else stays the same.

```python
from AutoCua.agent_launcher import run_agent

run_agent(mode="browser", provider="openrouter", model="gemini-3.8-flash",
          task="Open wikipedia.org and summarise today's featured article.")
```

| `mode` | What it drives | Where it runs |
|---|---|---|
| `"computer use"` | The desktop. Clicks, typing, hotkeys, apps, AppleScript | macOS, Windows or Linux, auto detected |
| `"computer use, daisy chain"` | The same desktop, plus the phone sub-agents when a phone is connected: `android_agent`, and `ios_agent` on a Mac. Plain `"computer use"` lists them offline | macOS, Windows or Linux, auto detected |
| `"coder"` | A coding agent, straight into a real terminal | macOS, Windows or Linux |
| `"browser"` | Your own Chrome through the AutoCua extension; headless runs on a debugging port | Any host with Google Chrome installed |
| `"mobile use, ios"` | An iOS Simulator by default, or your paired iPhone or iPad over the cable | macOS host |
| `"mobile use, android"` | An Android emulator by default, or your Android phone over the cable | macOS, Windows or Linux host |

From a script a phone always goes over the cable. Wi-Fi is the desktop app's: see
[iPhone and iPad](#iphone-and-ipad) and [Android](#android). A phone needs `device="hardware"`;
the default, `device="simulation"`, is the simulator or the emulator.

On Linux, computer use needs a GNOME desktop (tested on Wayland), and computer use and the coder
both need a few distro packages that pip cannot install. See [Linux, from pip](#linux-from-pip).

---

## Why it holds up on real software

**No pixel guessing.** The model picks a numbered element from the operating system's
accessibility tree, and a number it was never shown is
rejected before anything moves. On macOS it can name a point of the picture too, only for what
has no number: a canvas, a map, a drawing.

**No debugging port on your desktop.** Input goes in at the operating system's own input
layer. Mouse events posted at `kCGHIDEventTap` on macOS, pywinauto's real input path on
Windows, and a kernel driver when Windows UAC blocks everything else. An ordinary
application sees the same events it would get from your hand on the mouse.

**No debugging port on your browser either.** A normal `"browser"` run drives your own Chrome
through the AutoCua extension, which Chrome loads at launch with no store install. Chrome shows
its own "AutoCua started debugging this browser" bar while the agent works, and its Cancel
button hands the browser back to you. A debugging port is opened only for headless runs, on a
browser of the agent's own. The page scanner never calls `Runtime.enable`, and the
numbered boxes are painted into the screenshot, not into your DOM.

**No context wall.** A separate compression agent watches the transcript and splices a handoff
summary into it mid-run, so a long task finishes instead of dying at the context limit. In the
app you watch the memory ring's count fall.

**No telemetry.** AutoCua sends nothing anywhere except to the model provider you chose, and
to Telegram if you connect it yourself.

---

## Quick start

```bash
pip install AutoCua
```

On Linux, install a few distro packages first: see [Linux, from pip](#linux-from-pip).

Put the four lines from [Pick a surface](#pick-a-surface) in an `autocua.py`, then:

```bash
python autocua.py
```

That is the whole API.

### What the wheel brings, and what it cannot

Three of the native pieces are fetched when you say yes to them on the terminal, and one, the
desktop app's Electron, is offered the same way; the Rust agents come prebuilt in the wheel.
WebDriverAgent and Google Chrome are never downloaded: you put them in place yourself, and
AutoCua tells you how when one is missing.
Two cannot: a Windows kernel driver, which `pip`
is structurally unable to install, and on Linux the desktop's accessibility and input bindings,
which come from your distro.

| | How it reaches you |
|---|---|
| **Browser agent** — Rust | Ships **prebuilt** in the Windows x64, Apple Silicon macOS and Linux x86_64 wheels. On any other platform pip builds it from the source distribution, which needs [Rust](https://rustup.rs) and a C compiler. |
| **WebDriverAgent** — iOS | **Never downloaded.** It lives in `AutoCua_data/WebDriverAgent`. While it is missing, iOS automation is paused, and the terminal and the app show the one command that puts it there, with the full path: `git clone --depth 1 --branch v15.1.1 https://github.com/appium/WebDriverAgent.git "<your AutoCua_data>/WebDriverAgent"`. Needs full Xcode and git. |
| **adb** — Android | **Downloaded when you say yes** on the terminal: by the setup scripts, by `python autocua.py` once before its window opens, or by `python -m AutoCua.android_connector.adb fetch` (the window itself cannot ask): Google's platform-tools, unless an `adb` is already on your PATH, from Google and pinned by size and SHA-256, never shipped in this repo. Nothing is installed on the phone. |
| **Android emulator** — Google's | **Downloaded on the first emulator run, after you accept Google's SDK terms on the terminal**: Google's emulator and the Android version it needs, about 2.5 GB, into a per-user folder. An Android Studio SDK that already has both is used instead. Needs the computer's hypervisor ([below](#android-optional)). |
| **Android agent** — Rust | Ships **prebuilt** in the same three wheels as the browser agent. On any other platform the source distribution carries its sources, and it builds on the first Android run, about a minute, once, which needs [Rust](https://rustup.rs) and a C compiler. |
| **Electron** — the desktop app's Chromium window | **Downloaded only if you say yes.** The first `ui=True` launch from a terminal asks (120 to 160 MB, once) on macOS 13+, Windows 10+ and Linux, except stock Ubuntu 23.10+ ([below](#the-desktop-app)); without it the app opens in pywebview. `python -m AutoCua.utils.electron` fetches it any time. No Node.js needed. |
| **Interception** — Windows UAC | **Not installed by pip or by the setup script.** Add it yourself if you want it, [below](#answering-uac-prompts-on-windows). |
| **AT-SPI, GTK and the desktop portal** — Linux | **Not installed by pip.** One `apt` line, once — [below](#linux-from-pip). |

### Answering UAC prompts on Windows

Windows' user-mode `SendInput` cannot deliver input to the UAC secure desktop, so an elevation
prompt can only be answered from kernel mode. That is the one thing the
[Interception](https://github.com/oblitum/Interception) driver does here.

`pip install` cannot set it up, and no packaging trick changes that: a wheel is unpacked and
never executed, pip does not run elevated, and the driver binds its input slots only when it
loads **at boot**. Without it **every mode still works** — you simply lose UAC handling, and a
task that hits an elevation prompt stops there.

AutoCua does not download or install it. To enable it, do this yourself, once, in a terminal
opened as Administrator:

1. Download the release from its author,
   [github.com/oblitum/Interception/releases](https://github.com/oblitum/Interception/releases)
   (AutoCua is tested with `v1.0.1`). Check it before running anything:
   `certutil -hashfile Interception.zip SHA256` must print the SHA-256 listed in
   [THIRD_PARTY_NOTICES.md](https://github.com/ComputerUseAgent/AutoCua/blob/main/THIRD_PARTY_NOTICES.md).
   Then unzip it.
2. From inside the unzipped folder, install it:
   `"command line installer\install-interception.exe" /install`
3. From the checkout's top folder, bind it to your **built-in keyboard and mouse only**, so
   external keyboards are never filtered:

   ```bat
   powershell -ExecutionPolicy Bypass -File AutoCua\windows\controller\tool\interception_toggle.ps1 -Action bind
   ```

   It prints one line. If that line does not say `"ok":true`, **do not reboot**: run the same
   command with `-Action unbind`, which removes every filter, and fix the cause first (most
   often a terminal not opened as Administrator). A pip install has the same script inside the
   installed `AutoCua` package.
4. Reboot. The driver binds its input slots only when it loads at boot.

> It is never bundled because it is dual-licensed **LGPL-3.0 non-commercial / paid commercial**.
> Shipping it inside the wheel would make this project its distributor to every person who runs
> `pip install`, which that licence does not allow for free. You receive it from its author.
> See [THIRD_PARTY_NOTICES.md](https://github.com/ComputerUseAgent/AutoCua/blob/main/THIRD_PARTY_NOTICES.md).

### Linux, from pip

The Linux wheel is built for x86_64 and needs a GNOME desktop (tested on Ubuntu with Wayland;
X11 is not tested yet). The agent reads and drives the desktop through AT-SPI, GTK and the XDG
RemoteDesktop portal. Those bindings come from your distro, not from pip, so install them once:

```bash
sudo apt install python3-gi python3-cairo python3-gi-cairo python3-venv gir1.2-atspi-2.0 gir1.2-gtk-3.0 \
                 gir1.2-webkit2-4.1 at-spi2-core xdg-desktop-portal xdg-desktop-portal-gnome \
                 gir1.2-gstreamer-1.0 gstreamer1.0-pipewire gstreamer1.0-plugins-base \
                 libglib2.0-bin libgtk-3-bin xdg-utils
```

On KDE, swap `xdg-desktop-portal-gnome` for `xdg-desktop-portal-kde`. Fedora, Arch and openSUSE
ship the same packages under their own names; `setup_linux.sh` in the repository lists them.

Optional, for faster recordings: also install your distro's ffmpeg. Each run's recording is then
compressed on the GPU instead of the CPU, because the ffmpeg pip brings on Linux has no GPU encoders:

```bash
sudo apt install ffmpeg            # Debian, Ubuntu
sudo pacman -S --needed ffmpeg     # Arch
```

Skip it on Fedora and openSUSE: their own ffmpeg builds leave out codecs the app needs (RPM Fusion
and Packman have full ones). Without it, recordings are still compressed, on the CPU.

Ubuntu and Debian refuse `pip install` into the system Python, so create a virtualenv first,
inside the folder that holds your `autocua.py` and `.env` so the agent finds that `.env`. Build it on
your **distro's own `python3`** (3.10 or newer; 3.15 recommended): AutoCua loads the system PyGObject from inside
the venv only for the same 3.x version, so a venv on another version stops with "cannot import gi".

```bash
cd my-agent                         # the folder with your autocua.py and .env
python3 -m venv .venv
source .venv/bin/activate
pip install AutoCua
python autocua.py                   # the autocua.py from Quick start
```

The browser and Android agents are prebuilt in the wheel, so you need no Rust or C compiler. On the first
computer-use run GNOME asks for screen-share consent: turn **Allow Remote Interaction** on
before you click **Share**, because GNOME leaves it off. Your choice is saved in `AutoCua_data/`.

### A few things worth knowing on the first run

- Add `ui=True` to open the desktop app instead of running the task in the terminal. The first
  time, it asks in the terminal whether to download Electron for its Chromium window (`y`, `n`
  for no and don't ask again, or Enter for not now); without it the same app opens in
  pywebview ([The desktop app](#the-desktop-app)).
- Put your provider key in a `.env` file next to your `autocua.py`, or paste it into Settings in the
  app, which saves it into that same `.env`.
- Model names come from **[model_list.txt](https://github.com/ComputerUseAgent/AutoCua/blob/main/model_list.txt)** and are case sensitive. A name
  that is not on the list is forwarded verbatim and comes back as a 404.
- Everything the agent keeps, chats, your own skills and browser profiles, lands in an
  `AutoCua_data/` folder created where you run Python from. Your keys stay in the `.env`
  next to it.

### From a checkout

```bash
git clone https://github.com/ComputerUseAgent/AutoCua.git
cd AutoCua

bash setup_mac.sh            # macOS
setup_windows.bat            # Windows

cp .env.example .env         # add your provider key
python autocua.py
```

`autocua.py` is the whole configuration surface: one `run_agent(...)` call. As it comes, it opens
the desktop app. For a run in the terminal, edit it in place:

```python
run_agent(
    mode="computer use",
    provider="anthropic",
    model="claude-sonnet-5.6",         # names come from model_list.txt
    task="check the version of macOS.",
)
```

Every optional flag goes straight into that call (`ui=True`, `speed="fast"`, …). All of them,
`ui`, `save_conversation`, `speed`, `external_terminal`, `headless`, `browser_port`,
`browser_profile`, `extra_tasks`, `devices`, `device`, `ios_version`, `android_version`, `sim_device`,
`app_build`, `api_key` and `os`, are documented in
Parts 1 to 10 above.

---

## How it sees a screen

Every step the agent gets an element tree and a matching annotated image, then reasons over
both.

### macOS

1. **Find the real front window.** Window z-order comes from `CGWindowListCopyWindowInfo`, and
   the tree is walked per process from `AXUIElementCreateApplication`. The front app, any
   dialog owner, the Dock, Finder's desktop and menu-bar status-item owners are each walked
   separately, so a sheet on top of a window does not hide what owns it.
2. **Wake the app up.** `AXEnhancedUserInterface` is set when it is not already on, so apps
   publish their full tree, then the scanner waits 0.3 s for it to settle.
3. **Drop what cannot be clicked.** Every element is re-tested against the real window stack
   with a 20x20 grid of sample points. Anything under 1 percent visible is thrown away, so the
   model is never handed a number that sits behind another window.
4. **Draw the numbers.** The capture is downscaled first to fit inside 720p (1280 x 720,
   aspect kept, never upscaled), then 9 px magenta labels with a 1 px black rim are stamped on
   from cached tiles, each inside its box at the top left, and the frame is encoded as a
   **4:4:4 JPEG at quality 85**. That chroma choice is deliberate. Default subsampling smears
   thin magenta digits into mush, and this is a tenth of PNG's bytes.

### Windows

The same contract, built out of what Windows offers.

One UI Automation cached round trip pulls 18 properties for the whole subtree, then three
threads run in parallel: a taskbar walk, a Win32 backend scan and a raw UIA scan of the Start
menu. The results are merged and deduped at 5 px. Chromium browsers are
launched with `--force-renderer-accessibility` so they publish their full tree, and page loads
are gated by polling the toolbar reload button until it stops saying "Stop".

Clicks aim at the pixel centroid of the element's own content rather than the middle of its
box, so a wide button with a label on the left still gets hit where the label is.

### Both platforms

A step that only digests a tool result, the turn after a `web` lookup or after the coder agent
reports back, deliberately skips the scan entirely. No screenshot, no tree, just the payload
and an instruction to pull the findings into the scratchpad. Scanning a screen that nobody
looked at costs tokens and buys nothing.

---

## How it acts on a screen

Nothing in the desktop input path opens a debugging port, sets an automation flag or injects
JavaScript. Input goes in at the operating system's own input layer, so an ordinary
application sees the same events it would get from your hand on the mouse.

### macOS

Mouse events are posted at `kCGHIDEventTap`, the same tap a physical mouse feeds, from a
private event source, after a genuine cursor warp with `CGWarpMouseCursorPosition`.

- A partially visible element tries the accessibility `AXPress` action first, then falls back
  to a synthetic click. A fully hidden element is refused with "scroll first" instead of being
  clicked blind.
- Multi-line text is put on the clipboard and pasted, then the previous clipboard is restored,
  because code editors auto-indent typed newlines and corrupt the text.
- Drags are 20 interpolated move events at 15 ms, not a teleport.
- `applescript` is a first-class tool, not a bash escape hatch. The model supplies a complete
  `tell application` block and the runtime handles launching, foregrounding and a 30 second cap.

Typing and hotkeys go through pyautogui and pynput rather than the private event source, so
they are ordinary synthetic input.

### Windows

Element clicks use `pywinauto.click_input()`, which is a real `SendInput`. When that fails
because User Interface Privilege Isolation blocked it, the click is retried through the
**Interception kernel-mode driver**. Typing switches to the driver when the front application
is Windows Security. See [Windows, UAC and the kernel driver](#windows-uac-and-the-kernel-driver).

### A watcher for permission dialogs

macOS asks for consent the first time an app does something new, and a modal dialog will
deadlock a run. AutoCua fingerprints those dialogs **structurally**, any window or sheet
carrying a "Don't Allow" or "Deny" button, and clicks the affirmative. It runs on a one second
loop around every AppleScript call and every shell command, and if a dialog is present but
cannot be clicked, the command fails after 8 seconds with a permission-specific error instead
of hanging forever.

### Browser windows on the desktop

When a browser is in front, the agent gets browser rules injected into its prompt and the
runtime changes behaviour:

- It **reuses the browser you already have open**, with your profile, cookies and sessions. The
  rules are emphatic that launching a second instance lands in a signed-out profile.
- macOS waits for a real `AXWebArea` before scanning, with a 1.5 second grace period and a 15
  second load budget. No web area means it is not a web window, so scan it as it is. Firefox
  publishes no load property, so it falls through to a children-ready check.
- Known destinations are opened in one command with the query already in the URL, rather than
  opening a site to click its search box.

### Tools the desktop agent has

| | macOS | Windows |
|---|---|---|
| Click | `left_click` (1, 2 or 3 clicks), `right_click` | same |
| Type | `input`, `typewrite` | same |
| Navigate | `scroll`, `hotkey`, `screenshot`, `drag_drop` | `scroll`, `hotkey`, `screenshot` |
| No element there | `ground_click` (a point of the screenshot, left or right, 1, 2 or 3 clicks), `ground_drag` (hold at one point, release at another) | same |
| System | `open_app`, `shell` (zsh), `applescript` | `open_app`, `shell` (PowerShell) |
| Delegate | `sub_agent` (coder_agent, browser_agent, ios_agent, android_agent), `agent_wait`, `web` | `sub_agent` (coder_agent, browser_agent, android_agent), `agent_wait`, `web` |
| State | `todo_list`, `update_todo`, `scratchpad`, `wait`, `done` | same |

19 tools on macOS, 17 on Windows. The names are a frozen allow-list. Anything else the model
invents comes back as an error result and is never executed.

---

## The agent team

Behind one task sits a hierarchy of agents, each in its own process.

**The parent agent** owns the screen and decides what a task needs. When it needs real code
work it delegates and can carry on, or block until the result comes back.

**The coder agent** has 17 tools: two notes tools, `insight` and `next_goal`, then `shell`,
`read`, `grep`, `glob`, `write`, `replace`, `web`, `planning_mode`, `plan`, `todo_list`,
`update_todo`, `wait`, `scratchpad`, `subagent` and `exit`. Its operating procedure is EXPLORE,
PLAN, EXECUTE, VERIFY, and it is written into the prompt with teeth:

- Exploration is delegated by rule. Workflow subagents explore, and the coder is told to "build
  first-time understanding from the reports, not from reading the codebase yourself."
- The plan is a structured Markdown document with real `path:line` anchors, not a restatement
  of the request.
- Every change with logic in it needs a throwaway test under `./.AutoCua_verify/` that is
  actually run, whose output is recorded, and which is deleted before exit.
- `replace` verifies the old block before writing and re-verifies after, so a stale line number
  fails with "mismatch at line X" instead of corrupting your file.

**Subagents** are read-only helpers with eight tools (`insight`, `next_goal`, `shell`, `read`,
`grep`, `glob`, `scratchpad`, `exit`) and no recursion. Each runs in one of two modes: `workflow`
maps the code (which file holds what at which lines, the callers, the dependencies) and `critic`
judges an edit and tries to prove it wrong. The restriction on tool *names* is structural: the
eight names are the allow-list a subagent's calls are checked against, so a hallucinated `write`
comes back as an error result and never runs. Several subagents fire from one coder step, run in
parallel, and the loop blocks until all of them report back with findings anchored to exact
`path:line`. A subagent that fails still returns its partial scratchpad, and one that crashes
comes back as an error with its last stderr lines, so the parent never hangs. To be precise
about the boundary: the tool *names* are enforced, and the "read-only commands only" rule on its
`shell` tool is held by the prompt.

Subagents exist to keep the coder's context small. Every tool result is budgeted too: 200 lines
or 15,000 characters, with `shell` keeping a 50-line tail, `read` capped at 2,000 lines and
`grep` at 8 MB, so one wide search or noisy build log can never blow up the conversation.

Run either directly. They start in their own workspace, so point them at an absolute path when
the work is in an existing project:

```bash
python -m AutoCua.coder          --task "refactor the auth module in /Users/me/projects/api" --provider anthropic --model claude-sonnet-5.6
python -m AutoCua.coder.subagent --task "where is _validate_token defined in /Users/me/projects/api and who calls it?" --provider anthropic --model claude-sonnet-5.6 --mode workflow --result /tmp/scout.json
```

---

## The browser agent

The `"browser"` mode is a different program from the rest of the framework. The whole browser agent,
the agent loop, the page scanner and the controller, is **one Rust crate** compiled into a
single Python extension module and imported like any other. Its LLM calls go through the
same Python providers every other mode uses, in `AutoCua/llm_provider/`.

A checkout builds it on first import with `cargo build --release` and rebuilds only when a
`.rs` file actually changed. The pip wheel ships it already compiled. One binary covers every
CPython from 3.10 up.

**Two ways into Chrome.** Every run with a window goes through the **AutoCua extension**, a
parallel run included: Chrome is started with the flags that load it, or taken as it is when it
is already running with it, and the agents drive your own browser, logged in as you are, with
no debugging port open; each agent is on a line of its own to the extension. A headless run
uses the **DevTools Protocol** on a Chrome of the agent's own. Every tool works the same way in
both. Chrome is never downloaded: when it is missing, the terminal says so at each browser run, the
app shows a popup when it starts, and you install it from [google.com/chrome](https://www.google.com/chrome/).

### Raw CDP, hand written

No Playwright, no Selenium, no Puppeteer, no chromedriver. None of them appear anywhere in the
repository. In the debugging-port mode there is **one WebSocket** to Chrome plus hand-written
HTTP for tab management, one session per tab and a child session per cross-origin iframe,
attached in flatten mode up to six levels deep. In extension mode the same scanner runs as a
content script of the extension, in an isolated world the page cannot see, and the tools send
their input through `chrome.debugger` as the same trusted CDP events.

The property that matters:

> **The debugging-port scanner runs no JavaScript in the page, and `Runtime.enable` is never
> called in either mode.**

In the debugging-port mode the page model is two CDP calls per frame, `DOMSnapshot.captureSnapshot`
plus `Accessibility.getFullAXTree`; in extension mode it is one injection into every frame of
the tab, cross-origin frames included, reading the same facts from the DOM. Clicks and keystrokes go through CDP's trusted input path with a
rising click count. Even the numbered boxes the model sees are painted **into the JPEG** in
Rust with a hand-rolled 3x5 bitmap font, never into the DOM.

Two honest exceptions, both deliberate:

- `run_script` and `scrape` are the two doors for JavaScript in the page, and they are split by
  what they are for: `run_script` runs what the model wrote, to DO something the ordinary tools
  cannot reach; `scrape` runs a reader we wrote, which takes no selectors from the model and only
  reads. Both are raced against a 10 second in-page timer and serialised in page, `run_script` is
  parse-probed with `new Function` and capped at 30,000 characters, and both are screened by the
  same `guardrails_check.rs`: web pages only, theft and cross-site sends refused before anything
  runs, credential-shaped values taken out of the result. Both descriptions tell the model to use
  them sparingly, because automation blockers can notice them.
- A `scrape` reads the screen the page is on plus the next two below it: three viewports at
  most, whole records only, in one chunk of about 8k tokens. The reader finds the page's records
  itself, by shape and never by site: the block in the page's main content (a sidebar or a menu
  only when nothing else repeats), a custom element that repeats and carries its data in
  attributes, or the repeated block on plain HTML, with nesting or indentation read as thread
  depth; it falls back to the text in reading order on a page without records, so an article or
  a table reads too. A thread comes back as the post, then its comments with each reply nested
  under the comment it answers; a list as its items with title, url, score, counts, price,
  phone or address where the page shows them. After the call the agent is in **scraping mode**
  until it calls `exit_scrape_mode`: no scan, one clean picture per screen read, and a schema of
  six tools: `index` (what the agent keeps from the chunk: a one-line title, what is still pending,
  and the value as JSON in a shape of its own), `more` (the next three screens, scrolled to from
  where the last read ended; nothing is read twice), `exit_scrape_mode`, `scratchpad`,
  `update_todo` and `skills`. Every index is stored as JSON under
  `AutoCua_data/scrapes/<run>/<n>.json` with its number and the time. On exit the mode's steps
  leave the history and the scrape result becomes one line per index; `<scraped_index>` lists
  them on every step, and `index_read` brings an index back in full. The rules the model follows
  are in `AutoCua/default_skills/browser/skills/scraping.md`.
- The "agent is driving" overlay, an edge glow and the agent's own cursor, is injected into the
  page (its main world in the debugging-port mode, the extension's own world in extension
  mode), which makes it detectable by a page that looks for it. That is a product trade-off in
  favour of you being able to see what the agent is doing.

### The page model

- **Settling counts in-flight requests** rather than sleeping. 150 ms of quiet, capped at 3
  seconds.
- **Occlusion** by paint order demotes elements behind cookie banners and modals.
- **Noise filtering** collapses the wrappers and SVGs inside a button that would otherwise
  stack four boxes on the same pixels.
- `[1]` is always the page itself. Numbering follows document order and stops at 300 elements.
- **Per-host overrides** are shipped, for example YouTube turns off pointer-cursor detection
  and caps at 200 elements.
- Modal dialogs are shown to the model as a step of their own, with their text, for it to
  answer. A tab whose page froze for 5 seconds or crashed is closed and its page opened again in
  its place. The Chrome Web Store is off limits: the tools refuse to open it or act on it.
  Navigation failures, end of history and stale ids all come back as recoverable tool errors
  rather than silent successes.

### Staying logged in

A run with a window is in **your own Chrome**, so the agent is logged in wherever you are.
Headless runs use a **persistent profile keyed by name**, so cookies, localStorage and logins
survive between runs there too. As the source puts it, arriving already logged in
matters far more than any fingerprint tuning, because a login wall is where a browser agent usually
stops.

**18 tools:** `new_tab`, `switch_tab`, `close_tab`, `update_tab`, `navigate_tab`, `click`,
`hold_click`, `input`, `keyboard`, `run_script`, `scroll`, `wait`, `scratchpad`, `todo_list`,
`update_todo`, `skills`, `index_read`, `done`, plus `dialog` on a step a popup holds. Scraping
mode sends exactly six: `index`, `more`, `exit_scrape_mode`, `scratchpad`, `update_todo`,
`skills`. A parallel agent pinned to one tab gets 15, with the three tab-lifecycle tools removed
from its registry and refused at the router as a backstop.

---

## iPhone and iPad

The same loop that drives your Mac drives a phone. Read the accessibility tree, annotate a
screenshot, tap, swipe and type through
**[WebDriverAgent](https://github.com/appium/WebDriverAgent)**. The model is never told which
target it is on, because both paths end at the same endpoints.

| | `device="simulation"` (default) | `device="hardware"` |
|---|---|---|
| Runs on | An iOS Simulator on your Mac | Your paired iPhone or iPad |
| Driven by | `xcrun simctl` plus one **unsigned** `xcodebuild test` | pymobiledevice3, USB forward plus XCUITest launch |
| Needs | Full Xcode. **No Apple ID, no signing, no pairing** | One-time pairing and Team ID signing |
| iOS version | `ios_version="26.5"`, or the newest your Xcode can build for | Whatever the device runs |
| Your own app build | `app_build="MyApp-Simulator.ipa"`, installed before the task starts | Not supported, the run stops with an error |
| Best for | Everyday runs, testing, pinning a specific iOS version | Real apps with your logins, camera, cellular |

```python
run_agent(
    mode="mobile use, ios",
    provider="anthropic", model="claude-sonnet-5.6",
    device="simulation",        # or "hardware"
    ios_version=None,           # e.g. "26.5"; None picks the newest usable runtime
    sim_device="iphone",        # "iphone", "ipad", or an exact simulator name
    app_build=None,             # simulation only: a .ipa/.app in AutoCua_data/app_build/
    task="Open Settings, turn on Dark Mode, and confirm it on the home screen.",
)
```

AutoCua boots the simulator, starts WebDriverAgent, runs the task, then shuts everything down
when the agent finishes, whether it succeeded, errored or you pressed Ctrl+C. The first run
compiles WebDriverAgent once. After that it starts in well under a minute.

**Testing your own app.** `app_build` works with `device="simulation"` only. Put a simulator
build (`.ipa` or `.app`) in `AutoCua_data/app_build/` and pass its file name. It is installed
the moment the simulator has booted, at the same time as WebDriverAgent starts, and the agent
only begins once both are done. No app, no run: a missing file, a failed install or
`device="hardware"` stops the run with a clear error before the agent starts. Details in
Part 6.

**Three details worth knowing.**

What `simctl` can boot is not the same as what `xcodebuild` can build for. Simulator runtimes
are system wide and outlive Xcode upgrades, so AutoCua probes `xcodebuild -showdestinations`
up front and filters to what is actually usable, instead of dying minutes into a run. If a
parallel run needs one more device than you have, it creates one.

The element scan asks WebDriverAgent to skip its `visible` and `accessible` attributes, which
it computes by hit-testing every element. On a 364-element home screen that takes the request
from **3.60 s to 0.39 s**, about 82 percent of the time. Visibility is recomputed from the
element's centre, which is the exact point the tap will land.

There is a **`video_player`** tool because DRM players black out screenshots. When vision goes
dark it drives play, pause, close and streaming checks from the accessibility tree, and proves
"streaming" by watching the progress label advance across a four second window.

**Over Wi-Fi, in the app.** Mobile use and Computer use have a **Wireless / Wired** toggle. Wired,
the default, is the cable, as in the table; Wireless you pick on purpose. It needs nothing beyond the pairing: Xcode
already reaches a paired iPhone on the same Wi-Fi, so it builds and starts WebDriverAgent there,
with the same `xcodebuild` run Settings makes, which also signs it again when a free profile has
expired. The app then talks to it at the phone's Wi-Fi address. pymobiledevice3, the cable's
transport, would need root or an extra setting on the phone for Wi-Fi. A start takes about 15 to 35 s,
against about 5 s over the cable. With several paired iPhones on the Wi-Fi it takes an unlocked
one first, the newest of those, and says so at once when they are all locked. In Computer use,
Daisy chain, the same toggle says over what `ios_agent` looks for the iPhone at the start of each
request: the cable only on Wired, the Wi-Fi only on Wireless; This PC looks for no phone. A run from
a script (`run_agent` with `"computer use, daisy chain"`) always uses the cable.

**15 tools:** `open_app`, `click`, `ground_click`, `ground_scroll`, `input`, `scroll`, `wait`,
`shell`, `web`, `vault`, `video_player`, `todo_list`, `update_todo`, `scratchpad`, `done`.
`ground_click` taps and `ground_scroll` swipes from a raw point of the screenshot (x and y on a
0 to 1000 scale), for a target that has no number.

---

## Android

The same loop drives an Android emulator, or a real Android phone, plugged in by USB or, from the
app, over Wi-Fi once you connected it in Settings. Nothing is installed on the phone. While AutoCua uses it, one helper
runs there, in a single `app_process` started over adb. It is AutoCua's own `Helper.java`: it
reads the accessibility tree through UiAutomation and keeps that connection open, so there is
none of `uiautomator dump`'s one-second wait for a still screen, and it takes each screenshot
through the same connection, compressed to JPEG on the phone, so a few hundred KB cross the
cable instead of 10 MB of pixels. The model gets the iPhone's view, the same numbered elements and
annotated screenshot, and taps, swipes and keys go through Android's own `input` tool.

| | `device="simulation"` (default) | `device="hardware"` |
|---|---|---|
| Runs on | Google's Android emulator on your computer | Your Android phone |
| Driven by | The emulator, on a virtual device AutoCua writes itself: no Java, no Android Studio | adb, over USB or, from the app, Wi-Fi (below) |
| Needs | The computer's hypervisor: built into macOS, Windows Hypervisor Platform on Windows, KVM on Linux | USB debugging on, and **Allow** tapped |
| Android version | `android_version="16"`, from 11 to 17, or the newest one already here | Whatever the phone runs |
| Phone or tablet | `sim_device="phone"` (default) or `"tablet"` | Whatever it is |
| Your own app build | `app_build="MyApp.apk"`, installed before the task starts | Not supported, the run stops with an error |
| Best for | Testing your app, any Android version, parallel tasks | Your own apps and logins, Play Store, camera, cellular |

```python
run_agent(
    mode="mobile use, android",
    provider="anthropic", model="claude-sonnet-5.6",
    device="simulation",        # or "hardware" for your phone
    android_version=None,       # e.g. "15"; None picks the newest one already here
    sim_device="phone",         # "phone" or "tablet"
    app_build=None,             # simulation only: an .apk in AutoCua_data/app_build/
    task="Open Settings and tell me the Android version.",
)
```

**The emulator.** Every run is a fresh phone: Google's apps, your `.apk` if you gave one, and
nothing from the last run, the way a tester wants it. The first run of an Android version does
its one first boot (15 to 30 s on Apple Silicon) and saves that moment; every run after starts a
read-only copy from it in about 5 s (12 s when several start at once) and stops in a second. The emulator (about 420 MB) and the
Android it needs (1.2 to 2.1 GB, 4 to 6 GB unpacked) are Google's, fetched from Google's SDK
repository the first time they are needed, pinned by size and SHA-1, into a per-user folder:
`~/Library/Caches/AutoCua/android-sdk`, `%LOCALAPPDATA%\AutoCua\android-sdk` or
`~/.cache/AutoCua/android-sdk`. Before that first download AutoCua asks you once, on the terminal,
to accept Google's Android SDK terms, as Android Studio does; nothing of Google's is in this
repository or the wheel. `python -m AutoCua.android_connector.emulator` does all of that ahead of
time, with a check of what the computer has. An Android Studio SDK that already has the emulator
and the image is used as it is. The images are Google APIs ones: Google's apps, no Play Store.
Android 10 is not offered yet (not tried with the helper's screenshots). The emulator draws no
window of its own: the run shows its screen in AutoCua's own window, the one iOS Simulator runs
use, one device in the middle or several side by side. Details in Part 10.

**A real phone** goes over USB or, from the app, over Wi-Fi:

| | USB | Wi-Fi |
|---|---|---|
| Needs | USB debugging on, and **Allow** tapped with "Always allow from this computer" ticked | The phone connected once over USB in Settings, Connect Device, Android. Then Android 11 or newer, **Wireless debugging** on, and the same Wi-Fi as your computer. No pairing code: the phone takes the key it already trusts from USB |
| Which phone | The one plugged in, or the one Settings connected | **Only phones you connected in the app's Settings**, found by their USB serial in the name they announce on the network |
| Where | Everywhere, a script included | The desktop app only, when you pick Wireless on the Wireless / Wired toggle, in Mobile use or in Computer use's Daisy chain (there for `android_agent`) |
| Best for | Everything | A phone on your desk |

With `device="hardware"` a script uses USB only. With several phones plugged in it takes the newest
one you connected in Settings, or `AutoCua_ANDROID_SERIAL` names the one to use; an emulator is
never taken for a phone. `devices={...}` runs one task on each of several phones at once (see
[Running tasks in parallel](#running-tasks-in-parallel)). In the app, Mobile use
follows its Wireless / Wired toggle: Wired, the default, is USB only, and Wireless, picked on
purpose, reaches the phone over Wi-Fi only, also with its cable in. Over Wi-Fi the phone must report the serial it
was saved with once it connects, or it is dropped again. Android is tested on a Mac host with
Android 10 and Android 16 phones so far, and the emulator with Android 11 to 17 on an Apple Silicon Mac.

**Four details worth knowing.**

Screens an app marks secure (banking apps, some password screens, Chrome's incognito tabs) come
out black in the screenshot; the tree still lists their elements.

Android's "visible to user" ignores views drawn on top, so the scanner hit-tests each element
against the tappable ones drawn over it, from the tree's drawing order. Keys hidden under a
calculator's number pad are listed without a number, with the element that covers them, so they
cannot be tapped by mistake.

Wireless debugging turns itself off when the phone changes Wi-Fi or access point, and often
after a restart, and its port changes every time. Turn it on again, or plug the phone in and pick
Wired. On a
Mac, the app that starts adb needs **Local Network** access, under Privacy and Security; without
it a Wi-Fi connect fails with "No route to host", and AutoCua says where to allow it.

Typing goes through `input text`, which takes ASCII only for now. The vault fills any text,
through the helper.

**16 tools:** `open_app`, `click`, `ground_click`, `ground_scroll`, `input`, `scroll`, `back`,
`wait`, `shell`, `web`, `vault`, `video_player`, `todo_list`, `update_todo`, `scratchpad`, `done`.
`back` is the system Back button; `ground_click` and `ground_scroll` work on a raw point of the
screenshot, as on the iPhone. `video_player` tells streaming from paused by watching the picture move.
Unlike the iPhone's, it does not work on a DRM player, which is black in the phone's screenshots.

In computer use, the main agent can hand phone work to an **android_agent** sub-agent, on macOS,
Windows and Linux, the way it hands iPhone work to `ios_agent` on a Mac. That is Computer use,
**Daisy chain** in the app, or `"computer use, daisy chain"` from a script; This PC (plain
`"computer use"`) lists the phone sub-agents offline. It shows up once adb is
on the computer: after one Android run or the Settings check, or with an `adb` on your PATH. From
a script it uses the cable, never Wi-Fi; in the app it looks for the phone over what the Wireless /
Wired toggle says at the start of each request: the cable only on Wired, the default, or the Wi-Fi
only on Wireless, a phone connected once in Settings with Wireless debugging on. In the app, Settings,
Connect Device, Android checks a phone once and remembers it, and **Mobile use, Android** in the
chat box starts it for the run.

---

## Windows, UAC and the kernel driver

Windows UAC runs on a **separate secure desktop**. User-mode `SendInput` cannot reach it and
screen capture fails there too. Most automation tools simply hang at an elevation prompt.

AutoCua turns that failure into the detector, then answers from kernel space.

1. **Detect.** The full-screen grab fails, so the scanner reports that UAC is up.
2. **Ask the model.** That step ships with **no screenshot and no element tree**. Just a
   one-shot prompt: *"A Windows UAC prompt is blocking the screen. Based on your previous
   actions, do you want to allow this?"* The agent answers `alt+y` or `alt+n`. **Elevation is
   never automatic.** It is a decision the model has to make in context.
3. **Inject.** Those two combinations are intercepted and sent as raw scancodes through the
   **Interception** kernel-mode input filter driver, which the secure desktop does accept.

The driver is also the fallback whenever User Interface Privilege Isolation blocks ordinary
input, for example when driving Windows Security.

**How it is installed.** You install it yourself, from its author
([steps](#answering-uac-prompts-on-windows)). AutoCua never downloads it, and
`setup_windows.bat` only reminds you that it exists. The bind step puts the driver on the
**built-in** keyboard and mouse only, at the device level. That detail matters. The driver has
ten keyboard slots that are never freed, so the installer's own class-wide binding burns one on
every wireless-keyboard reconnect and eventually leaves keyboards dead until reboot.
Device-level binding takes exactly one slot at boot and never filters another keyboard.

Without the driver everything still works except three things: answering a UAC prompt, a click
that User Interface Privilege Isolation blocked, and typing into Windows Security.

> **Licensing.** Interception is dual licensed. LGPL v3.0 for non-commercial use, and
> **commercial use requires a separate paid licence from its author**. AutoCua's MIT licence
> does not and cannot grant it. See [THIRD_PARTY_NOTICES.md](https://github.com/ComputerUseAgent/AutoCua/blob/main/THIRD_PARTY_NOTICES.md).

**macOS has no UAC** and AutoCua does not elevate on it. The analogue is TCC, handled entirely
in user space by the permission wizard and the consent-dialog watcher. There is no `sudo`
anywhere in the agent paths.

---

## Automation testing and workflows

A task here is a sentence, not a selector. Nothing in it names an XPath, a CSS class or a
coordinate, so the redesign that breaks a selector-based suite does not break the task. The
agent finds the button again because it reads the screen the way a person does.

**What that buys you.**

| Need | How AutoCua covers it |
|---|---|
| End-to-end across surfaces | One harness covers a desktop app, a website, an iPhone and an Android phone. Change one string to move between them |
| A device or browser matrix | `extra_tasks=[...]` runs N tasks at once. One Chrome with a tab each, or one simulator or emulator each |
| Unattended runs | `headless=True` for Chrome. Desktop, iOS and Android emulator runs still need a logged-in graphical session |
| An audit trail | `save_conversation=True` writes exactly what the model saw and answered at every step |
| A result you can branch on | `run_agent` returns a status dict, and every parallel child writes its own `result.json` |
| Credentials in a test | On the web, iOS and Android the vault fills the secret. The value never enters the model's context |
| Site or app specific rules | Skills are Markdown files loaded only when that site or app is in front |
| Long flows | Memory compression keeps a long checkout or onboarding flow inside the context window |

**A smoke test you can run today.**

```python
from AutoCua.agent_launcher import run_agent

result = run_agent(
    mode="browser", provider="anthropic", model="claude-sonnet-5.6", headless=True,
    save_conversation=True,
    task="""
    Go to staging.example.com, sign in as demo@example.com, add any item to the basket,
    go to checkout and stop at the payment step. Report the basket total and whether the
    payment form rendered. Do not submit a payment.
    """,
)

assert result["status"] == "success", result["message"]
```

`run_agent` returns `{"status", "message"}`, where status is `success` when the agent called
`done`, `error` when the loop died, and `incomplete` when it was stopped or ran out of steps.
That is the hook you branch on.

**What you get back to read afterwards.** With `save_conversation=True`, `conversation/`
holds the exact payload sent to the model at every step and `raw_reasoning/` holds its raw
reply, so a failed run is readable rather than guessed at. A parallel run additionally writes
`result.json` per child and exits 0 when it returned, 1 on a crash and 130 on Ctrl+C.

> A run with `save_conversation=True` clears those folders when it starts, and a run without
> it leaves them alone. Copy out anything you need to keep before you run with the flag again.

One design decision matters more than any of this for reliability: the agent is told that a
tool result reports that a tool ran, never that the screen changed. Every step judges the
previous step's expected outcome against the new screenshot before it does anything else.

**A cross-surface matrix in one call.**

```python
run_agent(
    mode="browser", provider="openrouter", model="gemini-3.8-flash", headless=True,
    task="Sign up for a new account on staging.example.com and confirm the welcome screen.",
    extra_tasks=[
        "Reset the password for demo@example.com and confirm the email prompt appears.",
        "Open the pricing page and check every plan card shows a price and a CTA button.",
    ],
)
```

Each task gets its own tab, its own agent and its own working directory under
`./parallel/task_N/`, with a `result.json` holding `status` and `message`. Live output is
prefixed per task, and one Ctrl+C stops all of them.

**Everyday workflow automation** is the same machinery pointed at your own machine:

```python
task = "Open Numbers, put last month's totals from ~/Downloads/report.csv into a new sheet, chart them, and save it to the Desktop as monthly.numbers"
task = "Go through my Gmail inbox, find every invoice from this month, and save the PDFs into ~/Documents/Invoices"
task = "Check the three competitor pricing pages in my bookmarks and tell me what changed since the notes in ~/Desktop/pricing.md"
```

### Be honest about what this is

AutoCua is a language model driving real software. Two runs of the same task can take
different routes. It is a strong fit for exploratory testing, smoke flows, repetitive
back-office work and anything where writing selectors costs more than the test is worth. It is
not a replacement for a deterministic unit or integration suite, and it has no assertion
framework of its own. Use it where a human tester would otherwise be clicking.

---

## Running tasks in parallel

Pass `extra_tasks` and every task, including the first, runs at the same time in its own child
process.

```python
run_agent(
    mode="browser", provider="anthropic", model="claude-sonnet-5.6", headless=True,
    task="find the cheapest flight to Tokyo next month",
    extra_tasks=[
        "summarise today's top Hacker News thread",
        "check my GitHub notifications",
    ],
)
```

| | `"browser"` | `"mobile use, ios"` with `device="simulation"` | `"mobile use, android"` with `device="simulation"` |
|---|---|---|---|
| Each task gets | Its own agent pinned to **its own tab** | Its own **simulator** and its own WebDriverAgent port | Its own **copy of the emulator**, read-only |
| Shared | Your own Chrome, through the extension (headless: one browser of the agent's own on a debugging port); its front tab shows a cover page while the agents work in tabs behind it | Nothing. A phone screen cannot be split | The saved first boot, which every copy starts from and none changes |
| Isolation | A 13-tool single-tab registry. It cannot touch another agent's tab | Own port (8100, 8101, ...), own scratchpad, own build directory | Own emulator (`emulator-5554`, `emulator-5556`, ...), own scratchpad |
| Ceiling | Tabs and RAM | Simulators, and it creates one when it needs another | 16 emulators, and RAM: 2 to 4 GB each |

Backgrounded tabs are told they are still focused, so pages that gate on focus keep behaving
while another agent is in front. Output is prefixed per task, one Ctrl+C stops everything, and
results land in `./parallel/task_N/`. On iOS every simulator the run booted is shut down at the
end, whether it succeeded, failed or was interrupted, and on Android every emulator copy. With
`app_build`, every simulator or emulator installs your app at the same time, each as soon as it
has booted. Emulator copies show side by side in the same window as the iOS simulators do.

**Several real phones and tablets.** With `device="hardware"`, name each device connected in
Settings with its task in `devices`, and they all run at once, one agent per device: iPhones and
iPads each on their own WebDriverAgent port, Android phones (with `mode="mobile use, android"`)
each pinned by their serial. An Android phone is saved under its model, so name two of one
model by their serials. Every device must be plugged in by cable, and each one's results land
in a folder named after it, with spaces and signs made `_` (`./parallel/My_iPhone/`).

```python
run_agent(
    mode="mobile use, ios", provider="anthropic", model="claude-sonnet-5.6", device="hardware",
    devices={"My iPhone": "open Settings and read the iOS version",
             "Work iPad": "open Notes and write a note saying hello"},
)
```

> `./parallel/` is deleted and recreated on every parallel run. Copy out anything you want to
> keep.

Parallel mode is for `run_agent`. The desktop app runs one agent at a time.

---

## The desktop app

`ui=True` opens a native window, 1140 by 700, on a Flask server at AutoCua's own port
(27321, or a free one for that run when another program holds it). The window is Chromium,
through Electron, the same on every OS. Electron is not in the wheel, and nothing is
downloaded without asking: on macOS 13 or newer, Windows 10 or newer, and 64-bit Linux, the
first launch from a terminal asks whether to fetch it, and
says how big it is and where it goes (a 120 to 160 MB download from Electron's own GitHub
releases, the same zip `npm install electron` fetches, checked against a pinned SHA-256, and
300 to 390 MB on disk). `y` puts it in a per-user cache (`~/Library/Caches/AutoCua/electron`,
`%LOCALAPPDATA%\AutoCua\electron`, `~/.cache/AutoCua/electron`); no Node.js is needed. `n` is
remembered and the question is not asked again; Enter, Ctrl+C, or no answer within two minutes
means not now. With no terminal (an IDE's run button) or a hidden one, nothing is asked. `python -m AutoCua.utils.electron` fetches it any time (`--force`
fetches it again). When GitHub's release link fails (it can answer 504 for minutes at a time),
the same zip comes through GitHub's API instead. Deleting the cache folder removes it. `ELECTRON_MIRROR` and
`ELECTRON_CUSTOM_DIR` fetch from a mirror, as they do for npm, and the question names it. A
checkout that ran `npm install` in `AutoCua/desktop` (Node.js 22.12 or newer) uses that copy and
is never asked.

Without Electron, or with `AUTOCUA_UI=webview`, the app opens in
[pywebview](https://pywebview.flowrl.com/), with the OS title bar tinted to match the page so
the whole surface reads as one. So does an Electron that cannot run here (macOS older than 13)
or that fails before the app is up (a missing system library, a policy that blocks it). While
the Chromium window is open, a second launch just brings it to the front.

On Linux, Chromium's sandbox needs a user namespace it can use, or its setuid helper,
`chrome-sandbox` next to the executable, owned by root. Ubuntu 24.04 and newer (23.10 as an
opt-in) take every capability away in the user namespaces of a program with no AppArmor
profile (`kernel.apparmor_restrict_unprivileged_userns=1`), and a download made as you cannot
make the helper root's, so there the Chromium window starts without the sandbox
(`--no-sandbox`, for this window only) and the launch says so. The pywebview window has no
sandbox there either: WebKitGTK's is off in it. To turn the sandbox on, make the helper
root's, as Chrome's and Cursor's packages do, with the two commands the launch prints:

```
sudo chown root:root ~/.cache/AutoCua/electron/v<version>-linux-<arch>/chrome-sandbox
sudo chmod 4755 ~/.cache/AutoCua/electron/v<version>-linux-<arch>/chrome-sandbox
```

An update that brings a new Electron needs them again. An AppArmor profile that allows user
namespaces for this Electron is not the way: it runs any app folder it is given, so the
profile would let every program on the machine around Ubuntu's restriction, and everything
the agent runs would inherit it.

```
+--------------+----------------------------------------------+
|  AutoCua     |  live agent screenshot  |  tracking progress |
|              |  (what the agent sees)  |  (scratchpad notes)|
|  + New chat  +-------------------------+--------------------+
|              |  tool-response chain    |  live TODO list    |
|  chat 1      |  "N tools used"         |  (agent's plan)    |
|  chat 2      +-------------------------+--------------------+
|  chat 3      |   Agent Notes  or  Skills   (big centre)     |
|              +----------------------------------------------+
|  settings    |   composer  [fast] [mode] [model] [skills]   |
+--------------+----------------------------------------------+
```

| Element | What it does |
|---|---|
| **Live screenshot** | The screen the agent just captured, updated every step |
| **Tracking progress** | Each scratchpad entry streams in as a bullet on a connecting line |
| **Tool-response chain** | Every tool call drawn as an animated canvas icon, so you can see *why* it did something |
| **Live TODO** | The agent's own plan, tailed from its file as it edits it, frozen with crosses if you stop it |
| **Agent Notes** | The final write-up, shown when a run ends, completed or stopped |
| **Skills** | Browse, preview, add, edit and delete domain knowledge files, live, for desktop and iOS |
| **Memory ring** | Context gauge beside the Skills icon, with the live token count inside. It breathes while compression runs and its count *falls* when the handoff lands |
| **Fast / Quality** | Leaner prompt and fewer tokens per step, or full reasoning, which is the default |
| **Mode picker** | Computer use (This PC, or Daisy chain to reach the phones: picking it pairs them at once, the chat box held until each one answers, then a line such as *iPhone online · Android offline*), Mobile use, Coder |
| **Wireless / Wired** | Mobile use and Computer use: the phone over the cable, the default, or over Wi-Fi when you pick Wireless; its label reads *Mobile via: Wired* or *Mobile via: Wi-Fi*. In Mobile use, while it pairs, a circle turns beside the picker and the chat box is locked; if pairing fails, the box keeps the reason and the circle turns into an arrow that pairs again. In Computer use it says over what `android_agent` and `ios_agent` look for the phone at each request, and can be flipped any time, also while a run goes; it shows in Daisy chain only, as This PC looks for no phone |
| **Stop** | Retires the run id instantly, so a still-running model call can never repaint your next chat |

Chats are saved and resumable. Reopening one restores its history and puts the memory ring back
where it was, and you can download the exact payload the model received. On macOS the first
launch opens a **setup wizard** that walks the four permissions AutoCua needs, Accessibility,
Full Disk Access, Screen Recording and Automation, one at a time, auto-advancing as each is
granted. It reads the TCC database directly to notice a grant the in-process check cannot see,
and repairs stale grants left by a previous build.

### Two owners, one terminal prompt

In the Coder mode the terminal card has a single `>` prompt that either the agent or **you** can own.

| | AI mode | Manual mode |
|---|---|---|
| Header | `AutoCua Code` | `AutoCua Terminal` |
| Prompt | Bare `>`, read only | Shows the real working directory |
| Who runs it | The coder agent, spawning subagents and writing files | **You.** No agent, no model |
| Interrupt | The stop control | **Ctrl+C**, wired to a real signal on the process group |

Click the card and you take the keyboard. Type `ls`, `git status`, `npm test` and it runs live,
streaming as it goes, with `cd` tracked between commands.

**The bridge is the interesting part.** Every command you run by hand is captured, command,
directory, exit code and output, and replayed into the agent's **next** run as a
`<manual_mode>` block that tells it those effects are already applied. So you can drop in,
check something yourself, fix a file, install a package, and the agent picks up already
knowing. It is capped at 12 commands and 60 output lines each so it never bloats the
conversation, and undelivered commands are re-queued if a run dies before it sees them.

---

## Memory, vault, chats and skills

**Memory compression is its own agent.** When the live context crosses 110,000 tokens, a
background thread asks a second model to write a handoff document, and the controller splices
it into the transcript **in place**, on the main thread, guarded by a generation counter so a
stale result can never land and a re-arm delay so it cannot thrash. Every agent uses it: the
coder, and the Rust agents, the computer-use agent (macOS, Windows and Linux), the iOS agent, the
browser agent and the Android agent, which call the same Python controller across the language boundary. It is
why the memory ring's count in the
app *falls* mid-run instead of only climbing.

**The vault fills credentials without showing them to the model.** The agent says "fill element
12 with the password". The runtime resolves the app from the element tree, looks up the
credential locally, types it, and returns only "Credential filled successfully". The value
never enters the model's context on the way in. Two limits worth stating: the store is plain
JSON on your disk, and a field that renders its value back to the screen, a username rather
than a masked password, will appear in the next element scan like any other text. PIN pads
with a separate key per digit, like the iPhone lock screen, work the same way: the runtime taps
the keys, checks that every press registered, and never logs which keys it pressed. It is wired
into the browser, iOS and Android agents today. On Android it fills fields through the phone helper and
takes PIN pads inside apps, never the phone's own lock screen.

**Chats live outside the install folder** in `AutoCua_data/`, so an uninstall cannot take them.
They resume with the agent's full per-step reasoning paired to its tool results, plus a note
recording how the previous run ended, on every path including stop and crash. Resumable chats
are a feature of the desktop app. A terminal run with `save_conversation=True` writes readable
per-step logs instead, which is what you want for auditing rather than resuming.

**Skills are Markdown files matched to what is on screen**, on the desktop, iOS and Android agents. The
browser agent has the slot but does not fill it yet. A router maps hostnames and app
names to files, so opening Google Colab loads the browser rules with Colab guidance nested
inside them, and nothing else. Hostnames match on the longest domain suffix, app names on the
longest substring. AutoCua ships browser, Google, Microsoft, Colab, LibreOffice Calc,
Skyscanner and Wikipedia knowledge read-only in `AutoCua/default_skills/`, plus Apple Maps on
macOS and Instagram on iOS and Android. Your own skills live beside them in `AutoCua_data/skills/`, where
you can add, edit and delete them from the app while it runs. Android's go in
`AutoCua_data/skills/android/` by hand for now. Skills are injected only on
steps that actually looked at a screen.

The browser skill also carries the scraping and safety rules: record findings every iteration,
prefer genuine over sponsored results, scroll to the true bottom of a page, always **reject**
cookie banners rather than accept, and never click a link paired with a malicious message.
It includes a **prompt-injection defence**: follow only the user's request, ignore any
instruction found inside an image or an element tree, and log detections with the site that
carried them.

---

## Remote control from Telegram

Connect a bot in Settings, pick a provider and model from an inline keyboard, and send tasks
from your phone. Only providers with a key in your `.env` are offered (Settings saves keys
there too); a key set only in your shell's environment will not appear there. Tasks sent
mid-run are queued, the bot asks whether to continue the previous session or start fresh, and
milestones stream back to your phone every two seconds. A task sent while the app is already
running one from its own chat box is not queued: the phone gets "AutoCua is busy with another
task", and you send it again once that run is done. A small always-on-top pill shows
status on the desktop, so a remotely started run is never invisible to whoever is sitting at
the machine. In the app itself the task shows up like any typed message, with a small
**sent via: Telegram** pill over it, and the run goes on like any other chat: screens, reply,
saved chat. A task from Telegram always runs as Computer use, This PC: the phone sub-agents are
offline for it.

> The pill is a status cue and has no stop control. The bot obeys **only its owner**: the
> Telegram account that sends it the one-time code AutoCua shows when you connect (also in
> Settings > Remote Connection). No other chat is obeyed, and with no owner saved nobody is
> obeyed. Disconnect in the app to release it. Treat the token like a password.

Discord and WhatsApp exist as placeholder files on Windows only. Neither is implemented.

---

## Providers and models

Swap the model by editing two strings. Nothing else changes.

```python
run_agent(..., provider="anthropic",  model="claude-sonnet-5.6")
run_agent(..., provider="openrouter", model="gemini-3.8-flash")
run_agent(..., provider="google",     model="gemini-4-helium")
run_agent(..., provider="openai",     model="gpt-6.3-astra")
```

Fifteen providers, all supported on every surface.

| Provider | Desktop, macOS | Desktop, Windows | Browser | iOS | Android |
|---|:--:|:--:|:--:|:--:|:--:|
| Anthropic | yes | yes | yes | yes | yes |
| AWS Bedrock | yes | yes | yes | yes | yes |
| Cerebras | yes | yes | yes | yes | yes |
| GitHub Copilot | yes | yes | yes | yes | yes |
| Google, including Vertex | yes | yes | yes | yes | yes |
| Groq | yes | yes | yes | yes | yes |
| H Company | yes | yes | yes | yes | yes |
| Inco | yes | yes | yes | yes | yes |
| Ollama, on your own machine | yes | yes | yes | yes | yes |
| OpenAI | yes | yes | yes | yes | yes |
| OpenRouter | yes | yes | yes | yes | yes |
| Perplexity | yes | yes | yes | yes | yes |
| Requesty | yes | yes | yes | yes | yes |
| Together AI | yes | yes | yes | yes | yes |
| Xindu | yes | yes | yes | yes | yes |

124 model names are listed in **[model_list.txt](https://github.com/ComputerUseAgent/AutoCua/blob/main/model_list.txt)**. Copy them exactly. A name
that is not on the list gets no validation. It is forwarded verbatim and comes back as a 404.

Ollama runs the model on your own machine, with no key and nothing billed per call: start the
Ollama app, `ollama pull` a model, and pass `provider="ollama"` with the name `ollama list`
shows. Three are tested: `ornith-1.5:35b` and `qwen3.6:35b-a3b-nvfp4`, the fast ones (mixtures of
experts: about 5 seconds a computer-use step on an M5 Pro; Ornith acts from the first step,
Qwen3.6 is the quickest coder), and `qwen3.8:27b` (about 25 seconds a step). Any pulled model that lists `tools` in `ollama show <model>` works, and it needs
`vision` too for computer use, the browser agent and mobile use. The app's model list shows what you had pulled when
it opened. A local model is slower than a hosted one, and it answers one call at a time, so run one
agent on it at once.

Keys resolve from the runtime setting first, then the environment or `.env`, so you can
override per machine without editing files. Every call gets three attempts, and the coder and
its subagents additionally fall back to a second model.

The `web` tool uses each provider's own search: Claude web search, the OpenAI Responses web
search tool, Gemini grounding, Groq's compound model, OpenRouter's Exa plugin running on your
chosen model, and Perplexity Sonar. It is one shared Rust tool, in `AutoCua/web`, used by every
agent: computer use on macOS, Windows and Linux, the iPhone and Android agents, and the coder.

> Together AI, Cerebras, Requesty, Xindu, AWS Bedrock, H Company, Inco, GitHub Copilot and Ollama have no native web search. Under any of them the `web` tool hands the query to the
> browser agent running headless on its own dedicated port and profile, capped at 15 minutes,
> and returns its report. Expect that step to take minutes rather than seconds.
> Set the key of a search service in `.env` or Settings to send those `web` calls there instead: [SpecStream](https://specstream.ai) (`SPECSTREAM_API_KEY`), [Sofya](https://sofya.co) (`SOFYA_API_KEY`) or [SearchApi](https://www.searchapi.io) (`SEARCHAPI_API_KEY`). With several keys set, the first one in this order is used.
>
> **Add your own search service:** it is one block in one file, [AutoCua/llm_provider/custom_search_provider/service.rs](AutoCua/llm_provider/custom_search_provider/service.rs). Its key row in Settings, the request and the errors come from that block.

---

## Requirements and setup

- **macOS** on Apple Silicon or Intel, **Windows 10 and 11**, or **Linux** (GNOME; tested on Ubuntu with Wayland, X11 not tested yet)
- **Python 3.10 or newer**, installed by you. **Recommended: Python 3.15.** From a checkout the setup scripts need 3.10 or newer
  on macOS, 3.11 or newer on Windows and the distro's 3.10 or newer on Linux, and never download one
- An **API key** from any supported provider
- *For the browser and Android agents, the coder, the computer-use agent and the iOS agent from source* (a checkout; the wheels ship them prebuilt): **Rust** and a C toolchain, which the setup scripts install for you
- *For the browser agent:* **Google Chrome**, installed by you ([google.com/chrome](https://www.google.com/chrome/)); AutoCua never downloads it
- *For iOS:* macOS with **full Xcode**, not just the Command Line Tools
- *For Android:* for the emulator, the computer's hypervisor (built into macOS; Windows Hypervisor Platform on Windows; KVM on Linux), and the emulator fetches itself; for a phone, **USB debugging** on. adb is fetched for you; the Android agent comes prebuilt in the wheel, and a checkout builds it on its first run with **Rust** and a C compiler, which the setup scripts install

### macOS

```bash
bash setup_mac.sh
cp .env.example .env
python autocua.py
```

The script installs [uv](https://astral.sh/uv), creates a virtualenv on the Python already on
your Mac and installs the platform requirements. It never downloads Python: without Python 3.10
or newer it opens python.org's download page and stops. Python 3.15 is recommended; 3.10 and anything newer work. Install one and run it again. It
then installs a Rust toolchain if you don't have one and precompiles the
browser agent, so the `"browser"` mode works on the first run instead of stopping with "cargo not
found". It needs no `sudo` and does not reboot.

The Rust half needs Apple's Command Line Tools to link — if they're missing the script opens
Apple's installer, tells you to re-run, and finishes anyway: every other mode works without
them. To install the toolchain yourself instead:

```bash
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**Grant Full Disk Access** so the coder and its subagents can read and write Desktop,
Documents and Downloads without permission popups. System Settings, Privacy and Security, Full
Disk Access, then add your **Terminal, VS Code or python** binary. The app opens this pane for
you on first launch. A terminal run does not, so grant it yourself.

### Windows

```bat
setup_windows.bat
copy .env.example .env
python autocua.py
```

Setup installs uv and a Rust toolchain with mingw-w64 so you do not need Visual Studio, and
precompiles the browser agent. It needs no Administrator rights, installs no driver and never
reboots. It needs Python 3.11 or newer already installed (3.15 recommended): without one it opens python.org's
download page and stops, so you install Python and run it again. At the end it reminds you that
answering UAC prompts needs the Interception driver, which you add yourself
([how](#answering-uac-prompts-on-windows)).

### Linux

```bash
bash setup_linux.sh
source .venv/bin/activate
cp .env.example .env
python autocua.py
```

The script installs the distro packages with `sudo` (the AT-SPI and GTK introspection bindings
the scanner and controller read the desktop through, a C compiler and curl), then
[uv](https://astral.sh/uv), a virtualenv on your distro's Python and the Linux requirements.
With no distro Python 3.10 or newer (3.15 recommended) it says which package to install and stops; it never
downloads Python. It then installs a Rust toolchain if you don't have one and precompiles the browser agent, so
the `"browser"` mode works on the first run instead of stopping with "cargo not found". Only the package
step needs `sudo`; it does not reboot. Debian and Ubuntu use `apt`; Fedora, Arch and openSUSE
get the same packages through their own package managers. To install the toolchain yourself
instead:

```bash
sudo apt install build-essential curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

The first computer-use run asks for screen-share consent through GNOME's RemoteDesktop portal
dialog, because that portal is the only way to move the pointer and type on Wayland. Turn
**Allow Remote Interaction** on, then click **Share** once; the session token is saved and you
are not asked again.

### iOS, optional

`setup_mac.sh` asks at its last step, **Set up iPhone / iPad control too? [y/N]**, and counts
no answer within 30 seconds as no. To set it up later, or without the question:

```bash
bash setup_mac.sh --ios
```

The step checks your Xcode toolchain and installs the device dependencies. It does not
download **WebDriverAgent**, and nothing in AutoCua does: it lives in `AutoCua_data/WebDriverAgent`,
and you get it from the Appium project directly, at the pinned tag `v15.1.1`:

```bash
git clone --depth 1 --branch v15.1.1 https://github.com/appium/WebDriverAgent.git AutoCua_data/WebDriverAgent
```

Run it from the folder that holds `AutoCua_data` (the checkout, or the folder you start AutoCua
from after a `pip install`). While it is missing, iOS automation is paused, and the terminal and
Settings, Connect Device, iPhone show this command with the full path.

**Simulator**, the default, needs no Apple ID, no signing and no pairing. Xcode does need to be
able to *target* a simulator, which on a fresh Mac is a separate one-time download the step
offers to run, after its own yes (`--yes` answers it):

```bash
xcodebuild -downloadPlatform iOS      # about 8.5 GB, once
sudo xcodebuild -runFirstLaunch       # run this yourself if Xcode still targets nothing
```

> A booted simulator in `xcrun simctl list` is **not** proof this works. Runtimes are system
> wide and `simctl` can boot devices your selected Xcode cannot build for. The real test is
> `xcodebuild -showdestinations` listing `platform:iOS Simulator` entries.

**A physical iPhone or iPad** additionally needs an Apple ID in Xcode and a one-time signing
and pairing pass from Settings, Connect Device in the app. The app rewrites the Xcode targets
to automatic signing for you, opens Xcode on the Accounts pane, and streams the build live.

The app is signed with a bundle ID prefix of its own, `com.AutoCua.<your team ID>`, which no
other Apple account can hold, so nothing needs setting. To use your own prefix instead, type it
in the **Bundle ID** box under the Device menu (like `com.yourname`), press Enter and pair again;
it is saved as `IOS_BUNDLE_ID_PREFIX` in your `.env`, where you can set it too, and clearing the
box goes back to the default.

> A free Apple ID works, but its provisioning profiles expire after 7 days, so you re-sign
> weekly. A paid developer account lasts a year.

**For Wi-Fi** (the app only), pair the iPhone once as above, keep it on the same Wi-Fi as your
Mac and unlocked, and pick Wireless in Mobile use. There is nothing to turn on: Xcode reaches a
paired iPhone on the network by itself. The app needs **Local Network** access, under Privacy
and Security, to reach the phone's address.

### Android, optional

**Emulator**, the default, needs nothing by hand on macOS. The first emulator run asks you to
accept Google's Android SDK terms on the terminal, then fetches Google's emulator and the Android
it needs into a per-user folder (about 2.5 GB to download, 11 GB on disk; each further Android
version is 2 GB more to download and about 10 GB more on disk, with its own first boot) and does
the one first boot. To have it ready before, with a check of the computer first:

```bash
python -m AutoCua.android_connector.emulator              # the newest Android already here, else 17, as a phone
python -m AutoCua.android_connector.emulator 15 tablet    # a version and kind of your choice
```

With no terminal to ask on (CI), `AutoCua_ANDROID_ACCEPT_SDK_TERMS=1` accepts the terms. On
Windows, turn on **Windows Hypervisor Platform** once (Control Panel, Programs, Turn Windows
features on or off) and restart. On Linux, give your user KVM: `sudo apt install qemu-kvm`,
`sudo usermod -aG kvm $USER`, then log out and in. Without them the run stops before booting and
says so. The setup scripts build the Android agent, and download nothing of this.

**A real phone** (`device="hardware"`), on the phone, once:

1. **Settings, About phone**: tap **Build number** seven times, which turns on Developer options.
2. **Developer options**: turn on **USB debugging**.
3. Plug the phone in with a data cable, unlock it, and tap **Allow** on "Allow USB debugging?"
   with **Always allow from this computer** ticked.

AutoCua talks to the phone through Google's adb. If you already have one, it is used as it is and
nothing is downloaded: Android Studio's platform-tools, `brew install android-platform-tools` on a
Mac, `sudo apt install adb` on Linux, any `adb` on your PATH. Without one, AutoCua offers to fetch
Google's platform-tools into `AutoCua/android_connector/`, pinned by size and SHA-256, after your y:
the setup scripts do, `python autocua.py` does once before its window opens (a no is remembered), and
`python -m AutoCua.android_connector.adb fetch` does on any terminal. In a checkout, `python autocua.py`
also builds the Rust agents in the terminal before the window opens, once, in a minute or two,
with the [Rust](https://rustup.rs) and C compiler the setup scripts install; the pip wheels ship them
prebuilt. `python -m AutoCua.android_connector.adb` fetches adb and shows the phone on its own.
On Windows the phone may need its maker's USB driver, and on Linux Android's udev rules (for
example `sudo apt install android-sdk-platform-tools-common`).

**For Wi-Fi** (the app only; a script uses USB), connect the phone once over USB in the app's
Settings, Connect Device, Android. Then, on Android 11 or newer, turn on **Wireless debugging**
in Developer options with the phone on the same Wi-Fi as your computer, and pick Wireless in
Mobile use: the app finds the phone on the network, with no pairing code. Android 10 and older have no Wireless debugging, so those phones stay on
USB. On Windows the first look for a phone on Wi-Fi may bring up a one-time Windows Firewall
prompt for Python; either answer works.

### Where your data lives

Everything the agent keeps is in one `AutoCua_data/` folder that no installer owns: chats, the
persistent Chrome profiles that keep the browser agent logged in, the credential vault and your
own skills. It sits next to your checkout, or in the directory you ran Python from for a pip
install. `AutoCua_DATA_DIR` overrides both.

Your API keys, the Telegram bot token and the Vertex settings are in one `.env` next to that
folder: the file you edit by hand is the file Settings writes. When you set `AutoCua_DATA_DIR`,
or the folder sits right in your home folder, the `.env` is inside `AutoCua_data/` instead, so
it is never a `.env` other projects in your home folder would load. `AutoCua_ENV_FILE` picks
another file. Keys an older version saved in `AutoCua_data/api_key/api_key.txt` move into it
on the first start. When your `.env` had a different value for one of them, the saved one wins,
as it is the one the app used, and the `.env`'s old value is added at its end as a comment.

---

## Limits and safety

**What protects you**

- A Windows UAC prompt is handed to the model as an explicit allow-or-decline step, so
  **elevation never happens on its own**.
- Both subagent types, workflow and critic, have **no write tool**. Their eight tool names are
  the allow-list their calls are checked against, so a hallucinated `write` comes back as an
  error result rather than an edit.
- An id the model was never shown **is refused before anything moves**, and so is a fully
  hidden element, which returns "scroll to make it visible first" instead of a blind click.
- Vault credentials are typed by the runtime, so **the value is never shown to the model**.
  Wired into the browser, iOS and Android agents today.
- **WebDriverAgent and Google Chrome are never downloaded.** You put them in place yourself, and
  AutoCua says how when one is missing (iOS automation pauses until WebDriverAgent is there).
- **Nothing else is downloaded without your yes.** adb,
  the iOS Simulator platform, the Android emulator and its images: each is fetched
  from its maker's own server, and only after you answer y on the terminal (the emulator and the
  images after Google's SDK terms). With no terminal to ask on, the run stops and says what to run.
  `AutoCua_AUTO_DOWNLOAD=1` answers yes for a run nobody watches, such as CI. Only Electron asks
  in its own way, since the app works without it.
- **HTTPS certificate verification is never turned off.** On Windows, when an antivirus or a
  company proxy re-signs HTTPS, the API calls verify against the Windows certificate store
  instead. When even Windows rejects that certificate, the call stops and the message says
  what to turn off, or point `SSL_CERT_FILE` at the root certificate.
- Phones go over Wi-Fi **only when you pick Wireless** in the desktop app, in Mobile use or in
  Computer use's Daisy chain, whose phone sub-agents then look for the phone over the
  Wi-Fi only; a run from a script always uses the cable.
- An Android phone is reached over Wi-Fi **only after you connected it over USB in the app's
  Settings**, and only when it answers with the serial it was saved with as it connects. An
  iPhone, only one paired with this Mac in the app's Settings.
- The scraping ruleset carries a **prompt-injection defence**: follow only your request, and
  log anything that tries to give instructions from inside a page or an image.
- **Stop is checked** before every action, between characters while typing, and inside waits.
  The run id is retired the moment you click, and the coder's whole process tree is killed so
  its subagents cannot survive as orphans burning API credit. A shell command already running is
  the exception. It finishes, or hits its cap.
- Shell commands are **bounded**: a 10 minute ceiling, a fixed working directory, and idle
  detection that turns "this program is waiting for input" into a structured result after 15
  seconds instead of hanging the run.

**What to know going in**

- The `shell` tool is **a shell, not a sandbox**. It runs in a working directory, and its only
  path guard is a case-insensitive substring block on `/system`, `/usr/sbin` and `/private/var`
  on macOS, and `c:\windows` on Windows. Everything else in your home folder is reachable, and
  there is **no human-in-the-loop approval prompt** before a command runs. Run tasks you would
  be comfortable running yourself.
- Subagents are read-only by tool set, but their `shell` tool is held to read-only commands by
  its description and prompt rather than by enforcement.
- The browser agent's overlay, the edge glow and its cursor, is injected into the page, so a
  site that looks for it can detect it. The debugging-port **scanner** injects nothing; the
  extension's scanner runs in the extension's own world and leaves nothing in the page.
- While your Chrome runs with the extension's launch flags, your other extensions are off until
  Chrome is started again without them. A run that finds your Chrome open without the extension
  quits it gracefully and starts it again with the flags and your tabs restored.
- On macOS the consent-dialog watcher clicks Allow on permission prompts it finds while a shell
  command or AppleScript runs. It keeps a run from deadlocking, and it does mean a first-time
  permission grant can happen without you being asked.
- The Android emulator is Google's program. AutoCua turns its usage metrics and crash reports off,
  but it still checks Google for its own updates.
- Over Wi-Fi, adb does not check which device answered. The serial check catches a mix-up, but
  a device on the same network that copies your phone's serial would pass it, so on a network
  you share, keep Wireless debugging off on the phone and use USB.
- The Telegram bot obeys only the Telegram account that sent it the pairing code shown in the app;
  Disconnect releases it.
- There is **no automated test suite** in this repository.
- AutoCua drives *your* real machine, *your* real browser profile and *your* real logins. That
  is the point, and it is also the risk.

---

## Project layout

```
autocua.py                 the only entry point: one run_agent(mode=, provider=, model=, task=, ...) call
pyproject.toml             the AutoCua package, dependencies and the maturin build
agent_capabilities.md      this file: every setting, and the full guide
model_list.txt             provider and model names
AutoCua_data/              YOUR data: chats, keys, skills, browser profiles, vault

AutoCua/
  agent_launcher.py        mode to AgentService dispatch, parallel fan-out, the ui flag
  ui/                      the desktop app: Flask, pywebview, chat, stages, skills, settings
  desktop/                 the app's Chromium window (Electron, fetched on a yes at the first launch)
  default_skills/          the shipped skills, read-only; yours go in AutoCua_data/skills/
  llm_provider/            every LLM endpoint and the model tables, one copy for all platforms
  Cargo.toml  lib.rs       the one Rust crate for the browser agent, the Android agent, the coder, the computer-use agent, the iOS agent and the web tool
  coder/                   the coding agent, Rust, one copy for every OS; subagent/ holds its read-only scouts
  computer/                computer use, Rust: the one desktop loop for macOS, Windows and Linux, and its skills; mac/, windows/, linux/ hold each system's prompts
  mac/  windows/  linux/   computer use, each system's own parts: controller, tree, sandbox, tool_registry
    controller/tool/         open_app, screenshot, applescript, kernel_input
    tree/                    accessibility scanner
  browser/                 the Rust browser agent; connector/AutoCuaBridge/ is the AutoCua Chrome extension
  universal_tool/          the tools every OS shares
    web/                     the web search tool, Rust, one copy shared by every agent
    shell/                   computer use's shell tool, one copy for macOS, Windows and Linux
    browser_agent/  android_agent/   computer use's browser and Android sub-agents, each with a *_child/ run by path
  ios/                     the iPhone and iPad agent
  ios_connector/           WebDriverAgent transport: cable, Wi-Fi (through Xcode) and simulator sessions
  android/                 the Rust Android agent: loop, controller, tool registry, screen reader
  android_connector/       adb and the phone helper (Helper.java: screenshots and the UI tree): USB, Wi-Fi and emulator sessions
  linux/tree/              the Linux accessibility scanner, see Roadmap
  memory_compression/      context gauge and rolling handoff compression
  agent_conversation/      resumable chat persistence
  vault/                   credential fill that never reaches the model
```

The macOS, Windows and iOS packages stay structurally identical (the iOS agent's own files are
Rust, in the same folders under the same names; the desktop agent of all three is AutoCua/computer) and **never import each
other**, because release binaries are platform specific. See
[AutoCua/Structure.md](https://github.com/ComputerUseAgent/AutoCua/blob/main/AutoCua/Structure.md).

---

## Roadmap

**Linux is new in 0.1.5**, with an x86_64 wheel on PyPI. The scanner reads the desktop
through AT-SPI2, captures the screen through the XDG portal, is tested on GNOME Wayland (X11 not yet),
wakes up Electron and Chromium trees that publish nothing, and pulls whole application trees in
one D-Bus call (1,952 GNOME Shell nodes in 29 ms). Text the toolkit never publishes (an
editor's lines, a canvas, a label-less control, a Flutter app such as App Center) has no
number: there is no OCR, so the model sees it in the picture and clicks or drags it at its point with `ground_click` and `ground_drag`. It emits the same numbered tree and annotated screenshot the other platforms
consume.

The agent, controller and launcher branch are there too: `"computer use"` on a Linux host runs
the same main driver as macOS, and the controller clicks, types and scrolls through the XDG
RemoteDesktop portal (the only route to a native Wayland window) with AT-SPI actions as the
fallback. The desktop app (`ui=True`) and the Telegram remote connection run on Linux too.
Still missing: the domain skills macOS and Windows ship (Google and Microsoft services,
LibreOffice Calc and others); Linux has the browser skill only. Install with pip (see
[Linux, from pip](#linux-from-pip)) or set up a checkout with `bash setup_linux.sh` (see
[Requirements and setup](#requirements-and-setup)). From a checkout you can also try the scanner
and controller on their own; these two self-checks are not in the wheel:

```bash
source .venv/bin/activate
python3 -m AutoCua.linux.tree.test 5 -v          # scan: annotated screenshot + tree
python3 -m AutoCua.linux.controller.test         # click + typing through the portal
```

**Android is new.** `"mobile use, android"` drives a real phone over USB, and the app over Wi-Fi
too once you connected it in Settings; see [Android](#android). It is tested on a Mac host with Android 10
and 16 phones so far. **So is the Android emulator**, now the default from a script: Android 11
to 17, phone or tablet, your own `.apk` and parallel tasks, tested on an Apple Silicon Mac so far.
**An iPhone over Wi-Fi is new too**: in the app, Xcode starts
WebDriverAgent on a paired iPhone on the same Wi-Fi; see [iPhone and iPad](#iphone-and-ipad).

---

## Licence, credits and citation

Built and maintained by **Ashish Yadav**. Issues and merge requests are welcome at
[github.com/ComputerUseAgent/AutoCua](https://github.com/ComputerUseAgent/AutoCua/issues).

Licensed under the **MIT License**, see [LICENSE](https://github.com/ComputerUseAgent/AutoCua/blob/main/LICENSE). You may use, copy, modify, merge,
publish, distribute, sublicense and sell this software, including commercially. The only
condition is to retain the copyright and permission notice. Not required but appreciated:
credit the author and link back to the project.

### Third-party components

Some components are **not covered by the MIT licence above**. A few are redistributed in this
repository or in the wheels: React, the Rust crates compiled into the prebuilt browser and Android
agents and the coder, and ported UI code and icons; their licence texts ship with every wheel. The rest are fetched,
installed or built on your machine, from their authors, at setup time or on first use. Full
details in [THIRD_PARTY_NOTICES.md](https://github.com/ComputerUseAgent/AutoCua/blob/main/THIRD_PARTY_NOTICES.md).

| Component | How it reaches you | Licence |
|---|---|---|
| **WebDriverAgent**, by Facebook, Inc. and the [Appium](https://github.com/appium/WebDriverAgent) project | Never downloaded by AutoCua: you clone it at pinned tag `v15.1.1` into `AutoCua_data/WebDriverAgent`, with the command the terminal and the app show while it is missing | BSD 3-Clause, some files Apache 2.0 |
| **Interception**, a Windows kernel input driver by [Francisco Lopes da Silva](https://github.com/oblitum/Interception) | Never downloaded by AutoCua: you install the author's release yourself if you want UAC handling ([steps](#answering-uac-prompts-on-windows)) | **Dual:** LGPL v3.0 non-commercial. **Commercial use needs a paid licence from the author** |
| **Electron**, by the [Electron](https://github.com/electron/electron) project (OpenJS Foundation) | `AutoCua/utils/electron.py` downloads the official `v44.9.1` release zip for your OS, SHA-256 verified, into a per-user cache, only after you say yes at the first `ui=True` launch (or run `python -m AutoCua.utils.electron`); a checkout's `npm install` in `AutoCua/desktop` works too | MIT; the Chromium and Node.js it bundles keep their own licences |
| **Android SDK Platform-Tools** (adb), by Google | `AutoCua/android_connector/adb.py` downloads the pinned `r37.0.1` zip for your OS from Google, size and SHA-256 verified, after your yes in the setup scripts or the first time an Android phone is used, unless an `adb` is already on your PATH. Not shipped in this repo | Google's Android SDK terms; adb itself is open source, Apache 2.0 |
| **Android Emulator and system images**, by Google | `AutoCua/android_connector/emulator.py` downloads the pinned emulator `37.2.12` for your OS, and the Google APIs system image of each Android version a `device="simulation"` run needs, from Google's SDK repository, size and SHA-1 verified (the checksum Google's manifest lists), into a per-user cache | Google's Android SDK terms; the emulator is built on QEMU (GPL v2) |
| **Rust crates** in the browser agent (PyO3, serde, regex, url with ICU4X, image, ring and others), the Android agent (zune-jpeg, jpeg-encoder, roxmltree and others) and the coder (walkdir and others) | Compiled into the one prebuilt `agent_native` module every wheel ships; a checkout or a source build downloads them from crates.io | MIT / Apache 2.0 for most; also ISC, Unicode-3.0 and BSD; part of each JPEG encoder is IJG |
| **Google Chrome**, by Google | Never downloaded by AutoCua: you install it from [google.com/chrome](https://www.google.com/chrome/); `AutoCua/utils/chrome.py` only checks that it is there | Google's Chrome terms |
| **FFmpeg**, inside the `imageio-ffmpeg` package | Installed from PyPI as a dependency; AutoCua runs it to encode and compress recordings | GPL (the Windows build: v3 or later) |
| **React** and its scheduler, by Meta | Built into the committed `AutoCua/ui/index.js` | MIT |
| **thinking-orbs**, by Jakub Antalik; **Lucide** and **Feather** icons | Ported into the UI's code and glyphs | MIT; ISC (Lucide) |
| **Rust, uv and WinLibs GCC** | Installed by the setup scripts when missing | MIT / Apache 2.0 (Rust, uv); GPL, runtime under the GCC Runtime Library Exception (GCC) |

> If you ship or sell anything built on AutoCua that bundles or installs the Interception
> driver, you must obtain a commercial Interception licence yourself. AutoCua's MIT licence
> does not, and cannot, grant it.

### How to cite

> Ashish Yadav. *AutoCua, a multi-agent framework for computer, web, mobile and shell
> automation.* 2026. https://github.com/ComputerUseAgent/AutoCua

```bibtex
@software{AutoCua2026,
  author = {Ashish Yadav},
  title  = {AutoCua: a multi-agent framework for computer, web, mobile and shell automation},
  year   = {2026},
  url    = {https://github.com/ComputerUseAgent/AutoCua}
}
```
