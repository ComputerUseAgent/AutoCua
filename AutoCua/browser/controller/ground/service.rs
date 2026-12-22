//! Acting at a point: the tools that take coordinates instead of an [id].
//!
//! `ground_click` and `ground_drag` are for what a page draws by itself: a
//! spreadsheet's cells, the shapes of a board, a map. None of it is an element,
//! so the scan has no [id] for it, but the model sees it on the screenshot and
//! says where it is: x and y on a 0-1000 scale of that picture, the scale the
//! phones' ground_click takes. The rest is done here: the point is turned into
//! the page's own pixel, and the click, the typing or the drag happens there.
//!
//! Trusted input over the CDP session the browser side lends out, or through
//! AutoCuaBridge in extension mode (tools.js), as `click` and `input` do it:
//! the person's own mouse and keyboard are never touched.

use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use pyo3::prelude::*;
use serde_json::{json, Map, Value};

use crate::browser::agent::main_driver::view::py_str_of;
use crate::browser::connector::{Cdp, CdpFail, SResult, ScanErr, ScannerInner};
use crate::browser::controller::click::service::{press, refuse_web_store_link};
use crate::browser::controller::keyboard::service::{event, resolve};
use crate::browser::controller::service::{
    err, py_float_value, rect_for, scan_op, with_cursor, ActResult, ACTION_SETTLE_CAP_MS,
};

/// Both sides of the picture run from 0 to this, whatever its size.
const SCALE: f64 = 1000.0;

/// A drag is three short beats, about a third of a second in all, in both speeds.
/// Grab: the button is down and the mouse still. What is grabbed gets to see it was
/// grabbed, and fast mode's drawn arrow, which nothing waits for, gets to the point.
const GRAB_SECONDS: f64 = 0.12;
/// Carry: the way over, as long as the arrow's quick glide takes (glow.css
/// .AutoCua-cursor-quick), so that what is dragged stays under the arrow.
const CARRY_SECONDS: f64 = 0.12;
/// Drop: still again before the button goes up. A page that throws what is dragged on
/// (a map) sees a mouse at rest, and leaves it right there.
const DROP_SECONDS: f64 = 0.1;
/// One mouse move a frame, as a hand makes them.
const STEP_SECONDS: f64 = 0.016;
/// The first move of a drag (CSS px): past what a page takes for a shaky click,
/// and still on the thing that was grabbed.
const NUDGE_PX: f64 = 5.0;

/// How long a click gets to put the focus in a field, as for `input`.
const FOCUS_WAIT: Duration = Duration::from_millis(ACTION_SETTLE_CAP_MS);
/// The same on a canvas or a grid cell, which may take the keys with no field at all.
const DRAWN_WAIT: Duration = Duration::from_millis(250);
/// How long the first key typed into a cell gets to open the cell's editor, and a Tab or
/// Enter to put the focus where the rest goes.
const OPEN_WAIT: Duration = Duration::from_millis(200);
/// One frame of the page: between two looks at it, and after a key that leaves a cell.
const LOOK: Duration = Duration::from_millis(20);
/// How long a typing may take: this, and as much again for every 150 characters. A key is
/// a few milliseconds. The bridge waits longer (browser.rs bridge_timeout), so that nothing
/// is still typing when the next action comes.
const TYPE_LIMIT: Duration = Duration::from_secs(15);

