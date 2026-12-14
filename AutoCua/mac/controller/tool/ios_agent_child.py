"""iOS Agent Child Runner
======================
Subprocess entry for one ios_agent run started by the main agent
(tool/ios_agent.rs spawns it; it is run BY PATH, never imported).

It runs the iOS agent on the REAL phone the parent already connected, never a
simulator: WDA answers on the cable forward's port (AutoCua_WDA_PORT, set by
the parent before this imports the iOS package) and pymobiledevice3 points at
the phone (PYMOBILEDEVICE3_UDID). It never opens or closes the phone session
itself: a second session would kill the parent's.

Not AutoCua/ios/agent/__main__.py: that one is the parallel SIMULATOR runner
and marks the device as a simulator.

The process_request result dict is always written to --result.

The app shows the run live, in its box in the main agent's chat: the agent's
tool-flow events and the phone's screens go to events.jsonl and frame.jpg next
to --result (the run's folder), where the main agent's controller reads them.

Exit codes: 0 = agent returned (any status), 1 = crash, 130 = Ctrl+C.
"""

# The runner itself is Rust (ios_agent_child.rs beside this file), in the mac
# part of the one Rust extension, AutoCua.agent_native (the crate is
# AutoCua/Cargo.toml, and AutoCua/utils/rust.py builds it). Its module,
# AutoCua.mac.controller.tool.ios_agent_child, holds what this file held:
# FRAME_EDGE, FRAME_QUALITY, _LiveView and main. This file only starts it.

import sys
from pathlib import Path

# Run by path, so Python put THIS folder first on the import path. Its files
# (ios_agent_child.py ...) must never shadow a real module.
_HERE = Path(__file__).resolve().parent
sys.path[:] = [p for p in sys.path if Path(p or ".").resolve() != _HERE]

if __name__ == "__main__":
    # The run begins in 2 to 3 s. If the start hangs, every thread's stack
    # goes to the log after 15 s (main() sets the same clock again when it
    # starts): loading the extension is a part of the start now, so the clock
    # is set before it. A clock that cannot be set here is left to main(),
    # which sets it where the result file takes the error.
    import faulthandler  # noqa: E402
    try:
        faulthandler.dump_traceback_later(15)
    except Exception:  # noqa: BLE001 - main() sets it again and reports
        pass
    # A checkout builds or refreshes the extension with cargo first. A pip
    # wheel ships it prebuilt (no Cargo.toml in it), so cargo is never
    # touched from a wheel.
    from AutoCua.utils.rust import ensure_built  # noqa: E402
    ensure_built()
    from AutoCua.agent_native import mac  # noqa: E402
    mac.controller.tool.ios_agent_child.main()
