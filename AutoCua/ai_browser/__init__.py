"""The AI Browser app: what the left bar's AI Browser button makes
(ui/ai_browser), an app of the system's own that runs AutoCua with no window
(ui/service.py --ai-browser) behind Chrome with the AutoCua extension.

It is Rust (service.rs, with mac.rs, windows.rs and linux.rs, each system's
own), its part of the one Rust extension, AutoCua.agent_native.ai_browser (the
crate is AutoCua/Cargo.toml). This __init__ is the loader, like
AutoCua/agent_conversation/__init__.py: a checkout builds or refreshes the
extension with cargo (AutoCua/utils/rust.py). The app's icons sit beside it,
cut from logo/browseragent.png: icon_mac.png (1024, the tile at 824, Apple's
icon grid, its corners bent onto the shape macOS 26 and later cuts every app
icon to, so the rainbow edge is not cut away there) and icon.png (256, the
tile as it is, Windows and Linux).
"""

from AutoCua.utils.rust import ensure_built

ensure_built()

from AutoCua.agent_native.ai_browser import (  # noqa: E402
    bring_chrome_forward,
    chrome_running,
    create_app,
    hold_instance,
    log_file,
    show_error,
)

__all__ = ["bring_chrome_forward", "chrome_running", "create_app", "hold_instance", "log_file", "show_error"]