/// Where typing would go, asked of the page. `op` "note", just before the click, keeps what
/// has the focus then; "ask", after it, answers:
///   "field"  a text field in plain sight took the click
///   "keys"   an editor that wants real key presses: the hidden one of a page that draws
///            itself, a date field, a role=textbox, another site's frame
///   "cell"   a grid cell, whose editor opens at the first key
///   "drawn"  a canvas is at the point and no field has the focus: the page may take the
///            keys itself. A PDF too: Chrome's viewer does not tell what in it has the focus
///   "!what"  nothing there takes text; `what` has the focus
/// A field in plain sight that had the focus before the click, away from the point, is not
/// what was clicked: typing would land in the wrong box. (On the empty part of its own box
/// is on it: an editor there is as high as its text.)
/// "next", while typing, asks only what has the focus now: "field", "keys", "!what" for a
/// button, a link and the like, which a key would press, "" for anything else.
const TYPING_GOES: &str = r#"(function (key, op, x, y) {
  function frame(e) { return e.tagName === 'IFRAME' || e.tagName === 'FRAME'; }
  function inside(e) { try { return frame(e) ? e.contentDocument : null; } catch (err) { return null; } }
  function clicked(e) {
    var px = x, py = y, w = e.ownerDocument.defaultView, f;
    while (w && w !== window && (f = w.frameElement)) {
      var o = f.getBoundingClientRect();
      px -= o.left + f.clientLeft; py -= o.top + f.clientTop;
      w = f.ownerDocument.defaultView;
    }
    var b = e.getBoundingClientRect();
    if (px >= b.left && px <= b.right && py >= b.top && py <= b.bottom) return true;
    var at = e.getRootNode().elementFromPoint(px, py);
    return !!at && at.contains(e);
  }
  function seen(e) {
    var b = e.getBoundingClientRect(), w = e.ownerDocument.defaultView;
    if (b.width < 30 || b.height < 8 || !e.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return false;
    var top = e.getRootNode().elementFromPoint(
      (Math.max(b.left, 0) + Math.min(b.right, w.innerWidth)) / 2, (Math.max(b.top, 0) + Math.min(b.bottom, w.innerHeight)) / 2);
    return !!top && (top === e || e.contains(top));
  }
  function under(root, px, py, been) {
    if (been.indexOf(root) >= 0 || been.length > 20) return '';
    been.push(root);
    var i, b, kind = '', all = root.querySelectorAll('canvas');
    for (i = 0; i < all.length; i++) {
      b = all[i].getBoundingClientRect();
      if (b.width > 40 && b.height > 20 && px >= b.left && px <= b.right && py >= b.top && py <= b.bottom) return 'drawn';
    }
    all = root.elementsFromPoint(px, py);
    for (i = 0; i < all.length && kind !== 'drawn'; i++) {
      if (all[i].closest('[role=gridcell],[role=grid] td,[role=treegrid] td')) kind = 'cell';
      var d = inside(all[i]);
      if (all[i].shadowRoot) kind = under(all[i].shadowRoot, px, py, been) || kind;
      if (!d) continue;
      b = all[i].getBoundingClientRect();
      kind = under(d, px - b.left - all[i].clientLeft, py - b.top - all[i].clientTop, been) || kind;
    }
    return kind;
  }
  var a = document.activeElement;
  for (var n = 0; a && n < 20; n++) {
    var d = inside(a), next = a.shadowRoot ? a.shadowRoot.activeElement : d ? d.activeElement : null;
    if (!next) break;
    a = next;
  }
  if (op === 'note') {
    Object.defineProperty(window, key, { value: a, configurable: true, writable: true });
    return '';
  }
  if (!a) return op === 'next' ? '' : under(document, x, y, []) || '!nothing';
  var t = a.tagName, ty = (a.getAttribute('type') || '').toLowerCase(), role = a.getAttribute('role') || '';
  if (op === 'ask' && (t === 'EMBED' || t === 'OBJECT' || a.ownerDocument.contentType === 'application/pdf')) return 'drawn';
  var button = t === 'INPUT' && /^(button|submit|reset|checkbox|radio|file|image|range|color)$/.test(ty);
  var field = !a.readOnly && (t === 'TEXTAREA' || a.isContentEditable === true || (t === 'INPUT' && !button && ty !== 'hidden'));
  var takes = field || frame(a) || !!a.editContext || (!a.readOnly && /^(textbox|searchbox|combobox|spinbutton)$/.test(role));
  var pressed = !takes && (button || /^(BUTTON|A|AREA|SELECT|SUMMARY)$/.test(t) ||
    /^(button|link|checkbox|radio|switch|tab|option|menuitem|menuitemcheckbox|menuitemradio)$/.test(role));
  var name = pressed ? (a.getAttribute('aria-label') || a.innerText || a.value || '').replace(/\s+/g, ' ').trim().slice(0, 30) : '';
  var what = '!' + t.toLowerCase() + (ty ? '[type=' + ty + ']' : role ? '[role=' + role + ']' : '') + (name ? ' "' + name + '"' : '');
  var plain = field && !/^(date|time|month|week|datetime-local)$/.test(ty);
  if (op === 'next') return takes ? (plain && seen(a) ? 'field' : 'keys') : pressed ? what : '';
  if (pressed && clicked(a)) return what;
  var kind = under(document, x, y, []);
  if (!takes) return kind || (role === 'gridcell' ? 'cell' : role === 'application' ? 'drawn' : what);
  var shown = seen(a);
  if (shown && a === window[key] && !clicked(a)) return what + ', which had it before this click and is not at that point';
  return plain && shown && !kind ? 'field' : 'keys';
})"#;

