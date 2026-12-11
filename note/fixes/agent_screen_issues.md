# Known issues: the Agent screen on a Mac

Found on 2026-12-11, when the element scan of the Agent screen and its own menu
bar were built (083ab2a and a1e5b3c): by the tests of that work and by two code
reviews, and issue 4 by the owner in a test picture. They get fixed one at a
time; a fixed one says so in its title and goes to the list at the end. So does
one that a check on a real run showed is not there.

All of them are on macOS. They are in the Agent screen's files (the program
`AutoCua/agent_screen/mac/Mac_CUA.rs` and its bridge
`AutoCua/agent_screen/mac/service.py`) and in the Mac scanner
`AutoCua/mac/tree/element.py`. The Agent screen on Windows has its own files and
was not looked at.

## The machine they were found on

- MacBook Air (Mac17,3), Apple M5, 16 GB
- macOS 27.0.1 (26A434)
- Your own screen: the built-in one, 1470 x 956 points at two pixels a point. Its
  menu bar is 33 points high.
- The Agent screen: 1470 x 956 points at one pixel a point. Its menu bar is 30
  points high.
- rustc 1.97.1, Python 3.13.14, PyObjC 12.2.2

Every issue says how it is known:

- **Seen on:** measured on that machine.
- **Not seen yet (from the code):** read in the code, not seen happen. Look at it
  on a real run before it is fixed.

Line numbers were refreshed on 2026-12-11 (after 9fdafec) and move as the files
change; search for the quoted code if a line no longer matches.

---

## The menu bar in the pictures

### 1. On the Agent screen itself, macOS still draws your app's menus
- **What happens:** macOS gives the Agent screen the menu bar of the app of
  yours that was in front when the Agent screen came on, and keeps it. An app of
  the agent never gets the bar, since it is never brought in front. Since a1e5b3c
  the program writes the right bar into every picture it takes, so the model's
  picture, the screen box and the big live view are right. The display itself is
  as before:
  - A macOS screenshot of that display still shows your app's menus.
  - On the display, your app's titles are where the picture shows the agent
    app's. A click at a title's place cannot open the agent app's menu.
- **Seen on:** macOS 27.0.1, MacBook Air M5. macOS drew "Electron File Edit View
  Window" (the AutoCua app) on the Agent screen, also while other apps of yours
  were in front and while apps of the agent had their windows there. The
  pictures had "Finder File Edit View Go Window Help".
- **Where:**
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:65](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L65): the note in the head of the file.
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:2258](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L2258): `put` writes the own bar into a picture.
- **Fix:** no way was found to make macOS draw an agent app's bar without
  bringing that app in front, and that would take your keyboard. So the click
  tool (not built yet) must not click in the top 30 points of a picture: it has
  to open a menu through Accessibility on the agent's app. That is not tried yet.

### 2. A written title sits up to about 3 points to the right of macOS's own
- **What happens:** in the pictures, each menu title starts a little further
  right than macOS would put it, more with each title. It is only the look of
  the picture: nothing clicks by these places.
- **Seen on:** macOS 27.0.1, MacBook Air M5, on the Agent screen's real bar.
  macOS had its five titles at 53.3, 127.2, 168.3, 211.7 and 260.9 points. The
  rule the program writes by puts the same titles at 54, 128, 170, 214 and 264:
  3.1 points off at the fifth.
- **Why:** the rule is the one of the strips macOS keeps of an app's menus (a
  title's width rounded up to a whole point, then 20 points). Written by it, the
  titles had the very pixels of those strips. On the display macOS does not
  round the width up. With the widths as they are, all five were 0.6 to 0.7
  points off, each by the same amount.
- **Where:**
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:2194](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L2194): `.ceil()` in `written` rounds the width up.
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:2077](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L2077): `BAR_NAME`, where the name starts.
- **Fix:** in `written`, take the width as it is and start the name 0.65 points
  earlier. This was measured on one bar only: check it on a second bar first.

