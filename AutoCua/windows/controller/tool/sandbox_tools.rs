// What the controller's tools do on the second desktop (AutoCua SB): typed text and keys with no
// keyboard of yours, the scan, the orders the sandbox carries for them, and the pieces the click,
// input and scroll tools will be built from.
//
// This file is no module of its own. The sandbox file, AutoCua/CUA_Sandbox/windows/Win_CUA.rs, only
// makes the sandbox: the desktop, the apps on it, its pictures and the thread that works there. It
// takes this file in at its end (include!), so the two are built as the one part of the app's Rust
// module that is AutoCua SB on Windows (AutoCua.agent_native.cua_sandbox), and this file uses the
// sandbox file's small helpers (`wide`, `quote`, `json_text`, the list of windows, `answers`,
// `is_app_window`). The tools of the Windows controller (AutoCua/windows/controller: service.py,
// hotkey/service.py, and the scanner in AutoCua/windows/tree/element.py) reach it through the orders
// of `Tools::order`, when AutoCua SB is picked.
//
// Input, with no mouse and no keyboard of yours: every message is sent or posted straight to a
// window of the second desktop. Real input (SendInput, the keyboard and mouse libraries) only
// reaches the desktop you see, so none of it is used here.

// What only the tools use of Windows. The sandbox file declares the rest.

const WM_CLOSE: u32 = 0x0010;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const CLSCTX_INPROC_SERVER: u32 = 1;

/// GUITHREADINFO: where a thread's windows have the keyboard focus.
#[repr(C)]
#[allow(dead_code)]
struct GuiThreadInfo {
    cb: u32,
    flags: u32,
    active: Handle,
    focus: Handle,
    capture: Handle,
    menu_owner: Handle,
    move_size: Handle,
    caret: Handle,
    caret_rect: Rect,
}

/// A GUID: the name of a COM class or interface.
#[repr(C)]
#[allow(dead_code)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

#[link(name = "user32")]
extern "system" {
    fn IsWindow(hwnd: Handle) -> i32;
    fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
    fn GetGUIThreadInfo(thread: u32, info: *mut GuiThreadInfo) -> i32;
    fn PostMessageW(hwnd: Handle, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
    fn VkKeyScanW(character: u16) -> i16;
    fn AttachThreadInput(attach: u32, to: u32, on: i32) -> i32;
    fn GetKeyboardState(state: *mut u8) -> i32;
    fn SetKeyboardState(state: *mut u8) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, len: *mut u32) -> i32;
    fn GetCurrentThreadId() -> u32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: *mut c_void, context: u32, interface: *const Guid,
                        object: *mut *mut c_void) -> i32;
}

#[link(name = "oleaut32")]
extern "system" {
    fn SysFreeString(text: *mut u16);
    fn SysStringLen(text: *mut u16) -> u32;
}

// ---------------------------------------------------------------- small helpers of the tools' own

fn sleep(seconds: f64) {
    thread::sleep(Duration::from_secs_f64(seconds.max(0.0).min(86400.0)));
}

/// The last part of a path: the file's name.
fn base_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

// ---------------------------------------------------------------- UI Automation, through COM by hand

const CLSID_CUIAUTOMATION: Guid =
    Guid { d1: 0xff48dba4, d2: 0x60ef, d3: 0x4201, d4: [0xaa, 0x87, 0x54, 0x10, 0x3e, 0xef, 0x59, 0x4e] };
const IID_IUIAUTOMATION: Guid =
    Guid { d1: 0x30cbe57d, d2: 0xd9d0, d3: 0x452a, d4: [0xab, 0x13, 0x7a, 0xc5, 0xac, 0x48, 0x25, 0xee] };

// The place of each method in its interface's table, counted from 0, as
// UIAutomationCore.dll's type library lists them. Places 0, 1 and 2 are
// every COM object's QueryInterface, AddRef and Release.
const RELEASE: usize = 2;
// IUIAutomation
const UIA_ELEMENT_FROM_HANDLE: usize = 6;
const UIA_CREATE_CACHE_REQUEST: usize = 20;
const UIA_CREATE_TRUE_CONDITION: usize = 21;
// IUIAutomationElement
const EL_FIND_ALL: usize = 6;
const EL_FIND_ALL_BUILD_CACHE: usize = 8;
const EL_CACHED_CONTROL_TYPE: usize = 53;
const EL_CACHED_NAME: usize = 55;
const EL_CACHED_IS_KEYBOARD_FOCUSABLE: usize = 59;
const EL_CACHED_IS_OFFSCREEN: usize = 70;
const EL_CACHED_BOUNDING_RECTANGLE: usize = 75;
// IUIAutomationElementArray
const ARRAY_LENGTH: usize = 3;
const ARRAY_GET_ELEMENT: usize = 4;
// IUIAutomationCacheRequest
const CACHE_ADD_PROPERTY: usize = 3;

const TREE_SCOPE_DESCENDANTS: i32 = 4;
const UIA_RECT: i32 = 30001;
const UIA_TYPE: i32 = 30003;
const UIA_NAME: i32 = 30005;
const UIA_FOCUSABLE: i32 = 30009;
const UIA_OFFSCREEN: i32 = 30022;
const CLICKABLE: [i32; 13] =
    [50000, 50002, 50003, 50004, 50005, 50007, 50011, 50013, 50015, 50019, 50024, 50029, 50031];