/// The page's pixel (CSS px) a point of the picture stands for; `size` is the picture's
/// (ScannerInner::picture_size). 1000 is the last pixel, not the one past it.
fn pixel(p: [f64; 2], size: [f64; 2]) -> [f64; 2] {
    let along = |v: f64, side: f64| (v / SCALE * side).round().clamp(0.0, (side - 1.0).max(0.0));
    [along(p[0], size[0]), along(p[1], size[1])]
}

/// The page's pixel for the point a call names in `fields`.
fn place(
    py: Python<'_>,
    scanner: &Arc<Mutex<ScannerInner>>,
    tool: &str,
    [fx, fy]: [&str; 2],
    [x, y]: [&Value; 2],
) -> ActResult<[f64; 2]> {
    let (Ok(px), Ok(py_)) = (py_float_value(x), py_float_value(y)) else {
        return err(format!(
            "{tool} needs a number in `{fx}` and in `{fy}`, got ({}, {})",
            py_str_of(x),
            py_str_of(y)
        ));
    };
    let p = [px, py_];
    if !p.iter().all(|v| (0.0..=SCALE).contains(v)) {
        return err(format!(
            "`{fx}` and `{fy}` go from 0 to 1000 across the screenshot, whatever its size in \
             pixels, got ({px}, {py_}): divide a pixel by the picture's width (or height) and \
             multiply by 1000"
        ));
    }
    match scan_op(py, scanner, |s| Ok(s.picture_size()))? {
        Some(size) => Ok(pixel(p, size)),
        None => err("there is no screenshot of this page to take the point from yet"),
    }
}

/// The rule `click` holds an [id] to, for a point: a link to the Chrome Web Store is not
/// pressed, whichever way it is aimed at.
fn refuse_store_link_at(
    py: Python<'_>,
    scanner: &Arc<Mutex<ScannerInner>>,
    elements: &Map<String, Value>,
    [x, y]: [f64; 2],
) -> ActResult<()> {
    let page = scan_op(py, scanner, |s| Ok(s.url.clone()))?;
    for idx in elements.keys().filter_map(|k| k.parse::<i64>().ok()) {
        let Ok([l, t, w, h]) = rect_for(elements, idx) else { continue };
        if x >= l && x <= l + w && y >= t && y <= t + h {
            refuse_web_store_link(elements, idx, &page)?;
        }
    }
    Ok(())
}

/// A Chrome that has been open since before an update runs the extension it started with,
/// which does not know these requests.
fn too_old(e: ScanErr) -> ScanErr {
    match e {
        ScanErr::Scanner(m) if m.contains("unknown request") => ScanErr::s(
            "this Chrome still runs an older AutoCua extension, which cannot do this: it can once \
             Chrome has been quit and opened again",
        ),
        e => e,
    }
}

// ------------------------------------------------------------------ ground_click

/// TYPING_GOES as one expression, for the pixel `at`. Its note has a name of its own next
/// to the watchdog's, which keeps what it noted for the rest of the batch.
fn typing_goes(op: &str, [x, y]: [f64; 2]) -> String {
    format!("{TYPING_GOES}({}, {}, {x}, {y})", json!(format!("{}t", super::super::view::watch_key())), json!(op))
}

fn ask(cdp: &mut Cdp, sess: &str, expression: &str) -> Option<String> {
    cdp.rpc("Runtime.evaluate", json!({"expression": expression, "returnByValue": true}), Some(sess), 5.0)
        .ok()?
        .get("result")?
        .get("value")?
        .as_str()
        .map(str::to_string)
}

/// Where a typing had to stop: how many characters went in before that, and what had the
/// focus then (TYPING_GOES "next"), or NO_EDITOR or TOO_LONG.
type Stop = Option<(usize, String)>;
const NO_EDITOR: &str = "no editor";
const TOO_LONG: &str = "too long";

