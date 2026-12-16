import { useEffect, useRef } from "react";
import type { HintPayload } from "../window";
import { HINT_MS, WELCOME_MS } from "../lib/away";
import { dismiss, openSettings, setPaused } from "../lib/ipc";

/** Small idle card from a tray or puck click. No product name on it. */
export function HintCard({ hint }: { hint: HintPayload }) {
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const stop = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
  };
  const start = () => {
    stop();
    timer.current = setTimeout(
      () => void dismiss(),
      hint.welcome ? WELCOME_MS : HINT_MS,
    );
  };

  // Restart the countdown whenever the card mode changes.
  useEffect(() => {
    start();
    return stop;
  }, [hint.paused, hint.welcome]);

  return (
    <div
      className={`card slatecard hint-card${hint.welcome ? " welcome" : ""}`}
      onMouseEnter={stop}
      onMouseLeave={(event) => {
        if (!event.currentTarget.matches(":focus-within")) start();
      }}
      onFocus={stop}
      onBlur={(event) => {
        if (!event.currentTarget.matches(":hover")) start();
      }}
    >
      {!hint.welcome && (
        <>
          <span className={`lab ${hint.paused ? "" : "lab-yellow"}`}>
            {hint.paused ? "● Paused" : "● Ready"}
          </span>
          <div className="ui title">
            {hint.paused ? "The puck is paused" : "Drop a file on the puck"}
          </div>
          {!hint.paused && <div className="hint-note">Right-click the puck to hide or quit.</div>}
        </>
      )}
      {hint.welcome && (
        <>
          <div className="ui title">
            Drag a photo, video, audio file, PDF or DOCX onto this corner to convert it.
          </div>
          {!hint.paused && <div className="hint-note">Right-click the puck to hide or quit.</div>}
        </>
      )}
      <div className="hint-actions">
        {hint.welcome ? (
          <button
            type="button"
            className="ui btn-hint-primary"
            onClick={() => void dismiss()}
          >
            Got it
          </button>
        ) : hint.paused ? (
          <button
            type="button"
            className="ui btn-hint-primary"
            onClick={() => void setPaused(false)}
          >
            Resume
          </button>
        ) : null}
        <button
          type="button"
          className={`ui ${hint.paused || hint.welcome ? "btn-quiet" : "btn-ghost"}`}
          onClick={() => void openSettings()}
        >
          Settings
        </button>
      </div>
    </div>
  );
}