const WHOLE_AREAS: [i32; 3] = [50030, 50032, 50033]; // Document, Window, Pane: not things to click

fn control_type(id: i32) -> &'static str {
    match id {
        50000 => "Button",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50027 => "Thumb",
        50028 => "DataGrid",
        50029 => "DataItem",
        50030 => "Document",
        50031 => "SplitButton",
        50032 => "Window",
        50033 => "Pane",
        50037 => "TitleBar",
        _ => "Other",
    }
}

/// A COM answer: an error when Windows says the call failed.
fn check(result: i32) -> Res<()> {
    if result < 0 { Err(format!("UI Automation error 0x{:08X}", result as u32)) } else { Ok(()) }
}

/// One COM object, given back to Windows when dropped. A COM object is a
/// pointer to a pointer to its table of methods, and every method takes the
/// object itself first.
struct Com(*mut c_void);

impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(RELEASE);
            release(self.0);
        }
    }
}

impl Com {
    /// The method at `place` in the object's table, as the function type the caller names.
    unsafe fn method<F: Copy>(&self, place: usize) -> F {
        let table = *(self.0 as *const *const *const c_void);
        std::mem::transmute_copy(&*table.add(place))
    }

    /// A method that takes nothing and gives one value back.
    unsafe fn get<T>(&self, place: usize) -> Res<T> {
        let call: unsafe extern "system" fn(*mut c_void, *mut T) -> i32 = self.method(place);
        let mut value: T = zeroed();
        check(call(self.0, &mut value))?;
        Ok(value)
    }

    /// A method that gives another object back.
    unsafe fn object(&self, place: usize) -> Res<Com> {
        let found: *mut c_void = self.get(place)?;
        if found.is_null() { Err("UI Automation gave no object back".to_string()) } else { Ok(Com(found)) }
    }

    /// A method that gives text back.
    unsafe fn text(&self, place: usize) -> Res<String> {
        let text: *mut u16 = self.get(place)?;
        if text.is_null() {
            return Ok(String::new());
        }
        let found = String::from_utf16_lossy(std::slice::from_raw_parts(text, SysStringLen(text) as usize));
        SysFreeString(text);
        Ok(found)
    }

    /// A method that takes nothing and gives nothing back.
    #[allow(dead_code)] // for the hands below
    unsafe fn call(&self, place: usize) -> Res<()> {
        let call: unsafe extern "system" fn(*mut c_void) -> i32 = self.method(place);
        check(call(self.0))
    }
}

/// UI Automation for the calling thread, which is already on the second desktop.
unsafe fn uia_client() -> Res<Com> {
    CoInitializeEx(null_mut(), 0); // COM for this thread only, multithreaded
    let mut uia = null_mut();
    check(CoCreateInstance(&CLSID_CUIAUTOMATION, null_mut(), CLSCTX_INPROC_SERVER, &IID_IUIAUTOMATION, &mut uia))?;
    if uia.is_null() {
        return Err("UI Automation did not start".to_string());
    }
    Ok(Com(uia))
}

/// The element that is a window.
unsafe fn element_from_handle(uia: &Com, hwnd: Handle) -> Res<Com> {
    let call: unsafe extern "system" fn(*mut c_void, Handle, *mut *mut c_void) -> i32 =
        uia.method(UIA_ELEMENT_FROM_HANDLE);
    let mut element = null_mut();
    check(call(uia.0, hwnd, &mut element))?;
    if element.is_null() { Err("no element for that window".to_string()) } else { Ok(Com(element)) }
}

/// Every element under `element` that meets `condition`. With `cache`, each
/// comes back with the properties the cache names already read.
unsafe fn find_all(element: &Com, scope: i32, condition: &Com, cache: Option<&Com>) -> Res<Vec<Com>> {
    let mut array: *mut c_void = null_mut();
    match cache {
        None => {
            let call: unsafe extern "system" fn(*mut c_void, i32, *mut c_void, *mut *mut c_void) -> i32 =
                element.method(EL_FIND_ALL);
            check(call(element.0, scope, condition.0, &mut array))?;
        }
        Some(cache) => {
            let call: unsafe extern "system" fn(*mut c_void, i32, *mut c_void, *mut c_void,
                                                *mut *mut c_void) -> i32 = element.method(EL_FIND_ALL_BUILD_CACHE);
            check(call(element.0, scope, condition.0, cache.0, &mut array))?;
        }
    }
    if array.is_null() {
        return Ok(Vec::new());
    }
    let array = Com(array);
    let count: i32 = array.get(ARRAY_LENGTH)?;
    let get: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32 = array.method(ARRAY_GET_ELEMENT);
    let mut found = Vec::new();
    for i in 0..count {
        let mut one = null_mut();
        check(get(array.0, i, &mut one))?;
        if !one.is_null() {
            found.push(Com(one));
        }
    }
    Ok(found)
}

// ---------------------------------------------------------------- the scan