/// Type `text` where the focus is: "\n" presses Enter and "\t" Tab. Into a "field" the rest
/// goes in whole, as `input` puts it (a field that redraws at every key loses some). Anywhere
/// else (`goes`, see TYPING_GOES) every character is a key press, and the first one in a cell
/// is given the time to open the cell's editor: the keys after it would be lost before that.
/// A Tab or Enter may leave for a button, where the rest would be lost and the next Enter
/// press it: the focus is looked at after each, and the typing stops where no text goes in.
/// Returns whether an editor, or a field, took it. tools.js toolsTypeText is the same.
fn type_text(
    cdp: &mut Cdp,
    sess: &str,
    at: [f64; 2],
    text: &str,
    goes: &str,
    limit: Duration,
) -> Result<(bool, Stop), CdpFail> {
    fn put(cdp: &mut Cdp, sess: &str, run: &mut String) -> Result<(), CdpFail> {
        if !run.is_empty() {
            cdp.rpc("Input.insertText", json!({"text": std::mem::take(run)}), Some(sess), 5.0)?;
        }
        Ok(())
    }
    let (question, started, form) = (typing_goes("next", at), Instant::now(), goes == "field");
    let chars: Vec<char> = text.chars().collect();
    // `first`: the next key is the first in its cell. `opens`: this page opens an editor at
    // all; one that takes the keys itself is waited for once.
    let (mut run, mut keys, mut first, mut opens) = (String::new(), !form, true, true);
    for (n, &c) in chars.iter().enumerate() {
        if started.elapsed() >= limit {
            put(cdp, sess, &mut run)?;
            return Ok((opens, Some((n, TOO_LONG.to_string()))));
        }
        let leaves = matches!(c, '\n' | '\r' | '\t');
        let key = match c {
            '\n' | '\r' => resolve("enter"),
            '\t' => resolve("tab"),
            ' ' if keys => resolve("space"),
            c if keys => resolve(&c.to_string()),
            _ => None,
        };
        let Some(key) = key else {
            run.push(c);
            continue;
        };
        put(cdp, sess, &mut run)?;
        event(cdp, sess, "keyDown", &key, 0)?;
        event(cdp, sess, "keyUp", &key, 0)?;
        let pressed = Instant::now();
        if leaves && n + 1 < chars.len() {
            if !form {
                sleep(LOOK);
            }
            loop {
                let now = ask(cdp, sess, &question).unwrap_or_else(|| NO_ANSWER.to_string());
                match now.as_str() {
                    // In a form the next field may want the other way: a date after a name.
                    "field" | "keys" if form => {
                        keys = now == "keys";
                        break;
                    }
                    "field" | "keys" => break,
                    // The next cell, or the page itself: its editor opens at the next key.
                    "" if !form => break,
                    _ if pressed.elapsed() >= OPEN_WAIT => return Ok((opens, Some((n + 1, now)))),
                    _ => sleep(LOOK),
                }
            }
        } else if keys && !leaves && first && opens {
            opens = loop {
                sleep(LOOK);
                if matches!(ask(cdp, sess, &question).as_deref(), Some("field" | "keys")) {
                    break true;
                }
                if pressed.elapsed() >= OPEN_WAIT {
                    break false;
                }
            };
            if !opens && goes != "drawn" {
                return Ok((opens, Some((n, NO_EDITOR.to_string()))));
            }
        }
        first = leaves;
    }
    put(cdp, sess, &mut run)?;
    Ok((opens, None))
}

/// The answer of a page that gave none.
const NO_ANSWER: &str = "!a page that did not answer";

/// Click `at` and type `text` there. Returns what took it: "drawn" when that was the page
/// itself, with no field or editor of its own; "!what" when nothing at the point takes text,
/// and nothing was typed: the keys would be the page's shortcuts. tools.js toolsWriteAt is
/// the same.
fn write_at(cdp: &mut Cdp, sess: &str, at: [f64; 2], text: &str, limit: Duration) -> Result<(String, Stop), CdpFail> {
    ask(cdp, sess, &typing_goes("note", at));
    press(cdp, sess, &[at[0], at[1], 0.0, 0.0], 0.0, 1)?;
    let (clicked, question) = (Instant::now(), typing_goes("ask", at));
    let goes = loop {
        let goes = ask(cdp, sess, &question).unwrap_or_else(|| NO_ANSWER.to_string());
        let wait = match goes.as_str() {
            "field" | "keys" => break goes,
            "cell" | "drawn" => DRAWN_WAIT,
            _ => FOCUS_WAIT,
        };
        if clicked.elapsed() >= wait {
            break goes;
        }
        sleep(LOOK);
    };
    if goes.starts_with('!') {
        return Ok((goes, None));
    }
    let (opened, stop) = type_text(cdp, sess, at, text, &goes, limit)?;
    Ok((if opened { "keys".to_string() } else { goes }, stop))
}

