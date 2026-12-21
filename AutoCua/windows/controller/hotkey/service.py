import ctypes
import logging
import time
import keyboard
from interception import Interception, KeyStroke

# Configure logger
logger = logging.getLogger(__name__)


# ---- Agent screen: a key pressed in the app in front on the agent's own desktop (HotkeyService.send).
# The names are the ones the keyboard library takes in Full control, written without spaces or
# underscores ("page up", "page_up" and "pageup" are one key): (the key's Windows code, whether a key
# message marks it as extended).
_AGENT_SCREEN_NAMED_KEYS = {
    "enter": (0x0D, False), "return": (0x0D, False), "tab": (0x09, False), "esc": (0x1B, False),
    "escape": (0x1B, False), "backspace": (0x08, False), "space": (0x20, False), "spacebar": (0x20, False),
    "delete": (0x2E, True), "del": (0x2E, True), "insert": (0x2D, True), "ins": (0x2D, True),
    "home": (0x24, True), "end": (0x23, True), "pageup": (0x21, True), "pgup": (0x21, True),
    "pagedown": (0x22, True), "pgdn": (0x22, True), "pgdown": (0x22, True),
    "left": (0x25, True), "leftarrow": (0x25, True), "arrowleft": (0x25, True),
    "up": (0x26, True), "uparrow": (0x26, True), "arrowup": (0x26, True),
    "right": (0x27, True), "rightarrow": (0x27, True), "arrowright": (0x27, True),
    "down": (0x28, True), "downarrow": (0x28, True), "arrowdown": (0x28, True),
    "menu": (0x5D, True), "apps": (0x5D, True),     # the key that opens the menu a right click opens
    "plus": (0xBB, False), "minus": (0xBD, False),
}
_AGENT_SCREEN_SIGNS = {"comma": ",", "period": ".", "dot": ".", "slash": "/", "backslash": chr(92), "semicolon": ";",
             "equal": "=", "equals": "="}
_AGENT_SCREEN_USERS_OWN = "acts on the user's own desktop: it cannot be pressed on the Agent screen"


def _agent_screen_key_code(name):
    """A key's (code, extended) by its name, or by the one character it types on this keyboard. None for
    no key."""
    if name in _AGENT_SCREEN_NAMED_KEYS:
        return _AGENT_SCREEN_NAMED_KEYS[name]
    if name[:1] == "f" and name[1:].isdigit():
        number = int(name[1:])
        return (0x6F + number, False) if 1 <= number <= 24 else None
    name = _AGENT_SCREEN_SIGNS.get(name, name)
    if len(name.encode("utf-16-le")) != 2:
        return None
    # A letter or a digit key has a code of its own, the same on every keyboard: asked of the keyboard's
    # layout, "s" is no key at all on one with no Latin letters (Russian, Greek, Arabic).
    if name.isascii() and name.isalnum():
        return ord(name.upper()), False
    from ..service import _user32
    found = _user32.VkKeyScanW(name)
    return None if found == -1 else (found & 0xFF, False)