/// One thing to click or type in, found by the scan of the whole desktop.
struct Found {
    kind: &'static str,
    name: String,
    place: [i32; 4],
    /// The top-level window it is in.
    window: usize,
}

/// The properties a scan reads, fetched with the elements in one call per
/// window.
unsafe fn scan_cache(uia: &Com) -> Res<Com> {
    let cache = uia.object(UIA_CREATE_CACHE_REQUEST)?;
    let add: unsafe extern "system" fn(*mut c_void, i32) -> i32 = cache.method(CACHE_ADD_PROPERTY);
    for property in [UIA_RECT, UIA_TYPE, UIA_NAME, UIA_FOCUSABLE, UIA_OFFSCREEN] {
        check(add(cache.0, property))?;
    }
    Ok(cache)
}

/// What UI Automation finds to click or type in, in `windows` (top first),
/// read once. What a window covers is dropped from the ones below it, and
/// one element is kept per place. Called from a thread on the second desktop.
unsafe fn find_elements(uia: &Com, every: &Com, cache: &Com, windows: &[usize]) -> Res<Vec<Found>> {
    let (mut items, mut places, mut above) = (Vec::new(), HashSet::new(), Vec::<Rect>::new());
    for &window in windows {
        let hwnd = window as Handle;
        if !answers(hwnd) {
            continue;
        }
        let mut w = Rect::default();
        GetWindowRect(hwnd, &mut w);
        let found = element_from_handle(uia, hwnd)
            .and_then(|element| find_all(&element, TREE_SCOPE_DESCENDANTS, every, Some(cache)));
        let found = match found {
            Ok(found) => found,
            Err(e) => {
                eprintln!("  could not read {}: {e}", quote(&class_of(hwnd)));
                Vec::new()
            }
        };
        for e in &found {
            let kind: i32 = e.get(EL_CACHED_CONTROL_TYPE)?;
            if e.get::<i32>(EL_CACHED_IS_OFFSCREEN)? != 0 || WHOLE_AREAS.contains(&kind) {
                continue;
            }
            if !CLICKABLE.contains(&kind) && e.get::<i32>(EL_CACHED_IS_KEYBOARD_FOCUSABLE)? == 0 {
                continue;
            }
            let r: Rect = e.get(EL_CACHED_BOUNDING_RECTANGLE)?;
            let place = [r.left.max(w.left), r.top.max(w.top), r.right.min(w.right), r.bottom.min(w.bottom)];
            let (cx, cy) = ((place[0] + place[2]).div_euclid(2), (place[1] + place[3]).div_euclid(2));
            if place[2] - place[0] < 4
                || place[3] - place[1] < 4
                || above.iter().any(|a| a.left <= cx && cx < a.right && a.top <= cy && cy < a.bottom)
            {
                continue;
            }
            if places.insert(place) {
                // one per place
                items.push(Found { kind: control_type(kind), name: e.text(EL_CACHED_NAME)?, place, window });
            }
        }
        above.push(w);
    }
    Ok(items)
}

/// A window: whose it is, its class and its title.
struct WindowInfo {
    pid: u32,
    class: String,
    title: String,
}

unsafe fn window_info(hwnd: Handle) -> WindowInfo {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    WindowInfo { pid, class: class_of(hwnd), title: title_of(hwnd) }
}

unsafe fn process_name(pid: u32) -> String {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return format!("pid {pid}");
    }
    let mut name = [0u16; 1024];
    let mut len = name.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, name.as_mut_ptr(), &mut len);
    CloseHandle(handle);
    if ok == 0 {
        return format!("pid {pid}");
    }
    base_name(&String::from_utf16_lossy(&name[..(len as usize).min(name.len())]))
}

/// The agent's scan of the second desktop, as JSON: the windows on show,
/// top first, and what UI Automation finds to click or type in, numbered
/// from 1. Boxes are in screen pixels. `seen` holds the windows of the scan
/// before: a window new since then is read again until two reads agree,
/// since Chromium (so WebView2 and Electron) builds its element tree only
/// when someone first asks.
unsafe fn device_scan(uia: &Com, every: &Com, cache: &Com, seen: &mut HashSet<usize>) -> Res<String> {
    let windows = visible_windows();
    let mut items = find_elements(uia, every, cache, &windows)?;
    if windows.iter().any(|w| !seen.contains(w)) {
        for _ in 0..3 {
            sleep(0.5);
            let again = find_elements(uia, every, cache, &windows)?;
            let same = again.len() == items.len();
            items = again;
            if same {
                break;
            }
        }
    }
    *seen = windows.iter().copied().collect();
    let mut json = String::from("{\"windows\":[");
    for (i, &hwnd) in windows.iter().enumerate() {
        let info = window_info(hwnd as Handle);
        let f = frame_of(hwnd as Handle);
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "{{\"hwnd\":{hwnd},\"pid\":{},\"exe\":{},\"class\":{},\"title\":{},\"box\":[{},{},{},{}]}}",
            info.pid, json_text(&process_name(info.pid)), json_text(&info.class), json_text(&info.title),
            f.left, f.top, f.right, f.bottom
        ));
    }
    json.push_str("],\"elements\":[");
    for (n, item) in items.iter().enumerate() {
        let [left, top, right, bottom] = item.place;
        if n > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "{{\"n\":{},\"kind\":{},\"name\":{},\"box\":[{left},{top},{right},{bottom}],\"window\":{}}}",
            n + 1, json_text(item.kind), json_text(&item.name), item.window
        ));
    }
    json.push_str("]}");
    Ok(json)
}

