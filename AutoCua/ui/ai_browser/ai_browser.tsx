// AI Browser button: in the left bar footer (left_bar/left_bar.tsx), beside
// the Settings cog and the GitHub button. Styled by ai_browser.css; hovering
// it says "Pair your browser". What a click does is not decided yet, so
// nothing listens to it.
export function AiBrowserButton() {
    return (
        <button className="ai-browser-btn" id="aiBrowserBtn" type="button" title="Pair your browser">AI Browser</button>
    );
}
