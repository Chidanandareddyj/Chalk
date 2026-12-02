import { useEffect, useRef } from "react";
import type { HintPayload } from "../window";
import { HINT_MS } from "../lib/away";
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
    timer.current = setTimeout(() => void dismiss(), HINT_MS);
  };

  // Restart the countdown whenever the card (or its paused state) changes.
  useEffect(() => {
    start();
    return stop;
  }, [hint.paused]);

  return (
    <div
      className="card slatecard hint-card"
      onMouseEnter={stop}
      onMouseLeave={start}
    >
      <span className={`lab ${hint.paused ? "" : "lab-yellow"}`}>
        {hint.paused ? "● Paused" : "● Ready"}
      </span>
      <div className="ui title">
        {hint.paused ? "The puck is paused" : "Drop a file on the puck"}
      </div>
      <div className="hint-actions">
        {hint.paused && (
          <button
            type="button"
            className="ui btn-hint-primary"
            onClick={() => void setPaused(false)}
          >
            Resume
          </button>
        )}
        <button
          type="button"
          className={`ui ${hint.paused ? "btn-quiet" : "btn-ghost"}`}
          onClick={() => void openSettings()}
        >
          Settings
        </button>
      </div>
    </div>
  );
}