def _keys_on_agent_screen(keys):
    """ "ctrl+shift+s" read into (ctrl, shift, alt, the key, extended, as written): at most three keys, and
    exactly one that is not held. Letter case, spaces and underscores do not count. ValueError, in words:
      - a Windows-key shortcut, and the ones Windows itself reads from the user's keyboard for the user's
        own desktop (Alt+Tab, Alt+Esc, Ctrl+Esc, Ctrl+Shift+Esc, Ctrl+Alt+Delete): sent to an app as
        messages they would do nothing, and the tool would call that a success;
      - copy, cut and paste (Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Insert, Shift+Insert, Shift+Delete): Windows has
        one clipboard for the whole session, the user's. A copy here would replace what they copied, and a
        paste would put their own last copy (a password, say) into the agent's app."""
    wanted = keys.lower().replace(" ", "")
    names = [name.replace("_", "") if len(name) > 1 else name for name in wanted.split("+")]
    if not wanted or not all(names):
        raise ValueError(f"'{keys}' is not a key or a combination")
    if len(names) > 3:
        raise ValueError(f"Maximum 3 keys allowed, got {len(names)}")
    ctrl = shift = alt = False
    key, extended = 0, False
    for name in names:
        if name in ("ctrl", "control", "leftctrl", "rightctrl"):
            ctrl = True
        elif name in ("shift", "leftshift", "rightshift"):
            shift = True
        elif name in ("alt", "option", "leftalt", "rightalt"):
            alt = True
        elif name in ("win", "windows", "leftwindows", "rightwindows", "cmd", "command", "super", "meta"):
            raise ValueError(f"a Windows-key shortcut {_AGENT_SCREEN_USERS_OWN}")
        elif key:
            raise ValueError(f"'{keys}' names two keys to press: one, with what is held")
        else:
            found = _agent_screen_key_code(name)
            if found is None:
                raise ValueError(f"'{name}' is not a key this tool knows")
            key, extended = found
    if not key:
        raise ValueError(f"'{keys}' holds keys but presses none")
    if (alt and key in (0x09, 0x1B)) or (ctrl and key == 0x1B) or (ctrl and alt and key == 0x2E):
        raise ValueError(f"'{wanted}' is a shortcut Windows itself handles: it {_AGENT_SCREEN_USERS_OWN}")
    if ((ctrl and key in (ord("C"), ord("X"), ord("V"))) or ((ctrl or shift) and key == 0x2D)
            or (shift and not ctrl and not alt and key == 0x2E)):
        raise ValueError(f"'{wanted}' would use the clipboard, and the clipboard is the user's own (the Agent screen "
                         "shares it with their desktop): it cannot be pressed on the Agent screen. To put a text "
                         "somewhere, type it with typewrite.")
    return ctrl, shift, alt, key, extended, wanted


def _press_on_agent_screen(keys):
    """The key messages a keyboard's press ends up as, posted to the window that has the focus in the app
    in front on the second desktop, so the app's own loop makes of them what it makes of a real press (its
    shortcuts, its menus, the next field of a form). Runs on a thread that has joined that desktop.

    An app asks Windows whether Ctrl, Shift or Alt is down when it reads a key (that is how Ctrl+S is told
    from S). For the time of the press, this thread shares its keyboard state with the app's
    (AttachThreadInput), says there that the held keys are down (SetKeyboardState), and puts both back once
    the app has had its turns at the press. That state is the second desktop's alone: the user's keyboard,
    and the apps on their desktop, never see it. Alt+F4 is done by its meaning: the window is asked to close."""
    from .. import service as desk
    user32 = desk._user32
    ctrl, shift, alt, key, extended, wanted = keys
    top, focus = desk._agent_screen_key_target()
    title = desk._agent_screen_title(top)
    if alt and not ctrl and not shift and key == 0x73:
        user32.PostMessageW(top, desk._WM_CLOSE, 0, 0)
        time.sleep(0.2)
        return
    held = [code for on, code in ((ctrl, 0x11), (shift, 0x10), (alt, 0x12)) if on]
    system = alt and not ctrl                       # with Alt held and Ctrl not, Windows names them "system" keys
    down, up = (desk._WM_SYSKEYDOWN, desk._WM_SYSKEYUP) if system else (desk._WM_KEYDOWN, desk._WM_KEYUP)
    me, theirs = desk._kernel32.GetCurrentThreadId(), desk._agent_screen_thread(focus)
    before = (ctypes.c_ubyte * 256)()
    if held:
        # Without the held keys set there, the key alone would be pressed: "ctrl+s" would type an s.
        if not theirs or not user32.AttachThreadInput(me, theirs, True):
            raise desk._NotDone(f"'{wanted}' could not be pressed in {title}: its held keys could not be set there")
        user32.GetKeyboardState(before)
        now = (ctypes.c_ubyte * 256)(*before)
        for code in held:
            now[code] |= 0x80
            now[(code - 0x10) * 2 + 0xA0] |= 0x80   # its left-hand key: 0xA0 Shift, 0xA2 Ctrl, 0xA4 Alt
        user32.SetKeyboardState(now)
    for code in held:
        user32.PostMessageW(focus, desk._WM_SYSKEYDOWN if code == 0x12 else down, code,
                            desk._agent_screen_key_word(code, alt=code == 0x12))
    user32.PostMessageW(focus, down, key, desk._agent_screen_key_word(key, extended, system))
    user32.PostMessageW(focus, up, key, desk._agent_screen_key_word(key, extended, system, up=True))
    for code in reversed(held):
        # A held key goes up as a plain key: Alt let go as a "system" key would open the app's menu.
        user32.PostMessageW(focus, desk._WM_KEYUP, code, desk._agent_screen_key_word(code, up=True))
    # The app reads the press while the held keys still read as down: a turn for each message posted, and one more.
    in_time = desk._agent_screen_read_out(focus, 0.02, len(held) * 2 + 3)
    if held:
        user32.SetKeyboardState(before)
        user32.AttachThreadInput(me, theirs, False)
    if not in_time:
        alone = ", and then as the key alone, without what was held" if held else ""
        raise desk._NotDone(f"{title} was busy and has not read '{wanted}' yet: it may arrive late{alone}. "
                            "Look before going on.")
    time.sleep(0.1)                                 # what the key set off has begun when the tool answers