// ---------------------------------------------------------------- the keyboard: typewrite and hotkey

/// Where typed text and pressed keys go: the app window in front on the
/// second desktop, and inside it the window that has the keyboard focus (the
/// text area with the cursor). An app that names no focus gets them at its
/// own window. Gives back (the app's window, the window to send to).
unsafe fn key_target() -> Res<(Handle, Handle)> {
    let top = visible_windows()
        .into_iter()
        .map(|hwnd| hwnd as Handle)
        .find(|&hwnd| is_app_window(hwnd))
        .ok_or("no app is open in AutoCua SB to type in: open one first")?;
    // An app that is busy for a moment is waited for: one just opened by the call before is often still loading.
    let end = Instant::now() + PATIENCE;
    while !answers(top) {
        if IsWindow(top) == 0 || Instant::now() >= end {
            return Err(format!("{} does not answer", quote(&title_of(top))));
        }
        thread::sleep(Duration::from_millis(50));
    }
    let mut info: GuiThreadInfo = zeroed();
    info.cb = size_of::<GuiThreadInfo>() as u32;
    let thread = GetWindowThreadProcessId(top, null_mut());
    let focus = if GetGUIThreadInfo(thread, &mut info) != 0 && !info.focus.is_null() { info.focus } else { top };
    Ok((top, focus))
}

/// How long a busy app is waited for at one typed character or key before the
/// tool gives up on it.
const PATIENCE: Duration = Duration::from_secs(3);

/// One message SENT to `hwnd`: the call is back when the app has taken the
/// message to its end, so the next one cannot overtake it. False when the app
/// does not take it within PATIENCE (it hangs), or the window has gone.
///
/// Typed text goes this way, one character at a time, at the app's own speed
/// (Notepad: about 450 characters a second, measured). It was first posted,
/// all at once: the tool then returned while the app still read the text,
/// and 300 characters with a "ctrl+s" in the same turn left the text
/// scrambled and unsaved on Notepad (the shortcut's held Ctrl was set while
/// letters of the text were still being read, and its "s" came after Ctrl
/// had gone). Asking the app's thread for an answer after each posted
/// character did not help either: it answers long before it has read them.
unsafe fn send_in_turn(hwnd: Handle, message: u32, key: u32, word: isize) -> bool {
    let mut answer = 0usize;
    SendMessageTimeoutW(hwnd, message, key as usize, word, SMTO_ABORTIFHUNG, PATIENCE.as_millis() as u32, &mut answer) != 0
}