/// What the agent is told of a typing that had to stop: from where on the text is missing.
fn stopped(text: &str, (typed, why): (usize, String)) -> String {
    let mut rest: String = text.chars().skip(typed).take(40).collect();
    if text.chars().count() > typed + 40 {
        rest.push_str("...");
    }
    let why = match why.as_str() {
        NO_EDITOR => "its first key opened no editor in that cell, which may be read-only, or want a double click".to_string(),
        TOO_LONG => "the page takes the keys too slowly. The rest is still to be typed".to_string(),
        what => {
            let what = match what.trim_start_matches('!') {
                "" => "nothing that takes text",
                what => what,
            };
            format!("the Tab or Enter before it left the field, and the focus is now on {what}. Write the rest where it belongs")
        }
    };
    format!("clicked, but the typing stopped before {}: {why}", json!(rest))
}

/// Click the point (x, y) of the picture and, when there is `text`, type it there.
pub fn ground_click(
    py: Python<'_>,
    scanner: &Arc<Mutex<ScannerInner>>,
    x: &Value,
    y: &Value,
    text: &Value,
    elements: &Map<String, Value>,
) -> ActResult<Value> {
    let at = place(py, scanner, "ground_click", ["x", "y"], [x, y])?;
    refuse_store_link_at(py, scanner, elements, at)?;
    let text = if text.is_null() { String::new() } else { py_str_of(text).replace("\r\n", "\n") };
    let rect = [at[0], at[1], 0.0, 0.0];
    let (goes, stop) = {
        let text = text.clone();
        with_cursor(py, scanner, &rect, move |s| {
            if text.is_empty() {
                // Just the click, as `click` makes it.
                if s.bridged() {
                    s.bridge_call(json!({"type": "click", "rect": rect}))?;
                } else {
                    s.with_tab(|cdp, sess| press(cdp, sess, &rect, 0.0, 1))?;
                }
                return Ok((String::new(), None));
            }
            let limit = TYPE_LIMIT + TYPE_LIMIT * text.chars().count() as u32 / 150;
            if !s.bridged() {
                return s.with_tab(|cdp, sess| write_at(cdp, sess, at, &text, limit));
            }
            let ms = [DRAWN_WAIT, OPEN_WAIT, LOOK, limit].map(|d| d.as_millis() as u64);
            let r = s.bridge_call(json!({
                "type": "ground_click", "at": at, "text": text, "ms": ms,
                "note": typing_goes("note", at), "ask": typing_goes("ask", at), "next": typing_goes("next", at),
            }));
            let r = r.map_err(too_old)?;
            let said = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let stop = r.get("typed").and_then(Value::as_u64).map(|n| (n as usize, said("why")));
            Ok((said("goes"), stop))
        })?
    };
    if let Some(what) = goes.strip_prefix('!') {
        return err(format!(
            "clicked, but nothing typed: no text field took the focus there, it is on {what}. \
             Aim at the field itself, or open it for typing first"
        ));
    }
    if let Some(stop) = stop {
        return err(stopped(&text, stop));
    }
    let mut message = format!("clicked at ({}, {})", py_str_of(x), py_str_of(y));
    if !text.is_empty() {
        message.push_str(" and typed there");
    }
    if goes == "drawn" {
        message.push_str(
            "; no text field opened for it, so the keys went to the page itself: check the \
             screenshot that the text is in",
        );
    }
    Ok(json!({"status": "success", "tool": "ground_click", "x": x, "y": y, "text": text,
              "message": message}))
}

// ------------------------------------------------------------------- ground_drag