### 3. Some bars are left as macOS draws them, and the pictures show your app's menus again
- **What happens:** the own bar is written only over a bar the numbers were
  measured for: 30 points high, see-through, with a gap of 30 points between
  your app's menus and the signs on the right. Any other bar is left as macOS
  drew it, so the picture shows your app's menus, as before a1e5b3c. The cases:
  - "its menu bar has a ground of its own"
  - "its menu bar is not 30 points high"
  - "your app's menus reach the signs on its right"
  - "macOS gave no picture of what is below the bar"

  The program writes the reason once on its stderr ("the Agent screen's pictures
  keep the menu bar as macOS draws it: ..."). The bridge keeps that line and
  shows it nowhere, so in the app nobody sees why.
- **Not seen yet (from the code).** The first and the third case were tested
  with made-up bars; the other two have no test. Which settings of macOS give
  such a bar was not tried: likely Reduce transparency or a menu bar background
  for the first, a large menu bar for the second.
- **Where:**
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:2307](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L2307): `renew`. Each case is one `return Err("...")` in it.
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:2281](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L2281): the line on stderr.
  - [AutoCua/agent_screen/mac/service.py:431](../../AutoCua/agent_screen/mac/service.py#L431): `_listen` keeps the program's lines for the words of an error only.
- **Fix:** switch the setting on, look at the real bar, and measure the numbers
  for it: the colour of its ground in place of the strip below the bar, and the
  line the letters stand on for a bar of another height. And show the reason in
  the app's log.

---

## The element scan of the Agent screen

### 4. The scan lists the elements of the apps behind the app in front (fixed 2026-12-11, see the end of this file)
- **What happens:** the scan of the Agent screen reads every app the agent
  started that has a window showing, not only the app in front. All their
  elements go into one tree, under the name of the app in front. With Brave in
  front of Calculator and TextEdit, Calculator's keys and TextEdit's toolbar are
  numbered and boxed too, as if they were Brave's. The rule is: the words the
  OCR reads may come from an app behind, an element never. The scan of your own
  screen keeps that rule: it reads the one app on top.
- **Seen on:** macOS 27.0.1, MacBook Air M5, in the test picture with Brave in
  front of Calculator and TextEdit on the Agent screen: boxes on Calculator's
  keys left of Brave's window, and on TextEdit's toolbar above it.
- **Where:**
  - [AutoCua/mac/tree/element.py:2689](../../AutoCua/mac/tree/element.py#L2689): `_agent_screen_prepare` keeps every app of the agent with a window there.
  - [AutoCua/mac/tree/element.py:2849](../../AutoCua/mac/tree/element.py#L2849): `_agent_screen_collect` walks them all.
  - [AutoCua/mac/tree/element.py:1300](../../AutoCua/mac/tree/element.py#L1300): `prepare_scan`, the scan of your own screen, takes the one app on top.
- **Fix:** in `_agent_screen_prepare`, keep only the app of the window in front.
  The OCR stays as it is.

### 5. A browser outside the list of 7 is scanned like a plain app (checked 2026-12-11: not there, see the end of this file)
- **Checked 2026-12-11: the page is not lost.** It is read without the switch
  too (see the end of this file). What follows is what the code made likely
  before that check; nothing was changed for it.
- **What happens:** a browser gives its whole page only with the
  `AXEnhancedUserInterface` switch on. On the Agent screen the scan sets it only
  on a browser of its list of 7 (Safari, Chrome, Edge, Arc, Brave, Opera,
  Firefox). The Agent screen starts more apps than that as browsers: any app
  built on the browser engine, such as Vivaldi, Chromium or Brave Beta. For one
  of those the switch is never set, so the scan gives its toolbar and the OCR
  lines, and most likely no element of the page. The scan of your own screen
  sets the switch on every app in front, so it does not have this.
- **Not seen yet (from the code).** No such browser is on that machine: of its
  91 apps, 3 pass the Agent screen's browser test (Brave, Chrome, Edge) and all
  3 are in the list.
- **Where:**
  - [AutoCua/mac/tree/element.py:138](../../AutoCua/mac/tree/element.py#L138): `BROWSER_BUNDLES`, the list.
  - [AutoCua/mac/tree/element.py:2678](../../AutoCua/mac/tree/element.py#L2678): `_agent_screen_is_browser` asks that list.
  - [AutoCua/mac/tree/element.py:2719](../../AutoCua/mac/tree/element.py#L2719): the switch, set `if app["is_browser"]`.
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:1027](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L1027): `is_browser`, the Agent screen's wider test.
- **Fix:** decide the switch alone by the test Mac_CUA.rs uses (the app holds
  `Contents/Frameworks/<its program> Framework.framework`). Leave
  `BROWSER_BUNDLES` as it is, so the scan of your own screen does not change. It
  needs one scan of such a browser on the Agent screen before it is called done.

### 6. An app that has ended stays in the list of apps the scan reads (fixed 2026-12-11, see the end of this file)
- **What happens:** the bridge's list of the apps started on the Agent screen
  only grows, and it lives as long as the app does, over all its runs. `pids()`
  gives every process id ever started. macOS can give the id of an ended app to
  a new process later. If that is an app of yours with a window on the Agent
  screen, the scan reads it as the agent's: its elements go into the tree, and a
  browser of the list gets the switch of issue 5 set. It is rare: the id has to
  come round, and the window has to lie there.
- **Not seen yet (from the code).**
- **Where:**
  - [AutoCua/agent_screen/mac/service.py:635](../../AutoCua/agent_screen/mac/service.py#L635): `launch` adds an id and nothing takes one out.
  - [AutoCua/agent_screen/mac/service.py:643](../../AutoCua/agent_screen/mac/service.py#L643): `pids`.
  - [AutoCua/mac/tree/element.py:2957](../../AutoCua/mac/tree/element.py#L2957): the scan takes the ids as they are.
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:771](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L771): the program keeps the moment a process was born with its id for this reason. The bridge does not.
- **Fix:** in `launch`, keep the app's start time with its id. In `pids()`, give
  only the ids whose process still has that start time
  (`NSRunningApplication.runningApplicationWithProcessIdentifier_(pid).launchDate()`).

### 7. The Agent screen's place is read once, at its start
- **What happens:** the program tells where the Agent screen is among the
  screens once, when it starts. The scan uses that rectangle to find the agent's
  windows, to cut the elements to the screen and to draw the boxes; the bridge
  uses it to draw the agent's mouse. When macOS lays the screens out again while
  the Agent screen is on (a monitor plugged in or out, the lid closed, the
  scaling changed), the Agent screen can move. Every later scan then looks at
  the old rectangle: no window of the agent there, so no elements under a
  picture full of apps, or boxes shifted by the move.
- **Not seen yet (from the code).**
- **Where:**
  - [AutoCua/agent_screen/mac/Mac_CUA.rs:2947](../../AutoCua/agent_screen/mac/Mac_CUA.rs#L2947): `serve` sends "place" once.
  - [AutoCua/agent_screen/mac/service.py:421](../../AutoCua/agent_screen/mac/service.py#L421): `_read` takes a "place" at any time.
  - [AutoCua/mac/tree/element.py:2954](../../AutoCua/mac/tree/element.py#L2954): the scan reads `self.agent_screen.place`.
- **Fix:** in `serve`, in the thread that sends the pictures, send "place" again
  when `CGDisplayBounds(display)` differs from the last one sent.

### 8. A button of a window that shows nothing is listed
- **What happens:** TextEdit keeps a window that shows nothing, 280 x 168
  points, with one button named "Siri Waveform Orb". On the Agent screen it lay
  over Calculator's keys. Since 083ab2a it no longer hides those keys, but the
  button itself is still listed: it gets a number, and a small box in the
  picture where nothing is drawn.
- **Seen on:** macOS 27.0.1, MacBook Air M5, with Calculator and TextEdit side
  by side on the Agent screen.
- **Where:**
  - [AutoCua/mac/tree/element.py:2815](../../AutoCua/mac/tree/element.py#L2815): `_agent_screen_cover`.
  - [AutoCua/mac/tree/element.py:2839](../../AutoCua/mac/tree/element.py#L2839): the elements of such a window are covered again, not dropped.
- **Fix:** drop the elements of a window that shows nothing.

---

## The element scan of your own screen

Older code in the same file. Both were found while the scan of the Agent screen
was built, and the scan of the Agent screen no longer has them.

### 9. In a terminal run, a browser started during the run is read as a plain app
- **What happens:** `_is_browser` looks an app up in macOS's list of running
  apps (`NSWorkspace.runningApplications()`). macOS renews that list only while
  the main thread's run loop runs. A terminal run has no run loop there, so an
  app started after the list was first read does not come into it. A browser
  started during such a run is then read as a plain app: no wait for its page to
  load, and none of the scan's rules for a browser. In the app it works: its
  main loop runs.
- **Seen on:** macOS 27.0.1, MacBook Air M5, the list only: in a terminal run an
  app started later was not in the list for 5 s, and asked for by its process id
  it was there at once. What that does to a scan of your own screen is from the
  code.
- **Where:**
  - [AutoCua/mac/tree/element.py:436](../../AutoCua/mac/tree/element.py#L436): `_pid_to_bundle` reads the list.
  - [AutoCua/mac/tree/element.py:445](../../AutoCua/mac/tree/element.py#L445): `_is_browser`.
  - Four more places of the file read the same list (lines 827, 1093, 1180 and 1259). They were not looked at.
- **Fix:** in `_pid_to_bundle`, ask for the one process:
  `NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)`, as
  `_agent_screen_is_browser` does.

### 10. A window that shows nothing can hide the elements under it
- **What happens:** the cover pass counts every window of macOS's list as a
  cover, by its frame. A window that shows nothing is in that list too (the
  TextEdit one of issue 8). When it lies over the app that is scanned, the
  elements under it are dropped.
- **Seen on:** macOS 27.0.1, MacBook Air M5, on the Agent screen only, before
  083ab2a: the pass dropped Calculator's 8, 9, multiply and divide keys. On your
  own screen it is from the code: the pass is the same one.
- **Where:**
  - [AutoCua/mac/tree/element.py:892](../../AutoCua/mac/tree/element.py#L892): `_build_full_occluder_stack` lists the windows.
  - [AutoCua/mac/tree/element.py:930](../../AutoCua/mac/tree/element.py#L930): `_apply_window_occlusion`, the pass.
  - [AutoCua/mac/tree/element.py:2741](../../AutoCua/mac/tree/element.py#L2741): `_agent_screen_shows_nothing`, how the scan of the Agent screen leaves such a window out.
- **Fix:** leave such a window out of the pass on your own screen too, with the
  same test.

---

## Not tested yet

- **A sheet and a menu in the scan's tests.**
- **An Agent screen with two pixels a point** (`--retina`; the app does not use
  it). The titles were checked against strips of the Retina screen, whose bar is
  33 points high. A bar 30 points high at two pixels a point was never seen, so
  the line its letters stand on is taken from the bar at one pixel a point.
- **The scan's two older test scripts, after the review fixes and the fix of
  issue 4.** They ran before (29 and 32 checks, with Calculator, TextEdit and
  Notes). They check the old rule of issue 4 in places, so they were not run
  again; the new test below ran in their place.

---

## Tested since this list was written

- **A real app on an Agent screen of this build**: 2026-12-11, on a test Agent
  screen. With no app on it the picture's bar was Finder's, with Calculator
  started it was Calculator's, and Finder's again when Calculator ended. Brave
  and TextEdit in front got their own menus too.
- **The scan on a real Agent screen, after its review fixes**: 2026-12-11, 22
  checks with Brave, TextEdit and Calculator, in both start orders: which app
  is read, Calculator's keys, your front app unchanged, everything ended.
- **A browser outside the list of 7 (issue 5): not there.** 2026-12-11, on a
  test Agent screen (macOS 27.0.1, MacBook Air M5). No such browser is on that
  machine, so Brave stood in for one: the test took it off the list, in its own
  process only. The scan left the `AXEnhancedUserInterface` switch off (off
  before the scan and after it), and the page was read all the same: 357
  elements, 297 of them in the page, in the first scan and in the second. With
  Brave on the list: 124 elements, 97 in the page, because the rules for a
  browser leave out the plain text and the groups. So no element of the page is
  lost, and nothing was changed. What is left is the same on your own screen: a
  browser outside the list is read by the rules of a plain app, so it gives
  more elements, and the scan does not wait for its page to load. An app built
  on the browser engine that is no browser (an Electron app) cannot be started
  on the Agent screen, so the question is only about browsers.

---

## Fixed since this list was written

- **The scan listed the elements of the apps behind the app in front (issue
  4)**: fixed 2026-12-11 in 9c4ad09. `_agent_screen_prepare` keeps one app, the
  agent's app
  in front, as the scan of your own screen reads the app on top. Seen on a test
  Agent screen (macOS 27.0.1, MacBook Air M5) with Brave in front of Calculator
  and TextEdit. Before: 126 elements of Brave, 14 of Calculator, 21 of TextEdit.
  After: 125 of Brave and none of the others. The words of the apps behind
  still come from the OCR.
- **An app that had ended stayed in the list of apps the scan reads (issue
  6)**: fixed 2026-12-11 in 9fdafec. The program takes a second order, `apps`,
  and answers with the process ids of the apps it started that still run. It
  knows an app by its id and the moment it was born, so a later process that
  macOS gave an ended app's id is not one of them. The bridge's `pids()` asks
  the program in place of its own list, which only grows. The fix first
  written above (the start time kept in the bridge) was not used: the program
  had the check already. Seen on a test Agent screen (macOS 27.0.1, MacBook Air
  M5) with Calculator and TextEdit. Before: the ended Calculator's id was still
  given, and so was the id of a process the Agent screen never started, which
  the test put in the bridge's list. After: neither is given, and the scan
  reads TextEdit as before. `pids()` takes about 0.2 ms now. macOS giving an id
  out a second time cannot be made to happen in a test, so that process stood
  in for it. Not changed: `opened()`, the names for the app's live view, still
  asks only whether a process of that id is there.