/// Time for the app to read what was POSTED to `hwnd`: its thread comes round
/// to its messages `turns` times, `gap` apart. A busy app is waited for, until
/// PATIENCE is over. False when it had not had its turns by then: what was
/// posted may still be unread. A window that has gone has read it (a key
/// that closes its own window).
unsafe fn read_out(hwnd: Handle, gap: Duration, turns: usize) -> bool {
    let end = Instant::now() + PATIENCE;
    let mut had = 0;
    while had < turns {
        if IsWindow(hwnd) == 0 {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(gap);
        if answers(hwnd) {
            had += 1;
        }
    }
    true
}

const KEY_TAB: u32 = 0x09;
const KEY_ENTER: u32 = 0x0D;
const KEY_ESC: u32 = 0x1B;
const KEY_DELETE: u32 = 0x2E;
const KEY_F4: u32 = 0x73;

/// typewrite: `text` typed into the app in front, where its cursor is.
///
/// A letter is one character message, the message a keyboard's typing ends
/// up as, SENT: the app has taken it before the next goes (send_in_turn).
///
/// A line end or a Tab is the key's own press, POSTED as the hotkey tool
/// posts a key, so the app's own loop makes of it what it makes of a real
/// press: a new line or a tab in a text area, the next field or the OK button
/// in a form. Then the app gets a moment to read it (read_out), and the rest
/// goes where the cursor is by then. Measured on a classic edit box and a
/// classic form, on Notepad besides: sent like the letters, the form did not
/// move to its next field and did not press OK; posted with no wait, the line
/// end landed after the letters that follow it; the character alone is no
/// line end for Notepad (three lines came out as one).
///
/// As JSON: the app's title and how many characters went.
unsafe fn device_type(text: &str) -> Res<String> {
    let (mut top, mut focus) = key_target()?;
    // A control character is no text: a keyboard makes one only from Ctrl and a letter, and an edit box reads it as
    // that shortcut (0x16 is Ctrl+V: it would paste the user's clipboard there). The line end and Tab stay.
    let units: Vec<u16> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r")
        .encode_utf16()
        .filter(|&unit| (unit >= 0x20 && unit != 0x7F) || unit as u32 == KEY_ENTER || unit as u32 == KEY_TAB)
        .collect();
    let total = units.len();
    for (at, &unit) in units.iter().enumerate() {
        let key = unit as u32;
        let a_key = key == KEY_ENTER || key == KEY_TAB;
        let taken = if a_key {
            let pressed = PostMessageW(focus, WM_KEYDOWN, key as usize, key_word(key, false, false, false)) != 0;
            PostMessageW(focus, WM_KEYUP, key as usize, key_word(key, false, false, true));
            // Not read in time: the letters after it would be read before it, so the typing stops here.
            pressed && read_out(focus, Duration::from_millis(10), 3)
        } else {
            send_in_turn(focus, WM_CHAR, key, 1)
        };
        let typed = at + usize::from(taken);
        if taken && typed == total {
            break;
        }
        if taken && a_key {
            // The press may have moved the cursor, or closed the window it was in.
            (top, focus) = key_target().map_err(|why| format!("{why}: {typed} of {total} characters were typed"))?;
        } else if !taken || IsWindow(focus) == 0 {
            let why = if IsWindow(focus) == 0 { "the place it was typed in has closed" } else { "the app stopped taking the text" };
            return Err(format!("{why}: {typed} of {total} characters were typed"));
        }
    }
    Ok(format!("{{\"window\":{},\"characters\":{total}}}", json_text(&title_of(top))))
}

/// A key combination as the hotkey tool writes it ("enter", "ctrl+s",
/// "ctrl+shift+s"): what is held, and the one key pressed.
struct Keys {
    ctrl: bool,
    shift: bool,
    alt: bool,
    /// The key's Windows code, and whether it is one of the keys a key
    /// message marks as extended (the arrows, Home, End, Delete and so on).
    key: u32,
    extended: bool,
}

/// A key's Windows code by its name, or by the one character it types on
/// this keyboard. The names are the ones the Windows tool's keyboard library
/// takes in Full control, written without spaces or underscores (read_keys
/// takes them out): "page up", "page_up" and "pageup" are one key.
unsafe fn key_code(name: &str) -> Option<(u32, bool)> {
    Some(match name {
        "enter" | "return" => (KEY_ENTER, false),
        "tab" => (KEY_TAB, false),
        "esc" | "escape" => (KEY_ESC, false),
        "backspace" => (0x08, false),
        "space" | "spacebar" => (0x20, false),
        "delete" | "del" => (KEY_DELETE, true),
        "insert" | "ins" => (0x2D, true),
        "home" => (0x24, true),
        "end" => (0x23, true),
        "pageup" | "pgup" => (0x21, true),
        "pagedown" | "pgdn" | "pgdown" => (0x22, true),
        "left" | "leftarrow" | "arrowleft" => (0x25, true),
        "up" | "uparrow" | "arrowup" => (0x26, true),
        "right" | "rightarrow" | "arrowright" => (0x27, true),
        "down" | "downarrow" | "arrowdown" => (0x28, true),
        "menu" | "apps" => (0x5D, true), // the key that opens the menu a right click opens
        "plus" => (0xBB, false),
        "minus" => (0xBD, false),
        _ => {
            if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                return (1..=24).contains(&number).then_some((0x6F + number, false));
            }
            // A sign by its word, then any key by the one character it types.
            let name = match name {
                "comma" => ",",
                "period" | "dot" => ".",
                "slash" => "/",
                "backslash" => "\\",
                "semicolon" => ";",
                "equal" | "equals" => "=",
                other => other,
            };
            let mut letters = name.encode_utf16();
            let (Some(letter), None) = (letters.next(), letters.next()) else { return None };
            // A letter or a digit key has a code of its own, the same on every keyboard: asked of the
            // keyboard's layout, "s" is no key at all on one with no Latin letters (Russian, Greek, Arabic).
            if let Some(sign) = char::from_u32(letter as u32).filter(char::is_ascii_alphanumeric) {
                return Some((sign.to_ascii_uppercase() as u32, false));
            }
            let found = VkKeyScanW(letter);
            if found == -1 {
                return None;
            }
            ((found as u16 & 0xFF) as u32, false)
        }
    })
}

/// What a shortcut that belongs to the user's own desktop is answered.
const USERS_OWN: &str = "acts on the user's own desktop: it cannot be pressed in AutoCua SB";

