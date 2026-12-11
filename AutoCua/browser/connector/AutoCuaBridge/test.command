#!/bin/sh
# AutoCuaBridge hand test (bridge_test.rs in the browser package does the work). Stages the
# extension (the copy Chrome must load),
# restarts your own Chrome (Default profile) with it loaded and no debugging port,
# and serves the bridge the extension dials. A Chrome already running is quit first
# (gracefully) and comes back with its tabs; other extensions are off while Chrome
# runs this way. Then: browse to any page, click the AutoCuaBridge icon (puzzle piece;
# pin it once) to open its chat panel, and press Scan. The chat shows how long the scan
# took, the picture and the element tree; the result is written to debug/iteration_N/
# in the repo (tree.txt, annotated_screenshot.jpg, hits.json), like the real scanner's
# DEBUG output. Ctrl-C stops the bridge; Chrome stays open. Run it again after editing
# the extension: the staged copy is refreshed and Chrome restarted.
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE/../../../.." || exit 1
exec python3 -c 'import AutoCua.browser.agent; from AutoCua.agent_native.browser import bridge_test; bridge_test()'