/// Hold the button at `from`, carry it to `to`, let it go there. The drawn arrow goes
/// along when there is one (`arrow`), pressed, on the same curve and for as long. However
/// it ends, the button is let go, where the mouse got to. tools.js toolsDrag is the same.
fn carry(cdp: &mut Cdp, sess: &str, from: [f64; 2], to: [f64; 2], arrow: bool) -> Result<(), CdpFail> {
    fn mouse(cdp: &mut Cdp, sess: &str, kind: &str, [x, y]: [f64; 2], down: bool) -> Result<(), CdpFail> {
        let mut p = json!({"type": kind, "x": x, "y": y, "buttons": if down { 1 } else { 0 }});
        if down || kind == "mouseReleased" {
            p["button"] = json!("left");
        }
        if kind != "mouseMoved" {
            p["clickCount"] = json!(1);
        }
        cdp.rpc("Input.dispatchMouseEvent", p, Some(sess), 5.0).map(|_| ())
    }
    // The drawn arrow is told and never waited for.
    let draw = |cdp: &mut Cdp, call: &str| {
        if arrow {
            let _ = cdp.send("Runtime.evaluate", json!({"expression": format!("window.{call}")}), Some(sess));
        }
    };
    let along = |k: f64| [from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k];
    let wait = |seconds: f64| sleep(Duration::from_secs_f64(seconds));

    mouse(cdp, sess, "mouseMoved", from, false)?;
    draw(cdp, "__AutoCuaCursorDown?.()");
    let mut at = from;
    let carried = (|| {
        mouse(cdp, sess, "mousePressed", from, true)?;
        wait(GRAB_SECONDS);
        let nudge = (NUDGE_PX / (to[0] - from[0]).hypot(to[1] - from[1])).min(0.5);
        at = along(nudge);
        mouse(cdp, sess, "mouseMoved", at, true)?;
        draw(cdp, &format!("__AutoCuaCursorTap?.({:.1},{:.1})", to[0], to[1]));
        let start = Instant::now();
        loop {
            let sent = Instant::now();
            let t = (start.elapsed().as_secs_f64() / CARRY_SECONDS).min(1.0);
            // The arrow's own curve, a cubic ease-out: quick off the mark, slow into the drop.
            at = along((1.0 - (1.0 - t).powi(3)).max(nudge));
            mouse(cdp, sess, "mouseMoved", at, true)?;
            if t >= 1.0 {
                break;
            }
            // Chrome answers a move with the frame that showed it: most of the step is over.
            wait((STEP_SECONDS - sent.elapsed().as_secs_f64()).max(0.0));
        }
        wait(DROP_SECONDS);
        // Once more over the target: a drop zone hears "enter" on the first move over it,
        // and says yes to the drop only on the next.
        mouse(cdp, sess, "mouseMoved", to, true)
    })();
    let released = mouse(cdp, sess, "mouseReleased", at, false);
    draw(cdp, "__AutoCuaCursorUp?.()");
    carried.and(released)
}

/// Drag from one point of the picture to another: hold, carry, release.
pub fn ground_drag(
    py: Python<'_>,
    scanner: &Arc<Mutex<ScannerInner>>,
    from: [&Value; 2],
    to: [&Value; 2],
    elements: &Map<String, Value>,
) -> ActResult<Value> {
    let start = place(py, scanner, "ground_drag", ["from_x", "from_y"], from)?;
    let end = place(py, scanner, "ground_drag", ["to_x", "to_y"], to)?;
    if start == end {
        return err("the two points are the same, so there is nothing to drag: to click there use `ground_click`");
    }
    refuse_store_link_at(py, scanner, elements, start)?;
    with_cursor(py, scanner, &[start[0], start[1], 0.0, 0.0], |s| -> SResult<()> {
        let arrow = s.cursor_carry(end);
        if s.bridged() {
            let ms = [GRAB_SECONDS, CARRY_SECONDS, DROP_SECONDS].map(|s| s * 1000.0);
            let drag = json!({"type": "ground_drag", "from": start, "to": end, "ms": ms, "arrow": arrow});
            return s.bridge_call(drag).map(|_| ()).map_err(too_old);
        }
        s.with_tab(|cdp, sess| carry(cdp, sess, start, end, arrow))
    })?;
    let [fx, fy, tx, ty] = [from[0], from[1], to[0], to[1]].map(py_str_of);
    Ok(json!({"status": "success", "tool": "ground_drag",
              "from_x": from[0], "from_y": from[1], "to_x": to[0], "to_y": to[1],
              "message": format!("held at ({fx}, {fy}), carried to ({tx}, {ty}) and released there")}))
}
