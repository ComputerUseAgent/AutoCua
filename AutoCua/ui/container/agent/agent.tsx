import { ToolLine } from '../tool_line/tool_line.tsx';

// Agent container: the whole bottom row of the live turn (#liveTurn,
// index.tsx), the run's tool box. Its screen sits in its top left
// (screen.tsx), the live "tracking progress" stream right of it
// (tracking_progress.js), and under the screen, at its bottom, the tool
// line: what the agent does right now (container/tool_line/). Once the run
// ends, its reply takes their places, like a chat (run_reply.js).
export function AgentContainer() {
    return (
        <div className="container-zone agent-container" id="agentContainer" aria-label="Tool response and tracking progress">
            <div className="bl-panel tool-panel">
                {/* Not shown: its count is the run's tools so far (tool_line.js
                    counts them, and Coder's card counts on from it, coder_card.js). */}
                <div className="tool-response-label">Tool response: <span className="tool-used-count" id="toolUsedCount">0</span> tools used</div>

                {/* Shell terminal: while a shell command (or an AppleScript) runs, its
                    lines take the tracking progress's place: a transparent `>` command
                    line (streams + shimmers with a dot loader while it runs), then an
                    L-connector down to the output line that comes back. Then the
                    tracking progress is back. Driven by globe_shell.js shell*(); ids
                    preserved so the backend hooks drive it unchanged. */}
                <div className="sh-panel" id="shellPanel" aria-hidden="true">
                    <div className="shell-term" id="shellTerminalContainer">
                        <div className="sh-body">
                            <div className="sh-lines">
                                <div className="sh-cmd-line" id="shellCmdLine">
                                    <span className="sh-p">{'>'}</span>
                                    <span className="sh-cmd-text" id="shellCmdText"></span>
                                </div>
                                <div className="sh-progress" id="shellProgress" aria-hidden="true">
                                    <span className="sh-fill"></span>
                                </div>
                                <div className="sh-out-line" id="shellOutLine">
                                    <span className="sh-out-text" id="shellOutText"></span>
                                </div>
                            </div>
                        </div>
                    </div>
                </div>
            </div>

            <div className="bl-panel tracking-panel">
                <div className="scratchpad-label">tracking progress</div>

                <div className="br-flow" aria-hidden="true">
                    {/* tracking_progress.js appends one .br-item per scratchpad entry into here */}
                    <div className="br-tree" id="brTree"></div>
                </div>
            </div>

            <ToolLine />

            {/* The run's reply (window.showRunReply), shown once the run ends */}
            <div className="bl-panel reply-panel md" id="runReply" aria-live="polite"></div>

            {/* While the run waits on the user's reply (ask_user): a bubble beside the
                run's bot in place of the screen and the tool line (run_reply.css
                .ask-wait, set by chat_input.js). */}
            <div className="bl-panel wait-panel" aria-live="polite">
                <span className="wait-text">Waiting for reply</span>
                <span className="wait-dots" aria-hidden="true"><span></span><span></span><span></span></span>
            </div>

            {/* A run on the Agent screen, the screen box opened big: what is
                open on that screen, in the room right of the film, in place of the
                tool line and the tracking progress (live_view.js fills the list). */}
            <div className="bl-panel live-opened" id="liveOpened" aria-label="Open on the Agent screen">
                <div className="live-opened-label">open on Agent screen</div>
                <div className="live-opened-list" id="liveOpenedList"></div>
            </div>
        </div>
    );
}
