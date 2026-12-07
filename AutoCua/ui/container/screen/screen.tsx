// Screen container — the live agent screenshot, then the run's video once the
// run is over, the second zone of the live turn (#liveTurn, index.tsx). Keeps
// id="imageStreamContainer" and the .stream-image <img> so the existing
// window.updateAgentImage() hook in script.js keeps working unchanged; the
// video is screen.js's (window.showRunVideo / hideRunVideo), the moving
// background and "Preparing video" run_bot.js's, the globe and the terminal
// globe_shell.js's, the film and its bar live_view.js's. This was screen.html,
// injected by screen.js.
export function ScreenContainer() {
    return (
        <div className="container-zone screen-container" id="screenContainer" aria-label="Screenshot">
            {/* Computer use, Browser, iOS: the moving background behind the screenshot (run_bot.js) */}
            <video className="cu-bg" muted loop playsInline preload="none" aria-hidden="true"></video>

            <div className="screenshot-frame" id="imageStreamContainer">
                <img className="stream-image" alt="Agent screen" style={{ display: 'none' }} />
                {/* The run's recording, in place of the screenshot once the run is over
                    (window.showRunVideo in screen.js). */}
                <video className="run-video" controls playsInline preload="auto" style={{ display: 'none' }}></video>
                {/* A run on the second screen (Agent screen), the box opened big: that screen
                    as a film, over the screenshot, with LIVE and Collapse on its top right
                    corner (live_view.js). */}
                <img className="live-film" alt="" />
                <div className="live-bar">
                    <div className="live-mark"><span className="live-dot" aria-hidden="true"></span>LIVE</div>
                    <button className="live-collapse" id="liveCollapse" type="button">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                            <polyline points="4 14 10 14 10 20"></polyline>
                            <polyline points="20 10 14 10 14 4"></polyline>
                            <line x1="14" y1="10" x2="21" y2="3"></line>
                            <line x1="3" y1="21" x2="10" y2="14"></line>
                        </svg>
                        Collapse
                    </button>
                </div>
            </div>

            {/* In the middle while a Computer use run's video is compressed (run_bot.js);
                the run's bot is beside the bottom container (container/agent/chain_bot.js) */}
            <div className="cu-prep-text" aria-hidden="true"><span className="t-shimmer" data-text="Preparing video">Preparing video</span></div>
        </div>
    );
}

// "LIVE", a part of the live turn (index.tsx), below the run's bot: a run on
// the second screen (Agent screen) shows it from its first picture until it is
// over. A click opens the screen box big, down to the frame's bottom, with
// that screen as a film; a second click (or Collapse on the film) closes it.
// live_view.js drives it; live_view.css is its look.
export function LiveButton() {
    return (
        <button className="live-btn" id="liveBtn" type="button" tabIndex={-1} title="Watch the second screen live">
            <span className="live-dot" aria-hidden="true"></span>LIVE
        </button>
    );
}