def _press_in_parked(hwnd, keys):
    """A key in a Store app kept off the user's screen (a parked app, agent_screen/windows/service.py). A real
    press reaches only the window the user's keyboard is in, and the app does not read a key message posted
    to it (measured: Enter, Escape, Backspace, Delete, F9). So a key is done by its meaning, where that can
    be done: Alt+F4 closes the app, Enter presses the Search button of the search box the cursor is in, and
    a key that types a character types it (with Shift, a letter only: which sign Shift makes of another key
    is the keyboard's own). Any other is refused, in words."""
    from .. import service as desk
    from ....agent_screen.windows import service as screen
    ctrl, shift, alt, key, extended, wanted = keys
    app = screen.parked_app(hwnd)
    if app is None:
        raise desk._NotDone("that app has closed: look again")
    title = desk._agent_screen_title(hwnd)
    if alt and not ctrl and not shift and key == 0x73:
        screen.parked_close(hwnd)
        time.sleep(0.2)
        return
    name = wanted.split("+")[-1]
    name = _AGENT_SCREEN_SIGNS.get(name, name)
    typed = name if len(name) == 1 else {0x20: " ", 0xBB: "+", 0xBD: "-"}.get(key)
    try:
        if not ctrl and not alt and key == 0x0D:
            desk._on_second_desktop(lambda: desk._agent_screen_parked_enter(hwnd, app["cursor"]), parked=True)
            return
        if not ctrl and not alt and typed and (typed.isalpha() or not shift):
            text = typed.upper() if shift else typed
            desk._on_second_desktop(lambda: desk._agent_screen_parked_text(hwnd, text, app["cursor"], add=True),
                                    parked=True)
            return
    finally:
        screen.parked_hand_back(hwnd)
    raise desk._NotDone(f"'{wanted}' cannot be pressed in {title} on the Agent screen: it is a Store app there, "
                        "which takes clicks and typed text but no key presses. Use what the app shows for it "
                        "instead (a button, a menu item), or change a text with input")


def _prompt_answered(seconds: float = 1.2) -> bool:
    """True once the UAC prompt has let go of the keyboard. It lets go a moment after the keys, so
    this waits briefly for it; when the keys went nowhere the prompt simply stays and this says so."""
    from ..tool.kernel_input import secure_desktop_up
    end = time.time() + seconds
    while time.time() < end:
        if not secure_desktop_up():
            return True
        time.sleep(0.05)
    return False


# Interception driver constants for UAC handling
KEY_DOWN = 0
KEY_UP = 1
SCAN_ALT = 0x38
SCAN_Y = 0x15
SCAN_N = 0x31
SCAN_CTRL = 0x1D

