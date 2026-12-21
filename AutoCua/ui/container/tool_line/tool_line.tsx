// Tool line: what the agent does right now, one line at the bottom of the
// run's tool box, under its screen (agent.tsx): the step's logo with its
// words beside it, as the browser extension's tool box shows them. It starts
// empty; tool_line.js fills it from the run's events (window.toolFlow). Each
// sub-agent box gets a line of its own, the same class, from sub_agents.js.
export function ToolLine() {
    return <div className="bl-panel tool-line" id="toolLine" aria-hidden="true"></div>;
}