/// "ctrl+shift+s" read into what is held and the key pressed: at most three
/// keys, as the tool says, and exactly one that is not held. Letter case,
/// spaces and underscores do not count ("Ctrl + S", "page_up"). Refused, in
/// words:
///   - a Windows-key shortcut, and the ones Windows itself reads from the
///     user's keyboard for the user's own desktop (Alt+Tab, Alt+Esc,
///     Ctrl+Esc, Ctrl+Shift+Esc, Ctrl+Alt+Delete). Sent to an app as messages
///     they would do nothing, and the tool would call that a success;
///   - copy, cut and paste (Ctrl+C, Ctrl+X, Ctrl+V with or without more held,
///     Ctrl+Insert, Shift+Insert, Shift+Delete). Windows has one clipboard
///     for the whole session, the user's: a copy here would replace what
///     they copied, and a paste would put their own last copy (a password,
///     say) into the agent's app, where the next picture shows it to the
///     model.
unsafe fn read_keys(keys: &str) -> Res<Keys> {
    let wanted = keys.to_lowercase().replace(' ', "");
    let names: Vec<String> =
        wanted.split('+').map(|name| if name.chars().count() > 1 { name.replace('_', "") } else { name.to_string() }).collect();
    if wanted.is_empty() || names.iter().any(|name| name.is_empty()) {
        return Err(format!("{} is not a key or a combination", quote(keys)));
    }
    if names.len() > 3 {
        return Err(format!("Maximum 3 keys allowed, got {}", names.len()));
    }
    let mut read = Keys { ctrl: false, shift: false, alt: false, key: 0, extended: false };
    for name in &names {
        match name.as_str() {
            "ctrl" | "control" | "leftctrl" | "rightctrl" => read.ctrl = true,
            "shift" | "leftshift" | "rightshift" => read.shift = true,
            "alt" | "option" | "leftalt" | "rightalt" => read.alt = true,
            "win" | "windows" | "leftwindows" | "rightwindows" | "cmd" | "command" | "super" | "meta" => {
                return Err(format!("a Windows-key shortcut {USERS_OWN}"));
            }
            _ if read.key != 0 => return Err(format!("{} names two keys to press: one, with what is held", quote(keys))),
            name => {
                (read.key, read.extended) = key_code(name).ok_or(format!("{} is not a key this tool knows", quote(name)))?;
            }
        }
    }
    if read.key == 0 {
        return Err(format!("{} holds keys but presses none", quote(keys)));
    }
    if (read.alt && (read.key == KEY_TAB || read.key == KEY_ESC))
        || (read.ctrl && read.key == KEY_ESC)
        || (read.ctrl && read.alt && read.key == KEY_DELETE)
    {
        return Err(format!("{} is a shortcut Windows itself handles: it {USERS_OWN}", quote(&wanted)));
    }
    const KEY_INSERT: u32 = 0x2D;
    let letter = |key: char| read.key == key as u32; // a letter key's code is its capital letter
    if (read.ctrl && (letter('C') || letter('X') || letter('V')))
        || ((read.ctrl || read.shift) && read.key == KEY_INSERT)
        || (read.shift && !read.ctrl && !read.alt && read.key == KEY_DELETE)
    {
        return Err(format!(
            "{} would use the clipboard, and the clipboard is the user's own (AutoCua SB shares it with their desktop): it \
             cannot be pressed in AutoCua SB. To put a text somewhere, type it with typewrite.",
            quote(&wanted)
        ));
    }
    Ok(read)
}

/// The last word of a key message: one press, the key's place on the
/// keyboard, and the marks for an extended key, for Alt being held, and for
/// the key going up.
unsafe fn key_word(key: u32, extended: bool, alt: bool, up: bool) -> isize {
    let mut word = 1u32 | (MapVirtualKeyW(key, 0) & 0xFF) << 16;
    if extended {
        word |= 1 << 24;
    }
    if alt {
        word |= 1 << 29;
    }
    if up {
        word |= 3 << 30;
    }
    word as usize as isize
}

/// hotkey: one key, or one key with Ctrl, Shift or Alt held, pressed in the
/// app in front: the key messages a keyboard's press ends up as, posted to
/// the window that has the focus there, so the app's own loop makes of them
/// what it makes of a real press (its shortcuts, its menus, the next field
/// of a form).
///
/// An app asks Windows whether Ctrl, Shift or Alt is down when it reads a key
/// (that is how Ctrl+S is told from S). For the time of the press, this
/// thread shares its keyboard state with the app's (AttachThreadInput), says
/// there that the held keys are down (SetKeyboardState), and puts both back
/// once the app has had its turns at the press (read_out). Nothing else
/// waits in the app's line then: typed text is sent, not posted. That state
/// is the second desktop's alone: your own keyboard, and the apps on your
/// desktop, never see it.
///
/// Alt+F4 is done by its meaning, the window is asked to close. As JSON: the
/// app's title and the keys as read.
unsafe fn device_key(keys: &str) -> Res<String> {
    let read = read_keys(keys)?;
    let (top, focus) = key_target()?;
    let title = title_of(top);
    if read.alt && !read.ctrl && !read.shift && read.key == KEY_F4 {
        PostMessageW(top, WM_CLOSE, 0, 0);
        thread::sleep(Duration::from_millis(200));
        return Ok(format!("{{\"window\":{},\"keys\":\"alt+f4\"}}", json_text(&title)));
    }
    const CTRL: u32 = 0x11;
    const SHIFT: u32 = 0x10;
    const ALT: u32 = 0x12;
    let held: Vec<u32> =
        [(read.ctrl, CTRL), (read.shift, SHIFT), (read.alt, ALT)].iter().filter(|(on, _)| *on).map(|&(_, key)| key).collect();
    // With Alt held and Ctrl not, Windows names the messages "system" keys.
    let system = read.alt && !read.ctrl;
    let (down, up) = if system { (WM_SYSKEYDOWN, WM_SYSKEYUP) } else { (WM_KEYDOWN, WM_KEYUP) };

    let (me, theirs) = (GetCurrentThreadId(), GetWindowThreadProcessId(focus, null_mut()));
    let mut before = [0u8; 256];
    if !held.is_empty() {
        // Without the held keys set there, the key alone would be pressed: "ctrl+s" would type an s.
        if theirs == 0 || AttachThreadInput(me, theirs, 1) == 0 {
            return Err(format!("{} could not be pressed in {}: its held keys could not be set there", quote(keys), quote(&title)));
        }
        GetKeyboardState(before.as_mut_ptr());
        let mut now = before;
        for &key in &held {
            now[key as usize] |= 0x80;
            now[(key - 0x10) as usize * 2 + 0xA0] |= 0x80; // its left-hand key: 0xA0 Shift, 0xA2 Ctrl, 0xA4 Alt
        }
        SetKeyboardState(now.as_mut_ptr());
    }
    for &key in &held {
        PostMessageW(focus, if key == ALT { WM_SYSKEYDOWN } else { down }, key as usize, key_word(key, false, key == ALT, false));
    }
    PostMessageW(focus, down, read.key as usize, key_word(read.key, read.extended, system, false));
    PostMessageW(focus, up, read.key as usize, key_word(read.key, read.extended, system, true));
    for &key in held.iter().rev() {
        // A held key goes up as a plain key: Alt let go as a "system" key would open the app's menu.
        PostMessageW(focus, WM_KEYUP, key as usize, key_word(key, false, false, true));
    }
    // The app reads the press while the held keys still read as down: a turn for each message posted, and one more.
    let read_in_time = read_out(focus, Duration::from_millis(20), held.len() * 2 + 3);
    if !held.is_empty() {
        SetKeyboardState(before.as_mut_ptr());
        AttachThreadInput(me, theirs, 0);
    }
    if !read_in_time {
        let alone = if held.is_empty() { "" } else { ", and then as the key alone, without what was held" };
        return Err(format!("{} was busy and has not read {} yet: it may arrive late{alone}. Look before going on.", quote(&title), quote(keys)));
    }
    thread::sleep(Duration::from_millis(100)); // what the key set off has begun when the tool answers
    Ok(format!("{{\"window\":{},\"keys\":{}}}", json_text(&title), json_text(&keys.to_lowercase().replace(' ', ""))))
}