class HotkeyService:
    """Service for sending keyboard shortcuts using the keyboard library.
    UAC shortcuts (alt+y, alt+n) are routed through Interception kernel driver
    to bypass the secure desktop where normal input is blocked."""
    
    def __init__(self, stop_event=None):
        self.stop_event = stop_event
        # True on the Agent screen (ControllerView.control): a shortcut is pressed
        # on the agent's own desktop, never on the user's keyboard.
        self.agent_screen = False

    def _uac_accept(self) -> dict:
        """Accept UAC prompt by sending Alt+Y via Interception kernel driver"""
        try:
            if self.stop_event and self.stop_event.is_set():
                return {"status": "stopped", "action": "hotkey", "shortcut": "alt+y", "message": "Stopped by user"}
            
            logger.info("UAC - sending Alt+Y via Interception driver")

            from ..tool.kernel_input import ensure_attached, secure_desktop_up, keyboard_slots
            # The prompt holds the keyboard on the secure desktop, where the driver's own slot probe
            # (ensure_attached) reads our desktop's key state and so finds nothing. Refuse only when
            # the probe could see and still found nothing; with a prompt up, send and let the prompt
            # letting go of the keyboard be the proof.
            prompt_up = secure_desktop_up()
            if not prompt_up and not ensure_attached():
                return {
                    "status": "error",
                    "action": "hotkey",
                    "shortcut": "alt+y",
                    "message": "Kernel input unavailable - Interception could not be attached"
                }

            ctx = Interception()
            if not ctx.valid:
                return {
                    "status": "error",
                    "action": "hotkey",
                    "shortcut": "alt+y",
                    "message": "Interception driver not installed"
                }
            
            from ..tool.kernel_input import keyboard_device
            # The one known slot, or every slot in turn while the prompt is up and the probe could
            # not see which it is. The first one that answers the prompt ends it.
            slots = keyboard_slots() if prompt_up else [keyboard_device(ctx)]

            try:
                for kb in slots:
                    try:
                        ctx.send(kb, KeyStroke(code=SCAN_ALT, flags=KEY_DOWN))
                        time.sleep(0.05)
                        ctx.send(kb, KeyStroke(code=SCAN_Y, flags=KEY_DOWN))
                        time.sleep(0.05)
                        ctx.send(kb, KeyStroke(code=SCAN_Y, flags=KEY_UP))
                        time.sleep(0.05)
                        ctx.send(kb, KeyStroke(code=SCAN_ALT, flags=KEY_UP))
                        time.sleep(0.05)
                    finally:
                        # Every slot is left with nothing held down, bound or not.
                        ctx.send(kb, KeyStroke(code=SCAN_ALT, flags=KEY_UP))
                        ctx.send(kb, KeyStroke(code=SCAN_Y, flags=KEY_UP))
                        ctx.send(kb, KeyStroke(code=SCAN_CTRL, flags=KEY_UP))
                    if not prompt_up or _prompt_answered():
                        break
            finally:
                time.sleep(0.1)
                del ctx
                from ..tool.kernel_input import release_when_idle
                release_when_idle()

            if prompt_up and secure_desktop_up():
                logger.error("UAC prompt still holds the keyboard after Alt+Y through every slot")
                return {"status": "error", "action": "hotkey", "shortcut": "alt+y",
                        "message": "Alt+Y did not reach the UAC prompt: it is still on the screen"}
            
            logger.info("UAC accepted via Interception driver")
            return {"status": "success", "action": "hotkey", "shortcut": "alt+y", "message": "UAC prompt accepted via Interception driver"}
            
        except Exception as e:
            logger.error(f"Error in UAC accept: {str(e)}")
            return {"status": "error", "action": "hotkey", "shortcut": "alt+y", "message": str(e)}
    
    def _uac_decline(self) -> dict:
        """Decline UAC prompt by sending Alt+N via Interception kernel driver"""
        try:
            if self.stop_event and self.stop_event.is_set():
                return {"status": "stopped", "action": "hotkey", "shortcut": "alt+n", "message": "Stopped by user"}
            
            logger.info("UAC - sending Alt+N via Interception driver")

            from ..tool.kernel_input import ensure_attached, secure_desktop_up, keyboard_slots
            # The prompt holds the keyboard on the secure desktop, where the driver's own slot probe
            # (ensure_attached) reads our desktop's key state and so finds nothing. Refuse only when
            # the probe could see and still found nothing; with a prompt up, send and let the prompt
            # letting go of the keyboard be the proof.
            prompt_up = secure_desktop_up()
            if not prompt_up and not ensure_attached():
                return {
                    "status": "error",
                    "action": "hotkey",
                    "shortcut": "alt+n",
                    "message": "Kernel input unavailable - Interception could not be attached"
                }

            ctx = Interception()
            if not ctx.valid:
                return {
                    "status": "error",
                    "action": "hotkey",
                    "shortcut": "alt+n",
                    "message": "Interception driver not installed"
                }
            
            from ..tool.kernel_input import keyboard_device
            # The one known slot, or every slot in turn while the prompt is up and the probe could
            # not see which it is. The first one that answers the prompt ends it.
            slots = keyboard_slots() if prompt_up else [keyboard_device(ctx)]

            try:
                for kb in slots:
                    try:
                        ctx.send(kb, KeyStroke(code=SCAN_ALT, flags=KEY_DOWN))
                        time.sleep(0.05)
                        ctx.send(kb, KeyStroke(code=SCAN_N, flags=KEY_DOWN))
                        time.sleep(0.05)
                        ctx.send(kb, KeyStroke(code=SCAN_N, flags=KEY_UP))
                        time.sleep(0.05)
                        ctx.send(kb, KeyStroke(code=SCAN_ALT, flags=KEY_UP))
                        time.sleep(0.05)
                    finally:
                        # Every slot is left with nothing held down, bound or not.
                        ctx.send(kb, KeyStroke(code=SCAN_ALT, flags=KEY_UP))
                        ctx.send(kb, KeyStroke(code=SCAN_N, flags=KEY_UP))
                        ctx.send(kb, KeyStroke(code=SCAN_CTRL, flags=KEY_UP))
                    if not prompt_up or _prompt_answered():
                        break
            finally:
                time.sleep(0.1)
                del ctx
                from ..tool.kernel_input import release_when_idle
                release_when_idle()

            if prompt_up and secure_desktop_up():
                logger.error("UAC prompt still holds the keyboard after Alt+N through every slot")
                return {"status": "error", "action": "hotkey", "shortcut": "alt+n",
                        "message": "Alt+N did not reach the UAC prompt: it is still on the screen"}
            
            logger.info("UAC declined via Interception driver")
            return {"status": "success", "action": "hotkey", "shortcut": "alt+n", "message": "UAC prompt declined via Interception driver"}
            
        except Exception as e:
            logger.error(f"Error in UAC decline: {str(e)}")
            return {"status": "error", "action": "hotkey", "shortcut": "alt+n", "message": str(e)}
    
    def send(self, shortcut: str) -> dict:
        """
        Send a keyboard shortcut.
        
        UAC shortcuts (alt+y, alt+n) route to Interception kernel driver.
        All others use the keyboard library.
        
        Args:
            shortcut (str): Keyboard shortcut (e.g., "ctrl+c", "f2", "ctrl+shift+s")
                           Max 3 keys combined
        
        Returns:
            dict: Result of shortcut execution
        """
        try:
            if self.agent_screen:
                # Agent screen: the same shortcut, pressed in the app in front
                # on the agent's own desktop (_press_on_agent_screen above), with no
                # keyboard of the user's. The key limit is checked there too.
                # Refused, in words: a Windows-key shortcut and the ones
                # Windows itself handles (they act on the user's own desktop),
                # and copy, cut and paste (the clipboard is the user's own).
                from ..service import _on_second_desktop
                from ....agent_screen.windows.service import parked_front
                keys = _keys_on_agent_screen(str(shortcut or ""))
                parked = parked_front()     # a Store app kept off the user's screen is in front there
                if parked:
                    _press_in_parked(parked, keys)
                else:
                    _on_second_desktop(lambda: _press_on_agent_screen(keys))
                return {"status": "success", "action": "hotkey", "shortcut": shortcut}

            # Check for UAC shortcuts — route to kernel driver
            normalized = shortcut.lower().replace(" ", "")
            if normalized == "alt+y":
                return self._uac_accept()
            if normalized == "alt+n":
                return self._uac_decline()
            
            # Normal shortcuts — keyboard library
            keys = normalized.split("+")
            if len(keys) > 3:
                return {
                    "status": "error",
                    "action": "hotkey",
                    "shortcut": shortcut,
                    "message": f"Maximum 3 keys allowed, got {len(keys)}"
                }
            
            keyboard.send(shortcut)
            
            logger.info(f"Sent shortcut: {shortcut}")
            
            return {
                "status": "success",
                "action": "hotkey",
                "shortcut": shortcut
            }
            
        except Exception as e:
            logger.error(f"Error sending shortcut {shortcut}: {str(e)}")
            return {
                "status": "error",
                "action": "hotkey",
                "shortcut": shortcut,
                "message": str(e)
            }