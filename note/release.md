# AutoCua release: one command per machine

For the Claude Code session on each of the three machines, and for the person who runs the
command. In the repo since 2026-12-16 (the rest of `/note/` stays gitignored), so every machine
has the same note after `git pull`: change it on one machine, commit, push, and pull on the
others. Never push a change to it to `main` between the Mac line and the Linux line: `main`
would move past the release tag and the Windows and Linux lines stop (`main is not at tag`).
Update the release log after the Linux upload.

## What a release is

AutoCua goes to PyPI as `autocua`: three wheels and one source tarball (sdist) per version.
Every wheel carries one prebuilt Rust extension, `AutoCua/agent_native`, which holds every
Rust part (the browser, Android, computer-use and iPhone agents, the coder, the macOS, Windows
and Linux controller parts and tool registries, the web tool and the shared tools in
`universal_tool`, the vault, memory compression, image to text, the chat memory, and
`llm_provider`: the LLM manager, the Responses route, all twelve model providers and the web
search services in `custom_search_provider`, the AI Browser app in `ai_browser`, and on Windows
and Linux the Agent screen in `agent_screen`), so users never need Rust (one exception: the
Mac's Agent screen, below). Each wheel is built on its own machine and uploaded from there,
always from inside the project venv, prompt `(auto-cua)`. The order is fixed:

| # | Machine | Shell | Uploads |
|---|---|---|---|
| 1 | Mac | zsh in Terminal | the macOS arm64 wheel; it also pushes the git tag `vX.Y.Z` |
| 2 | Windows PC | PowerShell 5.1 | the Windows x64 wheel |
| 3 | Linux laptop | bash | the manylinux x86_64 wheel and the sdist, last |

Why the sdist goes last: once it is on PyPI, any OS whose wheel is not up yet installs the
sdist and tries to compile Rust, which fails. With no sdist up, that OS just keeps the
previous version. Every command below asks PyPI what is already up for this version and
refuses to run out of order.

One crate, one build: maturin builds the crate in `AutoCua/` (`manifest-path` in
`pyproject.toml`) into the wheel, every part at once, so no line builds anything before
`maturin build`. Every line then opens the finished wheel and refuses to upload one that does
not hold `AutoCua/agent_native` or that carries crate sources (`.rs`, `Cargo.toml`,
`Cargo.lock`; the sdist keeps them, the wheels must not). No module, no wheel: a wheel without
it stops every run at `No module named 'AutoCua.agent_native'`. The Windows Agent screen
(`AutoCua/agent_screen/windows/Win_CUA.rs`), the Linux one
(`AutoCua/agent_screen/linux/Linux_CUA.rs`) and the AI Browser app (`AutoCua/ai_browser/*.rs`)
are parts of that module too, so they are prebuilt like the rest and their `.rs` stay out of
the wheels (`exclude` in `pyproject.toml` has their lines).

One exception, and every line checks it: the Mac's Agent screen programs,
`AutoCua/agent_screen/mac/Mac_CUA.rs` and `done_bar.rs`, are not part of the crate. The app
builds them with `rustc` on the user's Mac the first time the Agent screen starts
(`agent_screen/mac/service.py`, into `agent_screen/mac/build/`, which never ships), so these two
sources must be in the wheels: every line refuses a wheel without them (all three wheels carry
them, only the Mac uses them). A Mac without `rustc` gets no Agent screen (`... is not built and
rustc was not found to build it`); everything else works. Until 2026-12-16 the `exclude` line
(in 3.2.0 `AutoCua/CUA_Sandbox/**/*.rs`, later `AutoCua/agent_screen/**/*.rs`) cut them out of
the wheels; it is now `AutoCua/agent_screen/windows/**/*.rs` and
`AutoCua/agent_screen/linux/**/*.rs`, plus `AutoCua/agent_screen/mac/build/**`.

## For Claude: how to use this file

1. The person asks for the release. Find out which machine you are on, read that machine's
   section, and run its "before" checks. They are read-only.
2. Give the person that machine's one line, in one code block, exactly as written here. Do not
   add steps, do not split it, do not run it yourself: it ends in `twine upload`, which asks
   for the PyPI token, and only the person can answer that prompt. The whole line is pasted
   as one line.
3. The line stops at the first failure and prints `STOP` or `STOPPED` with the reason. Fix the
   cause (tables at the end), then give the same line again. Re-running is safe: it rebuilds,
   it never uploads a file twice, and it checks PyPI again first.
4. After the upload, run that machine's "after" check and tell the person which machine is
   next.
5. Never commit, push, tag or merge on your own. The Mac line tags and pushes because the
   person runs it. Never commit `autocua.py`. If a local branch has diverged from `origin`, reset
   it to `origin`; never merge. The lines only ever fast-forward (`git pull --ff-only`).

The version is whatever `version = "X.Y.Z"` in `pyproject.toml` says. Nothing in the lines
needs editing, except the checkout path at the very front if the repo lives somewhere else on
that machine (`git rev-parse --show-toplevel` shows where).

## Step 0: before the Mac starts (once per version)

- Everything meant for this release is merged into `main` by PR: the release builds `main`
  only. Checked 2026-12-25: `main` (91045e6) has the same files as `linux_agentscreen`
  (42a03af). Only the 4.2.0 version change (`pyproject.toml` and this note) is not in `main` yet.
- Once per machine, for 4.2.0: `main.py` is now `autocua.py`. Your own edits in the old `main.py`
  stop `git pull` on the Windows PC and the Linux laptop (`Your local changes to the following
  files would be overwritten by merge: main.py`). Copy the lines you want to keep, run
  `git checkout main.py`, then the pre-flight line below. The failures table has the Mac's case.
- `exclude` in `pyproject.toml` has `AutoCua/agent_screen/windows/**/*.rs` and
  `AutoCua/agent_screen/linux/**/*.rs`, not `AutoCua/agent_screen/**/*.rs`: the Mac's Agent
  screen sources must ship (see "What a release is"). Every line stops on it too, but only
  after its build.
- `pyproject.toml` has the new version and `README.md` is final, both committed on `main` and
  pushed. The first uploaded file freezes that version's PyPI page (README and metadata), so
  nothing about them can be fixed after the Mac upload.
- The version is not on PyPI yet. The Mac line checks this too.
- `THIRD_PARTY_LICENSES.txt` is current. This check runs on the Windows PC only: it is the
  machine with the Rust standard library installed for all three wheel targets, and the file
  describes all three wheels. It only changes when `AutoCua/Cargo.lock` or
  `rust-toolchain.toml` changed. `cargo fetch` first puts every crate the file reads in the
  local registry (it needs all three targets' crates, a build fetches only its own).
  ```powershell
  cd D:\AutoCua; .\venv\Scripts\Activate.ps1; cargo fetch --manifest-path AutoCua\Cargo.toml; python -m AutoCua.utils.third_party_licenses --check
  ```
  "up to date" and exit 0 is fine. Exit 1 means run it without `--check`, then the person
  commits the file. The first release after the one-crate change gives exit 1 for sure (the
  file still describes two modules). That time, check that section 2 of the new file lists
  85 crates for Windows, 81 for Linux and 82 for macOS, the counts §9 of
  `THIRD_PARTY_NOTICES.md` gives; if they differ, fix §9's table to match before committing. Checked on 2026-10-30 for the 0.1.6 tree: up to date.
  Since 4.1.0 (checked 2026-12-25) `AutoCua/Cargo.lock`, `AutoCua/Cargo.toml` and
  `rust-toolchain.toml` are unchanged again (no new crate, same toolchain), so the file should
  still say "up to date"; run the check anyway.
- Pre-flight on Windows and Linux, before the Mac uploads anything. Since 4.1.0 Rust changed
  again (65 files: image to text, `ground_click` and `ground_drag`, the fast mode of every agent,
  the model lists, the web search services in one file). None of the new lines is for one system
  only, but each side is built day to day only on its own machine. A build
  that fails on Windows or Linux after the Mac wheel is up leaves that version half released,
  so build and check both wheels first. These lines are the release lines without the tag,
  the PyPI checks and the upload: they pull `main`, build the wheel exactly as the release
  does, open it, run the same import check in a clean venv, and upload nothing. Run each on
  its machine once `main` holds the release commit; any `STOP`/`STOPPED` means fix that first.
  Windows (PowerShell):
  ```powershell
  cd D:\AutoCua; .\venv\Scripts\Activate.ps1; $env:UV_SYSTEM_CERTS="1"; $global:ok=$true; function Step([string]$c) { if ($global:ok) { Write-Host "> $c" -ForegroundColor Cyan; $global:LASTEXITCODE=1; Invoke-Expression $c; if ($LASTEXITCODE -ne 0) { $global:ok=$false; Write-Host "STOPPED at: $c" -ForegroundColor Red } } }; Step 'git checkout -q main'; Step 'git pull --ff-only -q origin main'; $V=(Select-String -Path pyproject.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value; $W="dist\autocua-$V-cp310-abi3-win_amd64.whl"; if ($global:ok) { Write-Host "Pre-flight for AutoCua $V at $(git rev-parse --short HEAD): build and check the Windows wheel, upload nothing" }; if ($global:ok -and (git status --porcelain -uno -- . ':!autocua.py')) { $global:ok=$false; Write-Host "STOPPED: uncommitted changes, commit them first" -ForegroundColor Red; git status --short -uno }; Step 'uv run --no-project -p 3.10 python -m compileall -q AutoCua'; if ($global:ok) { Remove-Item -ErrorAction SilentlyContinue "dist\autocua-$V-*" }; Step 'maturin build --release -o dist'; if ($global:ok) { Add-Type -AssemblyName System.IO.Compression.FileSystem; $tmp=Join-Path $env:TEMP "autocua-audit-$V"; New-Item -ItemType Directory -Force $tmp | Out-Null; $z=[IO.Compression.ZipFile]::OpenRead((Resolve-Path $W)); $n=@($z.Entries.FullName); $pyds=@(); foreach ($e in $z.Entries) { if ($e.FullName -match '\.pyd$') { $p=Join-Path $tmp ($e.FullName -replace '/','_'); [IO.Compression.ZipFileExtensions]::ExtractToFile($e, $p, $true); $pyds += $p } }; $z.Dispose(); $src=@($n | Where-Object { $_ -match '(\.rs|(^|/)Cargo\.toml|(^|/)Cargo\.lock)$' -and $_ -notlike 'AutoCua/agent_screen/mac/*.rs' }); $gone=@('Mac_CUA.rs', 'done_bar.rs' | ForEach-Object { "AutoCua/agent_screen/mac/$_" } | Where-Object { $n -notcontains $_ }); Write-Host "extensions in the wheel: $(($n | Where-Object { $_ -match '\.(so|pyd)$' }) -join ', ')"; if (-not ($n -match '^AutoCua/agent_native.*\.pyd$') -or $src -or $gone) { $global:ok=$false; Write-Host "STOPPED: the wheel is missing AutoCua/agent_native or the Mac Agent screen sources ($($gone -join ', ')), or ships crate sources ($(($src | Select-Object -First 5) -join ', ')). No module, no wheel" -ForegroundColor Red }; if ($global:ok) { if (Get-Command objdump -ErrorAction SilentlyContinue) { $imp=@(objdump -p $pyds | Select-String 'DLL Name' | ForEach-Object { ($_ -split ':\s*')[-1].Trim() } | Sort-Object -Unique); Write-Host "DLLs the module imports: $($imp -join ', ')"; if ($imp -match '^lib') { $global:ok=$false; Write-Host "STOPPED: a MinGW runtime DLL (lib*.dll) is imported. This wheel would not load on a PC without MinGW" -ForegroundColor Red } } else { Write-Host "objdump not found: MinGW DLL check skipped" -ForegroundColor Yellow } }; Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue }; if ($global:ok) { $t="$env:TEMP\autocua-verify"; Remove-Item -Recurse -Force $t -ErrorAction SilentlyContinue; uv venv -q $t; uv pip install -q --no-deps --python "$t\Scripts\python.exe" "$W"; Push-Location $env:TEMP; & "$t\Scripts\python.exe" -c "import AutoCua.browser.agent, AutoCua.android.agent, AutoCua, pathlib, sys; from AutoCua.coder import AgentService; from AutoCua.agent_native import computer, ios, mac, windows, linux, vault, universal_tool, web, memory_compression, agent_conversation, llm_provider, ai_browser; assert hasattr(AutoCua.agent_native, 'agent_screen') or sys.platform == 'darwin', 'the Agent screen (agent_screen) is missing from this wheel'; import AutoCua.universal_tool.shell, AutoCua.universal_tool.android_agent, AutoCua.universal_tool.browser_agent, AutoCua.universal_tool.web; q = [n for n in ('llm_manager', 'responses') if not hasattr(llm_provider, n)] + [x + '.' + y for x in ('anthropic', 'aws', 'cerebras', 'google', 'groq', 'hcompany', 'inco', 'ollama', 'openai', 'openrouter', 'perplexity', 'requesty', 'together', 'xindu') for y in ('view', 'service') if not hasattr(getattr(llm_provider, x, None), y)]; assert not q, 'llm_provider parts missing from the wheel: ' + ', '.join(q); b = pathlib.Path(AutoCua.__file__).parent; m = [f for f in ('coder/main/system_prompt.md', 'coder/main/planner/planner.md', 'coder/subagent/system_prompt.md', 'coder/subagent/workflow/workflow.md', 'coder/subagent/critic/critic.md', 'image_to_text/system_prompt.md', 'image_to_text/screen_prompt.md') if not (b / f).is_file()]; assert not m, 'prompts missing from the wheel: ' + ', '.join(m); print('every Rust part and the shared tools load from the wheel, prompts in place')"; if ($LASTEXITCODE -ne 0) { $global:ok=$false; Write-Host "STOPPED: the wheel does not load in a clean venv" -ForegroundColor Red }; Pop-Location; Remove-Item -Recurse -Force $t -ErrorAction SilentlyContinue }; if ($global:ok) { Write-Host "Windows pre-flight OK: this commit builds and loads on Windows. Nothing was uploaded" -ForegroundColor Green }
  ```
  Linux (bash):
  ```bash
  cd ~/Desktop/AutoCua && export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH" && source .venv/bin/activate && git checkout -q main && git pull --ff-only -q origin main && V=$(grep -m1 '^version' pyproject.toml | cut -d'"' -f2) && W="dist/autocua-$V-cp310-abi3-manylinux_2_17_x86_64.manylinux2014_x86_64.whl" && echo "Pre-flight for AutoCua $V at $(git rev-parse --short HEAD): build and check the Linux wheel, upload nothing" && { [ -z "$(git status --porcelain -uno -- . ':!autocua.py')" ] || { echo "STOP: uncommitted changes, commit them first"; git status --short -uno; false; }; } && uv pip install -q 'maturin==1.15.0' 'ziglang==0.15.2' twine && uv run --no-project -p 3.10 python -m compileall -q AutoCua && mkdir -p dist && find dist -maxdepth 1 -name "autocua-$V*" -delete && maturin build --release --zig -o dist && python -c "import sys,zipfile; n=zipfile.ZipFile(sys.argv[1]).namelist(); ext=sorted(x for x in n if x.endswith(('.so','.pyd'))); mac=['AutoCua/agent_screen/mac/'+x for x in ('Mac_CUA.rs','done_bar.rs')]; src=[x for x in n if (x.endswith('.rs') and not x.startswith('AutoCua/agent_screen/mac/')) or x.rsplit('/',1)[-1] in ('Cargo.toml','Cargo.lock')]; gone=[x for x in mac if x not in n]; print('extensions in the wheel:',', '.join(ext)); sys.exit('STOP: the wheel is missing AutoCua/agent_native. No module, no wheel' if not any(e.startswith('AutoCua/agent_native.') for e in ext) else 'STOP: crate sources are in the wheel: '+', '.join(src[:5]) if src else 'STOP: the Mac Agent screen sources are missing from the wheel: '+', '.join(gone) if gone else 0)" "$W" && rm -rf /tmp/autocua-verify && uv venv -q /tmp/autocua-verify && uv pip install -q --no-deps --python /tmp/autocua-verify/bin/python "$W" && (cd /tmp && /tmp/autocua-verify/bin/python -c "import AutoCua.browser.agent, AutoCua.android.agent, AutoCua, pathlib, sys; from AutoCua.coder import AgentService; from AutoCua.agent_native import computer, ios, mac, windows, linux, vault, universal_tool, web, memory_compression, agent_conversation, llm_provider, ai_browser; assert hasattr(AutoCua.agent_native, 'agent_screen') or sys.platform == 'darwin', 'the Agent screen (agent_screen) is missing from this wheel'; import AutoCua.universal_tool.shell, AutoCua.universal_tool.android_agent, AutoCua.universal_tool.browser_agent, AutoCua.universal_tool.web; q = [n for n in ('llm_manager', 'responses') if not hasattr(llm_provider, n)] + [x + '.' + y for x in ('anthropic', 'aws', 'cerebras', 'google', 'groq', 'hcompany', 'inco', 'ollama', 'openai', 'openrouter', 'perplexity', 'requesty', 'together', 'xindu') for y in ('view', 'service') if not hasattr(getattr(llm_provider, x, None), y)]; assert not q, 'llm_provider parts missing from the wheel: ' + ', '.join(q); b = pathlib.Path(AutoCua.__file__).parent; m = [f for f in ('coder/main/system_prompt.md', 'coder/main/planner/planner.md', 'coder/subagent/system_prompt.md', 'coder/subagent/workflow/workflow.md', 'coder/subagent/critic/critic.md', 'image_to_text/system_prompt.md', 'image_to_text/screen_prompt.md') if not (b / f).is_file()]; assert not m, 'prompts missing from the wheel: ' + ', '.join(m); print('every Rust part and the shared tools load from the wheel, prompts in place')") && rm -rf /tmp/autocua-verify && echo "Linux pre-flight OK: this commit builds and loads on Linux. Nothing was uploaded"
  ```
  Expect `Windows pre-flight OK` and `Linux pre-flight OK`. (The Mac line itself builds before
  it tags or uploads, so the Mac needs no pre-flight; a dry run of its build and checks passed
  on 2026-11-15 for d2ca1e3: 72 s, the import check including `llm_provider` passed; another
  on 2026-12-25 for the 4.2.0 tree: 91 s, every check passed.)
- The old tag `v1.0.0` (2026-10-09, not in `main`'s history) exists on GitHub. Do not release
  version 1.0.0 without first moving or deleting it, or the Mac line stops with `tag v1.0.0
  points at another commit`.
- On all three machines `main` sits on `origin/main` with a clean tree.

### What is new since 4.1.0 (checked 2026-12-25)

`git diff --name-status v4.1.0` gave 7 added, 1 renamed, 2 deleted and 123 changed files. What
that means for the wheels (paths under `AutoCua/`):

- Ship in every wheel, nothing to do: `browser/connector/AutoCuaBridge/meta_data.css` and
  `meta_data.js` (the extension's Meta data box), `image_to_text/system_prompt.md` and
  `image_to_text/screen_prompt.md`. The last two are read while the agent runs. Without them the
  fast mode only prints `Image to text is off` and goes on without it, so the import check in
  every line now looks for them too.
- Compiled into `agent_native`, their `.rs` kept out by `exclude` (the sdist keeps them):
  `image_to_text/service.rs` (its own `exclude` line, already there),
  `browser/controller/ground/service.rs` and `llm_provider/custom_search_provider/service.rs`.
  The last one replaces `universal_tool/web/sofya_search.rs` and `specstream_search.rs`.
- The renamed file is `main.py`, now `autocua.py`. It never ships: a pip user writes that file,
  the README has it.
- `ui/index.js`, the committed UI bundle, matches its `.tsx` sources (rebuilt into a scratch
  folder: byte for byte the same).
- No new Python dependency. Every `.py` compiles on Python 3.10.
- `AutoCua/Cargo.lock`, `AutoCua/Cargo.toml` and `rust-toolchain.toml` are unchanged: no new crate.
- `run_agent(ui=True)` alone opens the app from this version on; 4.1.0 still asks for mode,
  provider, model and task. The README shows the short form.
- Mac dry run of the 4.2.0 tree: 91 s, every check passed. The wheel holds exactly the tracked
  files under `AutoCua/` minus `exclude`, which is 4.1.0's wheel plus the four files above
  (353 files, 29.5 MB). The sdist has every crate source (25.5 MB).

## 1. Mac: the macOS wheel, first

Checkout `~/Desktop/github/AutoCua`, venv `.venv`. The branch is `main`. If the checkout is
elsewhere, change only the `cd` at the front.

Before, read-only:

```bash
cd ~/Desktop/github/AutoCua && git fetch -q origin && git status -sb && grep -m1 '^version' pyproject.toml && git log --oneline -1
```

Expect `## main...origin/main` with nothing after it, a clean tree, and the new version. The
line itself checks that PyPI has nothing for this version yet.

The one line (zsh or bash):

```bash
cd ~/Desktop/github/AutoCua && export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH" && source .venv/bin/activate && git checkout -q main && git pull --ff-only -q origin main && V=$(grep -m1 '^version' pyproject.toml | cut -d'"' -f2) && W="dist/autocua-$V-cp310-abi3-macosx_11_0_arm64.whl" && echo "Releasing AutoCua $V from $(git rev-parse --short HEAD): the Mac wheel, first" && { [ -z "$(git status --porcelain -uno -- . ':!autocua.py')" ] || { echo "STOP: uncommitted changes, commit them first"; git status --short -uno; false; }; } && python -c "import json,sys,time,urllib.request as u; V,m=sys.argv[1],sys.argv[2]; f=set(); [f.update(x['filename'] for x in json.load(u.urlopen(u.Request('https://pypi.org/simple/autocua/?cb='+str(i)+str(time.time()),headers={'Accept':'application/vnd.pypi.simple.v1+json'}),timeout=30))['files'] if x['filename'].startswith('autocua-'+V+'-') or x['filename']=='autocua-'+V+'.tar.gz') for i in range(3)]; has=lambda s: any(s in n for n in f); need={'mac':[],'win':['macosx'],'linux':['macosx','win_amd64']}[m]; early={'mac':['macosx','win_amd64','manylinux','.tar.gz'],'win':['win_amd64','manylinux','.tar.gz'],'linux':['manylinux','.tar.gz']}[m]; print('PyPI already has for',V+':',', '.join(sorted(f)) or 'nothing'); miss=[s for s in need if not has(s)]; dup=[s for s in early if has(s)]; sys.exit('STOP: the '+', '.join(miss)+' wheel is not up yet, this machine goes after it (uploaded a minute ago? wait and run again)' if miss else 'STOP: '+', '.join(dup)+' already up for '+V+', nothing to upload here, or bump the version' if dup else 0)" "$V" mac && uv pip install -q 'maturin==1.15.0' twine && uv run --no-project -p 3.10 python -m compileall -q AutoCua && mkdir -p dist && find dist -maxdepth 1 -name "autocua-$V*" -delete && CARGO_PROFILE_RELEASE_STRIP=false maturin build --release -o dist && python -c "import sys,zipfile; n=zipfile.ZipFile(sys.argv[1]).namelist(); ext=sorted(x for x in n if x.endswith(('.so','.pyd'))); mac=['AutoCua/agent_screen/mac/'+x for x in ('Mac_CUA.rs','done_bar.rs')]; src=[x for x in n if (x.endswith('.rs') and not x.startswith('AutoCua/agent_screen/mac/')) or x.rsplit('/',1)[-1] in ('Cargo.toml','Cargo.lock')]; gone=[x for x in mac if x not in n]; print('extensions in the wheel:',', '.join(ext)); sys.exit('STOP: the wheel is missing AutoCua/agent_native. No module, no wheel' if not any(e.startswith('AutoCua/agent_native.') for e in ext) else 'STOP: crate sources are in the wheel: '+', '.join(src[:5]) if src else 'STOP: the Mac Agent screen sources are missing from the wheel: '+', '.join(gone) if gone else 0)" "$W" && rm -rf /tmp/autocua-verify && uv venv -q /tmp/autocua-verify && uv pip install -q --no-deps --python /tmp/autocua-verify/bin/python "$W" && (cd /tmp && /tmp/autocua-verify/bin/python -c "import AutoCua.browser.agent, AutoCua.android.agent, AutoCua, pathlib, sys; from AutoCua.coder import AgentService; from AutoCua.agent_native import computer, ios, mac, windows, linux, vault, universal_tool, web, memory_compression, agent_conversation, llm_provider, ai_browser; assert hasattr(AutoCua.agent_native, 'agent_screen') or sys.platform == 'darwin', 'the Agent screen (agent_screen) is missing from this wheel'; import AutoCua.universal_tool.shell, AutoCua.universal_tool.android_agent, AutoCua.universal_tool.browser_agent, AutoCua.universal_tool.web; q = [n for n in ('llm_manager', 'responses') if not hasattr(llm_provider, n)] + [x + '.' + y for x in ('anthropic', 'aws', 'cerebras', 'google', 'groq', 'hcompany', 'inco', 'ollama', 'openai', 'openrouter', 'perplexity', 'requesty', 'together', 'xindu') for y in ('view', 'service') if not hasattr(getattr(llm_provider, x, None), y)]; assert not q, 'llm_provider parts missing from the wheel: ' + ', '.join(q); b = pathlib.Path(AutoCua.__file__).parent; m = [f for f in ('coder/main/system_prompt.md', 'coder/main/planner/planner.md', 'coder/subagent/system_prompt.md', 'coder/subagent/workflow/workflow.md', 'coder/subagent/critic/critic.md', 'image_to_text/system_prompt.md', 'image_to_text/screen_prompt.md') if not (b / f).is_file()]; assert not m, 'prompts missing from the wheel: ' + ', '.join(m); print('every Rust part and the shared tools load from the wheel, prompts in place')") && rm -rf /tmp/autocua-verify && python -m twine check "$W" && { git rev-parse -q --verify "refs/tags/v$V" >/dev/null || git tag "v$V"; } && { [ "$(git rev-parse "v$V^{commit}")" = "$(git rev-parse HEAD)" ] || { echo "STOP: tag v$V points at another commit. Move it: git tag -f v$V && git push -f origin v$V"; false; }; } && git push -q origin main "v$V" && python -m twine upload "$W"
```

What it does, in order. Every `&&` means "only if the step before worked":

1. Goes to the checkout, puts `uv` and `cargo` on PATH, then activates `.venv` so the venv
   stays first on PATH (its pinned `maturin` wins over any other copy).
2. `main`, fast-forwarded to `origin/main`. Reads the version from `pyproject.toml`.
3. Stops if anything tracked is uncommitted (`autocua.py` is ignored here; it never ships).
4. Asks PyPI three times (the index sits behind a cache) what exists for this version. The
   Mac goes first, so anything already up means "stop: bump the version".
5. Makes sure `maturin 1.15.0` and `twine` are in the venv, then compiles every `.py` with
   Python 3.10, the oldest Python the wheel supports. It must print nothing.
6. Removes any earlier `dist/autocua-X.Y.Z*` so a re-run cannot upload a stale file.
7. `maturin build` compiles the one extension (every Rust part) and packs the wheel. Built unstripped (`CARGO_PROFILE_RELEASE_STRIP=false`), the
   same way rust.py builds on macOS, because a stripped library does not load on current
   macOS.
8. Opens the wheel: `AutoCua/agent_native` must be inside, and no crate sources except the
   Mac's two Agent screen sources (`agent_screen/mac/Mac_CUA.rs`, `done_bar.rs`), which must be
   inside (see "What a release is"). Then installs
   the wheel into a throwaway venv and imports the agents from it (the coder through
   `AgentService`: a plain `import AutoCua.coder` is lazy and loads nothing), checks that every
   Rust part is in the extension (in `llm_provider`: `llm_manager`, `responses` and the `view`
   and `service` of all twelve providers, `ai_browser`, and on Windows and Linux `agent_screen`) and that the
   `universal_tool` loaders load (shell,
   android_agent, browser_agent, web), and checks the coder's five prompt files and image to
   text's two are in the wheel (about 15 seconds).
   `twine check` reads the metadata.
9. Only now the tag: creates `vX.Y.Z` on this commit if it does not exist, stops if an
   existing tag points elsewhere, pushes `main` and the tag. The other two machines build
   this tag.
10. `twine upload` asks for the PyPI token: paste the `pypi-...` token (nothing shows while
    pasting), Enter.

After:

```bash
cd ~/Desktop/github/AutoCua && V=$(grep -m1 '^version' pyproject.toml | cut -d'"' -f2) && git ls-remote --tags origin "v$V" && for i in 1 2 3; do curl -s -H 'Accept: application/vnd.pypi.simple.v1+json' "https://pypi.org/simple/autocua/?cb=$RANDOM$i" | python3 -c "import sys,json;print(sorted(f['filename'] for f in json.load(sys.stdin)['files'] if f['filename'].startswith(('autocua-$V-','autocua-$V.tar'))))"; done
```

Expect the tag line and, in at least one of the three answers, the `macosx_11_0_arm64` wheel.
Next: Windows.

## 2. Windows PC: the Windows wheel, second

Checkout `D:\AutoCua`, venv `venv`. Windows PowerShell 5.1 has no `&&`, so this line carries a
tiny `Step` helper that runs each command only while everything before it succeeded. The
antivirus on this PC re-signs HTTPS, so twine needs the cert bundle `.certs\windows-ca-bundle.pem`
(gitignored; regenerate it with the command in the failures table if it is missing).

Before, read-only:

```powershell
cd D:\AutoCua; git fetch -q origin; git status -sb; Select-String -Path pyproject.toml -Pattern '^version'; Test-Path .certs\windows-ca-bundle.pem
```

Expect `## main...origin/main`, a clean tree, the new version, and `True`.

The one line (PowerShell):

```powershell
cd D:\AutoCua; .\venv\Scripts\Activate.ps1; $env:UV_SYSTEM_CERTS="1"; $global:ok=$true; function Step([string]$c) { if ($global:ok) { Write-Host "> $c" -ForegroundColor Cyan; $global:LASTEXITCODE=1; Invoke-Expression $c; if ($LASTEXITCODE -ne 0) { $global:ok=$false; Write-Host "STOPPED at: $c" -ForegroundColor Red } } }; Step 'git checkout -q main'; Step 'git pull --ff-only -q origin main'; $V=(Select-String -Path pyproject.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value; $W="dist\autocua-$V-cp310-abi3-win_amd64.whl"; if ($global:ok) { Write-Host "Releasing AutoCua $V from $(git rev-parse --short HEAD): the Windows wheel, second" }; if ($global:ok -and (git status --porcelain -uno -- . ':!autocua.py')) { $global:ok=$false; Write-Host "STOPPED: uncommitted changes, commit them first" -ForegroundColor Red; git status --short -uno }; if ($global:ok) { git ls-remote --exit-code --tags origin "v$V" | Out-Null; if ($LASTEXITCODE -ne 0) { $global:ok=$false; Write-Host "STOPPED: tag v$V is not on GitHub yet. The Mac pushes it first" -ForegroundColor Red } }; Step 'git fetch -q origin "+refs/tags/v${V}:refs/tags/v$V"'; if ($global:ok -and ((git rev-parse HEAD) -ne (git rev-parse "v$V^{commit}" 2>$null))) { $global:ok=$false; Write-Host "STOPPED: main is not at tag v$V. Extra commits after the tag? See the failures table" -ForegroundColor Red }; if ($global:ok) { $f=@(); foreach ($i in 1..3) { $f += @((Invoke-RestMethod "https://pypi.org/simple/autocua/?cb=$i$(Get-Random)" -Headers @{Accept='application/vnd.pypi.simple.v1+json'}).files.filename | Where-Object { $_ -like "autocua-$V-*" -or $_ -eq "autocua-$V.tar.gz" }) }; $f=@($f | Sort-Object -Unique); Write-Host "PyPI already has for ${V}: $(if ($f) { $f -join ', ' } else { 'nothing' })"; if (-not ($f -match 'macosx')) { $global:ok=$false; Write-Host "STOP: the macosx wheel is not up yet, Windows goes after the Mac (uploaded a minute ago? wait and run again)" -ForegroundColor Red }; if ($f -match 'win_amd64|manylinux|tar\.gz') { $global:ok=$false; Write-Host "STOP: already up for ${V}: $(($f -match 'win_amd64|manylinux|tar\.gz') -join ', '). Nothing to upload here, or bump the version" -ForegroundColor Red } }; Step 'uv run --no-project -p 3.10 python -m compileall -q AutoCua'; if ($global:ok) { Remove-Item -ErrorAction SilentlyContinue "dist\autocua-$V-*" }; Step 'maturin build --release -o dist'; if ($global:ok) { Add-Type -AssemblyName System.IO.Compression.FileSystem; $tmp=Join-Path $env:TEMP "autocua-audit-$V"; New-Item -ItemType Directory -Force $tmp | Out-Null; $z=[IO.Compression.ZipFile]::OpenRead((Resolve-Path $W)); $n=@($z.Entries.FullName); $pyds=@(); foreach ($e in $z.Entries) { if ($e.FullName -match '\.pyd$') { $p=Join-Path $tmp ($e.FullName -replace '/','_'); [IO.Compression.ZipFileExtensions]::ExtractToFile($e, $p, $true); $pyds += $p } }; $z.Dispose(); $src=@($n | Where-Object { $_ -match '(\.rs|(^|/)Cargo\.toml|(^|/)Cargo\.lock)$' -and $_ -notlike 'AutoCua/agent_screen/mac/*.rs' }); $gone=@('Mac_CUA.rs', 'done_bar.rs' | ForEach-Object { "AutoCua/agent_screen/mac/$_" } | Where-Object { $n -notcontains $_ }); Write-Host "extensions in the wheel: $(($n | Where-Object { $_ -match '\.(so|pyd)$' }) -join ', ')"; if (-not ($n -match '^AutoCua/agent_native.*\.pyd$') -or $src -or $gone) { $global:ok=$false; Write-Host "STOPPED: the wheel is missing AutoCua/agent_native or the Mac Agent screen sources ($($gone -join ', ')), or ships crate sources ($(($src | Select-Object -First 5) -join ', ')). No module, no wheel" -ForegroundColor Red }; if ($global:ok) { if (Get-Command objdump -ErrorAction SilentlyContinue) { $imp=@(objdump -p $pyds | Select-String 'DLL Name' | ForEach-Object { ($_ -split ':\s*')[-1].Trim() } | Sort-Object -Unique); Write-Host "DLLs the module imports: $($imp -join ', ')"; if ($imp -match '^lib') { $global:ok=$false; Write-Host "STOPPED: a MinGW runtime DLL (lib*.dll) is imported. This wheel would not load on a PC without MinGW" -ForegroundColor Red } } else { Write-Host "objdump not found: MinGW DLL check skipped" -ForegroundColor Yellow } }; Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue }; if ($global:ok) { $t="$env:TEMP\autocua-verify"; Remove-Item -Recurse -Force $t -ErrorAction SilentlyContinue; uv venv -q $t; uv pip install -q --no-deps --python "$t\Scripts\python.exe" "$W"; Push-Location $env:TEMP; & "$t\Scripts\python.exe" -c "import AutoCua.browser.agent, AutoCua.android.agent, AutoCua, pathlib, sys; from AutoCua.coder import AgentService; from AutoCua.agent_native import computer, ios, mac, windows, linux, vault, universal_tool, web, memory_compression, agent_conversation, llm_provider, ai_browser; assert hasattr(AutoCua.agent_native, 'agent_screen') or sys.platform == 'darwin', 'the Agent screen (agent_screen) is missing from this wheel'; import AutoCua.universal_tool.shell, AutoCua.universal_tool.android_agent, AutoCua.universal_tool.browser_agent, AutoCua.universal_tool.web; q = [n for n in ('llm_manager', 'responses') if not hasattr(llm_provider, n)] + [x + '.' + y for x in ('anthropic', 'aws', 'cerebras', 'google', 'groq', 'hcompany', 'inco', 'ollama', 'openai', 'openrouter', 'perplexity', 'requesty', 'together', 'xindu') for y in ('view', 'service') if not hasattr(getattr(llm_provider, x, None), y)]; assert not q, 'llm_provider parts missing from the wheel: ' + ', '.join(q); b = pathlib.Path(AutoCua.__file__).parent; m = [f for f in ('coder/main/system_prompt.md', 'coder/main/planner/planner.md', 'coder/subagent/system_prompt.md', 'coder/subagent/workflow/workflow.md', 'coder/subagent/critic/critic.md', 'image_to_text/system_prompt.md', 'image_to_text/screen_prompt.md') if not (b / f).is_file()]; assert not m, 'prompts missing from the wheel: ' + ', '.join(m); print('every Rust part and the shared tools load from the wheel, prompts in place')"; if ($LASTEXITCODE -ne 0) { $global:ok=$false; Write-Host "STOPPED: the wheel does not load in a clean venv" -ForegroundColor Red }; Pop-Location; Remove-Item -Recurse -Force $t -ErrorAction SilentlyContinue }; Step 'python -m twine check "$W"'; $env:REQUESTS_CA_BUNDLE="D:\AutoCua\.certs\windows-ca-bundle.pem"; Step 'python -m twine upload --cert .certs\windows-ca-bundle.pem "$W"'; if ($global:ok) { Write-Host "Windows wheel up. Next: Linux" -ForegroundColor Green }
```

What it does, in order:

1. Goes to the checkout, activates `venv`, defines `Step` (runs a command, and on a non-zero
   exit sets `$ok` to false, so every later `Step` is skipped).
2. `main`, fast-forwarded to `origin/main`. Reads the version from `pyproject.toml`.
3. Stops if anything tracked is uncommitted (`autocua.py` ignored). Stops if tag `vX.Y.Z` is
   not on GitHub yet (the Mac pushes it), fetches that one tag (only that one: a full
   `git fetch --tags` fails on any stale local tag), and stops if `main` is not on it.
4. Asks PyPI three times. The `macosx` wheel must be up; a `win_amd64`, `manylinux` or
   `tar.gz` for this version means stop.
5. Compiles every `.py` with Python 3.10 through `uv`; must print nothing.
6. Removes earlier `dist\autocua-X.Y.Z-*`.
7. `maturin build` compiles the one extension (every Rust part) and packs the wheel, with
   rustup's default host, which must be the GNU toolchain (`x86_64-pc-windows-gnu`, as
   `setup_windows.bat` sets it).
8. Opens the wheel: `AutoCua/agent_native.pyd` must be inside, no crate sources, and the Mac's
   two Agent screen sources inside (as on the Mac). Then the
   MinGW check: `objdump -p` on the `.pyd`, straight out of the wheel. The imported DLLs
   must be Windows DLLs plus `python3.dll`; any `lib*.dll` (`libgcc_s_seh-1.dll`,
   `libwinpthread-1.dll`, `libstdc++-6.dll`) means the module would not load on a PC without
   MinGW, so stop. Then installs the wheel into a throwaway venv and runs the Mac's import
   check on it (every Rust part, `llm_provider` included, the shared tools, the prompts). `twine check` reads the metadata.
9. `twine upload` with both cert settings (the `--cert` flag plus `REQUESTS_CA_BUNDLE`;
    twine 7's trusted-publishing probe ignores the flag). It asks for the PyPI token.

After:

```powershell
cd D:\AutoCua; $V=(Select-String -Path pyproject.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value; foreach ($i in 1..3) { ((Invoke-RestMethod "https://pypi.org/simple/autocua/?cb=$i$(Get-Random)" -Headers @{Accept='application/vnd.pypi.simple.v1+json'}).files.filename | Where-Object { $_ -like "autocua-$V-*" -or $_ -eq "autocua-$V.tar.gz" }) -join ', ' }
```

Expect, in at least one of the three answers, the `macosx` and the `win_amd64` wheels. Next:
Linux.

## 3. Linux laptop: the Linux wheel and the sdist, last

Checkout `~/Desktop/AutoCua`, venv `.venv`. One thing is different here: the extension is
built by `maturin build --zig`, which links against glibc 2.17 so the wheel is
`manylinux_2_17` (PyPI rejects a plain `linux_x86_64` wheel). `ziglang` comes from PyPI into
the venv; maturin finds zig as `python3 -m ziglang`, so the venv must be active.

Before, read-only:

```bash
cd ~/Desktop/AutoCua && git fetch -q origin && git status -sb && grep -m1 '^version' pyproject.toml && git log --oneline -1 && gh auth status
```

Expect `## main...origin/main`, a clean tree, the new version, and `Logged in to github.com
account FunctionFreak` (needed for the GitHub release afterwards, not for PyPI).

The one line (bash):

```bash
cd ~/Desktop/AutoCua && export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH" && source .venv/bin/activate && git checkout -q main && git pull --ff-only -q origin main && V=$(grep -m1 '^version' pyproject.toml | cut -d'"' -f2) && W="dist/autocua-$V-cp310-abi3-manylinux_2_17_x86_64.manylinux2014_x86_64.whl" && S="dist/autocua-$V.tar.gz" && echo "Releasing AutoCua $V from $(git rev-parse --short HEAD): the Linux wheel and the sdist, last" && { [ -z "$(git status --porcelain -uno -- . ':!autocua.py')" ] || { echo "STOP: uncommitted changes, commit them first"; git status --short -uno; false; }; } && { git ls-remote --exit-code --tags origin "v$V" >/dev/null || { echo "STOP: tag v$V is not on GitHub yet. The Mac pushes it first"; false; }; } && git fetch -q origin "+refs/tags/v$V:refs/tags/v$V" && { [ "$(git rev-parse "v$V^{commit}")" = "$(git rev-parse HEAD)" ] || { echo "STOP: main is not at tag v$V. Extra commits after the tag? See the failures table"; false; }; } && python -c "import json,sys,time,urllib.request as u; V,m=sys.argv[1],sys.argv[2]; f=set(); [f.update(x['filename'] for x in json.load(u.urlopen(u.Request('https://pypi.org/simple/autocua/?cb='+str(i)+str(time.time()),headers={'Accept':'application/vnd.pypi.simple.v1+json'}),timeout=30))['files'] if x['filename'].startswith('autocua-'+V+'-') or x['filename']=='autocua-'+V+'.tar.gz') for i in range(3)]; has=lambda s: any(s in n for n in f); need={'mac':[],'win':['macosx'],'linux':['macosx','win_amd64']}[m]; early={'mac':['macosx','win_amd64','manylinux','.tar.gz'],'win':['win_amd64','manylinux','.tar.gz'],'linux':['manylinux','.tar.gz']}[m]; print('PyPI already has for',V+':',', '.join(sorted(f)) or 'nothing'); miss=[s for s in need if not has(s)]; dup=[s for s in early if has(s)]; sys.exit('STOP: the '+', '.join(miss)+' wheel is not up yet, this machine goes after it (uploaded a minute ago? wait and run again)' if miss else 'STOP: '+', '.join(dup)+' already up for '+V+', nothing to upload here, or bump the version' if dup else 0)" "$V" linux && uv pip install -q 'maturin==1.15.0' 'ziglang==0.15.2' twine && uv run --no-project -p 3.10 python -m compileall -q AutoCua && mkdir -p dist && find dist -maxdepth 1 -name "autocua-$V*" -delete && maturin build --release --zig -o dist && maturin sdist -o dist && python -c "import sys,zipfile; n=zipfile.ZipFile(sys.argv[1]).namelist(); ext=sorted(x for x in n if x.endswith(('.so','.pyd'))); mac=['AutoCua/agent_screen/mac/'+x for x in ('Mac_CUA.rs','done_bar.rs')]; src=[x for x in n if (x.endswith('.rs') and not x.startswith('AutoCua/agent_screen/mac/')) or x.rsplit('/',1)[-1] in ('Cargo.toml','Cargo.lock')]; gone=[x for x in mac if x not in n]; print('extensions in the wheel:',', '.join(ext)); sys.exit('STOP: the wheel is missing AutoCua/agent_native. No module, no wheel' if not any(e.startswith('AutoCua/agent_native.') for e in ext) else 'STOP: crate sources are in the wheel: '+', '.join(src[:5]) if src else 'STOP: the Mac Agent screen sources are missing from the wheel: '+', '.join(gone) if gone else 0)" "$W" && rm -rf /tmp/autocua-verify && uv venv -q /tmp/autocua-verify && uv pip install -q --no-deps --python /tmp/autocua-verify/bin/python "$W" && (cd /tmp && /tmp/autocua-verify/bin/python -c "import AutoCua.browser.agent, AutoCua.android.agent, AutoCua, pathlib, sys; from AutoCua.coder import AgentService; from AutoCua.agent_native import computer, ios, mac, windows, linux, vault, universal_tool, web, memory_compression, agent_conversation, llm_provider, ai_browser; assert hasattr(AutoCua.agent_native, 'agent_screen') or sys.platform == 'darwin', 'the Agent screen (agent_screen) is missing from this wheel'; import AutoCua.universal_tool.shell, AutoCua.universal_tool.android_agent, AutoCua.universal_tool.browser_agent, AutoCua.universal_tool.web; q = [n for n in ('llm_manager', 'responses') if not hasattr(llm_provider, n)] + [x + '.' + y for x in ('anthropic', 'aws', 'cerebras', 'google', 'groq', 'hcompany', 'inco', 'ollama', 'openai', 'openrouter', 'perplexity', 'requesty', 'together', 'xindu') for y in ('view', 'service') if not hasattr(getattr(llm_provider, x, None), y)]; assert not q, 'llm_provider parts missing from the wheel: ' + ', '.join(q); b = pathlib.Path(AutoCua.__file__).parent; m = [f for f in ('coder/main/system_prompt.md', 'coder/main/planner/planner.md', 'coder/subagent/system_prompt.md', 'coder/subagent/workflow/workflow.md', 'coder/subagent/critic/critic.md', 'image_to_text/system_prompt.md', 'image_to_text/screen_prompt.md') if not (b / f).is_file()]; assert not m, 'prompts missing from the wheel: ' + ', '.join(m); print('every Rust part and the shared tools load from the wheel, prompts in place')") && rm -rf /tmp/autocua-verify && python -m twine check "$W" "$S" && python -m twine upload "$W" "$S"
```

What it does, in order:

1. Goes to the checkout, puts `uv` and `cargo` on PATH, then activates `.venv` so the venv
   stays first on PATH (its pinned `maturin` wins over any other copy).
2. `main`, fast-forwarded. Reads the version.
3. Stops if anything tracked is uncommitted (`autocua.py` ignored). Stops if tag `vX.Y.Z` is
   not on GitHub yet, fetches that one tag, and stops if `main` is not on it.
4. Asks PyPI three times. Both the `macosx` and the `win_amd64` wheel must be up; a
   `manylinux` wheel or a `tar.gz` for this version means stop.
5. Puts `maturin 1.15.0`, `ziglang 0.15.2` and `twine` in the venv (a no-op after the first
   time), then the Python 3.10 compile check; must print nothing.
6. Removes earlier `dist/autocua-X.Y.Z*`.
7. `maturin build --zig` compiles the one extension (every Rust part) against glibc 2.17
   and packs the wheel. `maturin sdist` makes the tarball. Between the two, maturin prints
   `error: manifest path 'Cargo.toml' does not exist`: that is noise, exit code 0, the sdist
   follows.
8. Opens the wheel: `AutoCua/agent_native` inside, no crate sources, and the Mac's two Agent
   screen sources inside (as on the Mac). Then installs the wheel
   into a throwaway venv and runs the Mac's import check on it. `twine check` on both files.
9. `twine upload` of the wheel and the sdist together. It asks for the PyPI token.

After, all four files must be listed:

```bash
cd ~/Desktop/AutoCua && V=$(grep -m1 '^version' pyproject.toml | cut -d'"' -f2) && for i in 1 2 3; do curl -s -H 'Accept: application/vnd.pypi.simple.v1+json' "https://pypi.org/simple/autocua/?cb=$RANDOM$i" | python3 -c "import sys,json;print(sorted(f['filename'] for f in json.load(sys.stdin)['files'] if f['filename'].startswith(('autocua-$V-','autocua-$V.tar'))))"; done
```

Then section 4.

## 4. After all four files: the GitHub release

PyPI and GitHub are independent. The release on the repo page is its own step, done from the
Linux laptop once PyPI lists all four files. Claude writes the release notes as text in chat
(what changed since the previous version, grouped: the desktop app, the agents, fixes; then
`pip install -U autocua`, which platforms get a prebuilt wheel, and the compare link
`https://github.com/ComputerUseAgent/AutoCua/compare/vPREV...vX.Y.Z`). The person saves them
to a file and creates the release themselves:

```bash
cd ~/Desktop/AutoCua && V=$(grep -m1 '^version' pyproject.toml | cut -d'"' -f2) && gh release create "v$V" -R ComputerUseAgent/AutoCua --verify-tag --latest --title "AutoCua v$V: <the two or three things that matter>" --notes-file ~/autocua-notes-$V.md && gh release view "v$V" -R ComputerUseAgent/AutoCua --json url,isDraft,isPrerelease
```

`--verify-tag` makes a missing tag an error instead of letting `gh` create one on `main`'s
tip. No assets: PyPI hosts the files, GitHub adds the source zip itself. Notes can be fixed
later with `gh release edit "v$V" -R ComputerUseAgent/AutoCua --notes-file ...`.

## 5. Optional: prove the published package works

A throwaway venv outside the repo (inside the repo `import AutoCua` would resolve to the
checkout and prove nothing). Everything must import without a `Building...` line: that
line would mean pip got the sdist, not a wheel.

```bash
cd ~ && uv venv -q ~/autocua-verify && UV_LINK_MODE=copy uv pip install -q --python ~/autocua-verify/bin/python "autocua==$(grep -m1 '^version' ~/Desktop/AutoCua/pyproject.toml | cut -d'"' -f2)" && ~/autocua-verify/bin/python -c "import AutoCua.browser.agent, AutoCua.android.agent, AutoCua, pathlib, sys; from AutoCua.coder import AgentService; from AutoCua.agent_native import computer, ios, mac, windows, linux, vault, universal_tool, web, memory_compression, agent_conversation, llm_provider, ai_browser; assert hasattr(AutoCua.agent_native, 'agent_screen') or sys.platform == 'darwin', 'the Agent screen (agent_screen) is missing from this wheel'; import AutoCua.universal_tool.shell, AutoCua.universal_tool.android_agent, AutoCua.universal_tool.browser_agent, AutoCua.universal_tool.web; q = [n for n in ('llm_manager', 'responses') if not hasattr(llm_provider, n)] + [x + '.' + y for x in ('anthropic', 'aws', 'cerebras', 'google', 'groq', 'hcompany', 'inco', 'ollama', 'openai', 'openrouter', 'perplexity', 'requesty', 'together', 'xindu') for y in ('view', 'service') if not hasattr(getattr(llm_provider, x, None), y)]; assert not q, 'llm_provider parts missing from the wheel: ' + ', '.join(q); b = pathlib.Path(AutoCua.__file__).parent; m = [f for f in ('coder/main/system_prompt.md', 'coder/main/planner/planner.md', 'coder/subagent/system_prompt.md', 'coder/subagent/workflow/workflow.md', 'coder/subagent/critic/critic.md', 'image_to_text/system_prompt.md', 'image_to_text/screen_prompt.md') if not (b / f).is_file()]; assert not m, 'prompts missing from the wheel: ' + ', '.join(m); print('every Rust part and the shared tools OK, prompts in place')"; rm -rf ~/autocua-verify
```

```powershell
cd $env:TEMP; uv venv -q autocua-verify; $V=(Select-String -Path D:\AutoCua\pyproject.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value; uv pip install -q --python autocua-verify\Scripts\python.exe "autocua==$V"; .\autocua-verify\Scripts\python.exe -c "import AutoCua.browser.agent, AutoCua.android.agent, AutoCua, pathlib, sys; from AutoCua.coder import AgentService; from AutoCua.agent_native import computer, ios, mac, windows, linux, vault, universal_tool, web, memory_compression, agent_conversation, llm_provider, ai_browser; assert hasattr(AutoCua.agent_native, 'agent_screen') or sys.platform == 'darwin', 'the Agent screen (agent_screen) is missing from this wheel'; import AutoCua.universal_tool.shell, AutoCua.universal_tool.android_agent, AutoCua.universal_tool.browser_agent, AutoCua.universal_tool.web; q = [n for n in ('llm_manager', 'responses') if not hasattr(llm_provider, n)] + [x + '.' + y for x in ('anthropic', 'aws', 'cerebras', 'google', 'groq', 'hcompany', 'inco', 'ollama', 'openai', 'openrouter', 'perplexity', 'requesty', 'together', 'xindu') for y in ('view', 'service') if not hasattr(getattr(llm_provider, x, None), y)]; assert not q, 'llm_provider parts missing from the wheel: ' + ', '.join(q); b = pathlib.Path(AutoCua.__file__).parent; m = [f for f in ('coder/main/system_prompt.md', 'coder/main/planner/planner.md', 'coder/subagent/system_prompt.md', 'coder/subagent/workflow/workflow.md', 'coder/subagent/critic/critic.md', 'image_to_text/system_prompt.md', 'image_to_text/screen_prompt.md') if not (b / f).is_file()]; assert not m, 'prompts missing from the wheel: ' + ', '.join(m); print('every Rust part and the shared tools OK, prompts in place')"; Remove-Item -Recurse -Force autocua-verify
```

## 6. Noise you can ignore

| Output | Meaning |
|---|---|
| `error: manifest path 'Cargo.toml' does not exist` between the wheel and the sdist (Linux) | maturin probing the repo root before using `manifest-path`. Exit code 0; the sdist builds right after. |
| `warning: linker stderr: ignoring deprecated linker optimization setting '1'` | zig's linker. The `.so` is fine. |
| `warning: manifest has no description, license, ...` | the Rust crate's metadata, not the Python package's. |
| `WARNING This environment is not supported for trusted publishing` | expected: the upload uses a token. The token prompt follows. |
| `Building the Rust parts (the browser, Android, coder, computer-use and iPhone agents, ...) (first run, ~1 min)...` | must not appear in any line: maturin builds the extension, nothing else does. In the section 5 install test it would mean pip got the sdist, not a wheel. |
| the prompt stays `(auto-cua)` | correct: everything runs in the project venv. |

## 7. Real failures

| Symptom | Fix |
|---|---|
| `STOP: ... wheel is not up yet` right after the previous machine uploaded | the index cache. Wait a minute, run the same line again. |
| `STOP: ... already up` | that file is on PyPI forever. If this machine already uploaded, move to the next machine. If a wrong file went up, bump the version and redo all three machines. |
| `STOP: manylinux already up` (Linux) while the after check lists three files and no `.tar.gz` | the wheel went up and the sdist did not (twine sends them one after the other). Upload the sdist alone, in the venv, from `~/Desktop/AutoCua`: `python -m twine upload "dist/autocua-X.Y.Z.tar.gz"`. The file is still in `dist/`. |
| `STOP: uncommitted changes` | commit them (the person), or stash them, then run again. |
| `Your local changes to the following files would be overwritten by merge: main.py` | `main.py` became `autocua.py` in 4.2.0 and this machine still has your edits in the old file. Copy the lines you want to keep, then `git checkout main.py` and run the line again. |
| `... would be overwritten by checkout: autocua.py` (Mac) | your edits in `autocua.py` are in the way of `git checkout main`. `git stash push autocua.py`, run the line, then go back to your branch and `git stash pop`. |
| `STOP: tag vX.Y.Z is not on GitHub yet` (Windows, Linux) | the Mac line has not finished: it pushes the tag right before its upload. Run the Mac first. |
| `STOP: main is not at tag vX.Y.Z` (Windows, Linux) | `main` moved past the tag. Compare `git log --oneline -3` with `git rev-parse vX.Y.Z`. Extra commits after the tag: check out the tag (`git checkout vX.Y.Z`), run the line without its `git checkout`/`git pull` steps, and `git checkout main` afterwards. Never `git fetch --tags`: it fails on any stale local tag; the line fetches only the one tag it needs. |
| `STOP: tag vX.Y.Z points at another commit` (Mac) | a failed earlier run tagged an older commit. `git tag -f vX.Y.Z && git push -f origin vX.Y.Z`, then run the line again. Safe while nothing of this version is on PyPI. |
| `STOP: the wheel is missing AutoCua/agent_native` | maturin did not put the extension in. `[tool.maturin]` in `pyproject.toml` must say `manifest-path = "AutoCua/Cargo.toml"` and `module-name = "AutoCua.agent_native"`. Look at maturin's output. |
| `STOP: crate sources are in the wheel` | `exclude` in `pyproject.toml` lost a line: every `.rs`, `Cargo.toml` and `Cargo.lock` stays out of the wheels (the sdist keeps them), except the Mac's Agent screen sources in `AutoCua/agent_screen/mac/`. `AutoCua/agent_screen/windows/**/*.rs` and `AutoCua/ai_browser/**/*.rs` are two of those lines. |
| `STOP: the Mac Agent screen sources are missing from the wheel` (Windows: `STOPPED: the wheel is missing AutoCua/agent_native or the Mac Agent screen sources (...)`) | `exclude` in `pyproject.toml` covers `AutoCua/agent_screen/mac/*.rs` again (for example `AutoCua/agent_screen/**/*.rs`). Only `AutoCua/agent_screen/windows/**/*.rs` and `AutoCua/agent_screen/linux/**/*.rs` belong there: the app builds `Mac_CUA.rs` and `done_bar.rs` with `rustc` on the user's Mac, so a wheel without them has no Agent screen on a Mac. |
| `STOPPED: a MinGW runtime DLL is imported` (Windows) | a crate pulled in C++ or GCC runtime code. Do not upload. Find the crate (`cargo tree` in `AutoCua/`) and remove or replace it. |
| `File already exists` from twine | PyPI already holds that file name. Run the after check: if it lists this machine's own wheel, the earlier upload went through and the index was late. Nothing is wrong, go to the next machine. Only if a wrong file is up, bump the version and redo all three machines. |
| `403 Forbidden` from twine | the token does not cover `autocua`. Use a token scoped to the `autocua` project, or an account-wide one. |
| `CERTIFICATE_VERIFY_FAILED` from twine (Windows) | the cert bundle is missing or stale. Regenerate it from `D:\AutoCua` in the venv: `python -c "import ssl,certifi,pathlib; o=pathlib.Path('.certs/windows-ca-bundle.pem'); o.parent.mkdir(exist_ok=True); p=[pathlib.Path(certifi.where()).read_text(encoding='utf-8')]+[ssl.DER_cert_to_PEM_cert(d) for s in ('ROOT','CA') for d,e,_ in ssl.enum_certificates(s) if e=='x509_asn']; o.write_text('\n'.join(p),encoding='utf-8')"`, then run the line again. |
| `No module named maturin` or `twine` (Windows) | `python -m pip install --cert .certs\windows-ca-bundle.pem "maturin==1.15.0" twine` inside the venv. Mac and Linux install them in the line. |
| `uv: command not found` | `~/.local/bin` is not there: the setup script installs uv (`curl -LsSf https://astral.sh/uv/install.sh \| sh`). On Windows: `winget install astral-sh.uv`. |
| `cargo: command not found` | Rust is missing: run the setup script for that OS (`setup_mac.sh`, `setup_linux.sh`, `setup_windows.bat`). |
| `Failed to run rustc to get the host target`, empty stderr (Windows) | Smart App Control blocks Rust's unsigned `std-*.dll`. Windows Security, App & browser control, Smart App Control: Off. |
| `linker 'link.exe' not found` (Windows) | rustup's default host is MSVC. `rustup set default-host x86_64-pc-windows-gnu`, or run `setup_windows.bat`, which sets it. |
| `unsupported platform tag 'linux_x86_64'` | the module was built without `--zig`. The line has it; `ziglang` must be in the active venv. |
| `git pull --ff-only` refuses (`Not possible to fast-forward`) | the local branch diverged from `origin`. Per the git rules, reset it: `git reset --hard origin/main` (after making sure nothing local is lost), never merge. |
| `git push` asks for a username or fails with 401 (Mac) | GitHub login lapsed on that machine. `gh auth login --hostname github.com --git-protocol https --web` then `gh auth setup-git`, or sign in again in the credential helper. |
| Windows or Mac wheel cannot be released this version | the lines do not allow a skipped machine (Linux waits for both other wheels). Bump the version and start again from the Mac. |
| a stray character in front of a pasted command | paste artifact. Paste again. |

## Release log

| Version | Mac | Windows | Linux + sdist | Note |
|---|---|---|---|---|
| 0.1.5 | up | up | up | last version without the Android agent in the wheel; built with the old per-machine notes |
| 0.1.6 | up | up | up | first version with both agents prebuilt; first run of the one lines above |
| 0.1.7 | up | up | up | |
| 0.1.8 | up | up | up | |
| 0.1.9 | up | up | up | |
| 0.2.0 | up | up | up | last release before most of the Rust moves (built from f104c6d) |
| 3.0.0 | up | up | up | 2026-11-15, tag on 285ddce: first with `llm_provider` (the LLM manager and all twelve providers) in Rust |
| 3.1.0 | up | up | up | 2026-11-27, tag on 4d15045: first with the Agent screen's code (then `AutoCua/CUA_Sandbox`) |
| 3.2.0 | up | up | up | 2026-12-02, tag on a780736 |
| 4.0.0 | up | up | up | 2026-12-16, tag on e03845e: first with the AI Browser app (`ai_browser`) and the Agent screen under its new name (`agent_screen`), and the first whose wheels carry the Mac's Agent screen sources |
| 4.1.0 | up | up | up | 2026-12-21, tag on 0e6e1b3: first with the Linux Agent screen (`agent_screen/linux`, in the Linux wheel's `agent_native`) |
| next | | | | `pyproject.toml` says 4.2.0 (4.1.0 is taken). First with image to text (`image_to_text`) and with `autocua.py` in place of `main.py`. Merge the version change into `main` first (Step 0), and run the Windows and Linux pre-flight before the Mac |