// ---------------------------------------------------------------- the tools' orders

/// What the tools' orders keep between two of them: UI Automation for the
/// second desktop's thread, and the windows the last scan saw (a window new
/// since then is read until two reads agree, see `device_scan`).
struct Tools {
    cache: Com,
    every: Com,
    uia: Com,
    seen: HashSet<usize>,
}

impl Tools {
    /// Call it on the thread that has joined the second desktop: UI Automation is made for that thread.
    unsafe fn new() -> Res<Tools> {
        let uia = uia_client()?;
        let every = uia.object(UIA_CREATE_TRUE_CONDITION)?;
        let cache = scan_cache(&uia)?;
        Ok(Tools { cache, every, uia, seen: HashSet::new() })
    }

    /// One order that is a tool's, with its answer: what was done, as JSON
    /// text, or why not. None for a line that is none of these orders.
    ///   scan           what there is to click or type in on the second
    ///                  desktop, and its windows. See `device_scan`.
    ///   type <text>    type a text into the app in front, where its cursor
    ///                  is. The text is the hexadecimal digits of its UTF-8
    ///                  bytes. See `device_type`.
    ///   key <keys>     press a key, or a key with Ctrl, Shift or Alt held
    ///                  ("enter", "ctrl+s"), in the app in front. See
    ///                  `device_key`.
    unsafe fn order(&mut self, line: &str) -> Option<Res<String>> {
        if line.trim() == "scan" {
            Some(device_scan(&self.uia, &self.every, &self.cache, &mut self.seen))
        } else if let Some(asked) = line.strip_prefix("type ") {
            Some(text_of_hex(asked).and_then(|text| device_type(&text)))
        } else if let Some(asked) = line.strip_prefix("key ") {
            Some(device_key(asked))
        } else {
            None
        }
    }
}

/// The text of an order: the hexadecimal digits of its UTF-8 bytes, so that
/// it stays on one line whatever is in it (as in the Mac's tools file).
fn text_of_hex(digits: &str) -> Res<String> {
    let digits = digits.trim();
    let wrong = || "the text of an order is the hexadecimal digits of its UTF-8 bytes".to_string();
    if !digits.is_ascii() || digits.len() % 2 != 0 {
        return Err(wrong());
    }
    let bytes: Result<Vec<u8>, _> = (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16)).collect();
    String::from_utf8(bytes.map_err(|_| wrong())?).map_err(|_| wrong())
}

// ---------------------------------------------------------------- hands: not wired to a tool yet

/// What the screen tools that come next are built from (left_click, input,
/// scroll): a click and a wheel turn sent as window
/// messages, and UI Automation's patterns (press, set a value, tick). Each
/// was measured on the second desktop while the sandbox file (Win_CUA.rs)
/// was a program of its own (Character Map: typed, clicked and scrolled with
/// the real mouse and keyboard untouched). No tool calls them yet, and no
/// order above takes them: open_app, typewrite and hotkey are the screen
/// tools that work in AutoCua SB so far (each has its AutoCua SB branch in
/// the tool's own file, under windows/controller).
#[allow(dead_code)]
mod hands {
    use super::*;

    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const MK_LBUTTON: usize = 0x0001;
    const CWP_SKIPINVISIBLE: u32 = 0x0001;
    const CWP_SKIPTRANSPARENT: u32 = 0x0004;

    #[link(name = "user32")]
    extern "system" {
        fn WindowFromPoint(point: Point) -> Handle;
        fn ChildWindowFromPointEx(hwnd: Handle, point: Point, flags: u32) -> Handle;
        fn ScreenToClient(hwnd: Handle, point: *mut Point) -> i32;
    }

    #[link(name = "oleaut32")]
    extern "system" {
        fn SysAllocString(text: *const u16) -> *mut u16;
    }

    fn lparam_point(x: i32, y: i32) -> isize {
        (((y as u16 as u32) << 16) | (x as u16 as u32)) as isize
    }

    /// The innermost window under a screen point of this thread's desktop.
    unsafe fn deepest_window_at(x: i32, y: i32) -> Handle {
        let mut hwnd = WindowFromPoint(Point { x, y });
        while !hwnd.is_null() {
            let mut local = Point { x, y };
            ScreenToClient(hwnd, &mut local);
            let child = ChildWindowFromPointEx(hwnd, local, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT);
            if child.is_null() || child == hwnd {
                break;
            }
            hwnd = child;
        }
        hwnd
    }

    /// A left click at a screen point, sent as messages to the window under
    /// it. For things UI Automation cannot press. The real cursor never moves.
    unsafe fn click_at(x: i32, y: i32) -> Handle {
        let hwnd = deepest_window_at(x, y);
        if !hwnd.is_null() {
            let mut local = Point { x, y };
            ScreenToClient(hwnd, &mut local);
            let lp = lparam_point(local.x, local.y);
            PostMessageW(hwnd, WM_MOUSEMOVE, 0, lp);
            PostMessageW(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, lp);
            PostMessageW(hwnd, WM_LBUTTONUP, 0, lp);
        }
        hwnd
    }

    /// Mouse-wheel scroll at a screen point, as a message (down when notches > 0).
    unsafe fn scroll_at(x: i32, y: i32, notches: i32) -> Handle {
        let hwnd = deepest_window_at(x, y);
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_MOUSEWHEEL, ((-120 * notches) as u16 as usize) << 16, lparam_point(x, y));
        }
        hwnd
    }

    const IID_VALUE_PATTERN: Guid =
        Guid { d1: 0xa94cd8b1, d2: 0x0844, d3: 0x4cd6, d4: [0x9d, 0x2d, 0x64, 0x05, 0x37, 0xab, 0x39, 0xe9] };
    const IID_INVOKE_PATTERN: Guid =
        Guid { d1: 0xfb377fbe, d2: 0x8ea6, d3: 0x46d5, d4: [0x9c, 0x73, 0x64, 0x99, 0x64, 0x2d, 0x30, 0x59] };
    const IID_TOGGLE_PATTERN: Guid =
        Guid { d1: 0x94cf8058, d2: 0x9b8d, d3: 0x4ab9, d4: [0x8b, 0xfd, 0x4c, 0xd0, 0xa3, 0x3c, 0x8c, 0x70] };

    // Places in the tables of IUIAutomation's own QueryInterface, an element's
    // GetCurrentPattern, and the value, invoke and toggle patterns.
    const QUERY_INTERFACE: usize = 0;
    const EL_GET_CURRENT_PATTERN: usize = 16;
    const VALUE_SET_VALUE: usize = 3;
    const VALUE_CURRENT_VALUE: usize = 4;
    const INVOKE_INVOKE: usize = 3;
    const TOGGLE_TOGGLE: usize = 3;
    const TOGGLE_CURRENT_STATE: usize = 4;
    const UIA_INVOKE: i32 = 10000;
    const UIA_VALUE: i32 = 10002;
    const UIA_TOGGLE: i32 = 10015;

    /// One of an element's patterns (what it can do: hold a value, be pressed,
    /// be ticked), as the interface `interface` names.
    unsafe fn pattern(element: &Com, id: i32, interface: &Guid) -> Res<Com> {
        let call: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32 =
            element.method(EL_GET_CURRENT_PATTERN);
        let mut unknown = null_mut();
        check(call(element.0, id, &mut unknown))?;
        if unknown.is_null() {
            return Err(format!("the element has no pattern {id}"));
        }
        let unknown = Com(unknown);
        let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            unknown.method(QUERY_INTERFACE);
        let mut typed = null_mut();
        check(query(unknown.0, interface, &mut typed))?;
        if typed.is_null() { Err(format!("the element has no pattern {id}")) } else { Ok(Com(typed)) }
    }

    /// Set a field's text through its value pattern.
    unsafe fn set_value(value: &Com, text: &str) -> Res<()> {
        let call: unsafe extern "system" fn(*mut c_void, *mut u16) -> i32 = value.method(VALUE_SET_VALUE);
        let text = wide(text);
        let bstr = SysAllocString(text.as_ptr());
        let result = call(value.0, bstr);
        SysFreeString(bstr);
        check(result)
    }
}
