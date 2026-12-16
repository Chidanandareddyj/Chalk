import { useEffect, useRef, useState } from "react";
import type { AskPayload, JobParams } from "../window";
import { fillMakes, formatClock, parseClock, toBytes } from "../lib/ask";
import { dismiss, submitQuestion } from "../lib/ipc";

/** Small question before a job: password, trim, custom size or exact size.
 *  Same Slate panel as More; nothing typed here is stored. */
export function AskCard({ ask }: { ask: AskPayload }) {
  const [password, setPassword] = useState("");
  const [start, setStart] = useState("0:00");
  const [end, setEnd] = useState(ask.durationMs ? formatClock(ask.durationMs) : "");
  const [amount, setAmount] = useState("");
  const [unit, setUnit] = useState<"kb" | "mb">(ask.unit === "mb" ? "mb" : "kb");
  const [w, setW] = useState(ask.width ? String(ask.width) : "");
  const [h, setH] = useState(ask.height ? String(ask.height) : "");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const first = useRef<HTMLInputElement>(null);

  useEffect(() => {
    first.current?.focus();
    first.current?.select();
  }, []);

  const bytes = toBytes(amount, unit);
  const makes =
    ask.question === "size"
      ? fillMakes(ask.makes, { bytes })
      : ask.question === "resize"
        ? fillMakes(ask.makes, { w, h })
        : ask.makes;

  const answer = (): JobParams | string => {
    switch (ask.question) {
      case "password":
        return password ? { password } : "Type a password.";
      case "trim": {
        const s = parseClock(start);
        const e = parseClock(end);
        if (s === null || e === null) return "Use times like 0:30 or 1:05:00.";
        if (e <= s) return "The end has to be after the start.";
        return { startMs: s, endMs: e };
      }
      case "size":
        return bytes ? { targetBytes: bytes } : "Type a size, like 300.";
      case "resize": {
        const wn = Number(w);
        const hn = Number(h);
        if (!Number.isInteger(wn) || !Number.isInteger(hn) || wn < 1 || hn < 1) {
          return "Type a width and a height in pixels.";
        }
        if (wn > 16384 || hn > 16384) return "Use 1 to 16384 pixels.";
        return { width: wn, height: hn };
      }
    }
  };

  const submit = () => {
    if (busy) return;
    const a = answer();
    if (typeof a === "string") {
      setProblem(a);
      return;
    }
    setBusy(true);
    setProblem(null);
    submitQuestion(ask.action, a)
      .then(() => setPassword(""))
      .catch((e) => {
        setProblem(typeof e === "string" ? e : "Couldn’t start. Try again.");
        setBusy(false);
      });
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      void dismiss();
    } else if (e.key === "Enter" && e.target instanceof HTMLInputElement) {
      e.preventDefault();
      submit();
    }
  };

  return (
    <div
      className={`card panel ask-card ui${ask.inMore ? " in-more" : ""}`}
      onChange={() => setProblem(null)}
      onKeyDown={onKey}
    >
      <div className="more-head">
        <span className="more-title" title={ask.title}>{ask.title}</span>
        <button
          type="button"
          className="more-close"
          aria-label="Close"
          onClick={() => void dismiss()}
        >
          ✕
        </button>
      </div>
      <div className="mono more-meta">{ask.meta}</div>

      {ask.question === "password" && (
        <label className="ask-field">
          <span className="lab">Password</span>
          <input
            ref={first}
            type="password"
            className="ask-input"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="new-password"
          />
        </label>
      )}

      {ask.question === "trim" && (
        <div className="ask-pair">
          <label className="ask-field">
            <span className="lab">Start</span>
            <input
              ref={first}
              className="ask-input mono"
              value={start}
              onChange={(e) => setStart(e.target.value)}
              placeholder="0:00"
            />
          </label>
          <span className="ask-sep">→</span>
          <label className="ask-field">
            <span className="lab">End</span>
            <input
              className="ask-input mono"
              value={end}
              onChange={(e) => setEnd(e.target.value)}
              placeholder="1:30"
            />
          </label>
        </div>
      )}

      {ask.question === "size" && (
        <div className="ask-pair">
          <label className="ask-field grow">
            <span className="lab">Under</span>
            <input
              ref={first}
              className="ask-input mono"
              inputMode="decimal"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              placeholder={unit === "kb" ? "300" : "15"}
            />
          </label>
          <div className="ask-units" role="radiogroup" aria-label="Unit">
            {(["kb", "mb"] as const).map((u) => (
              <button
                type="button"
                key={u}
                role="radio"
                aria-checked={unit === u}
                className={`ch mono${unit === u ? " on" : ""}`}
                onClick={() => { setProblem(null); setUnit(u); }}
              >
                {u.toUpperCase()}
              </button>
            ))}
          </div>
        </div>
      )}

      {ask.question === "resize" && (
        <div className="ask-pair">
          <label className="ask-field">
            <span className="lab">Width</span>
            <input
              ref={first}
              className="ask-input mono"
              inputMode="numeric"
              value={w}
              onChange={(e) => setW(e.target.value)}
            />
          </label>
          <span className="ask-sep">×</span>
          <label className="ask-field">
            <span className="lab">Height</span>
            <input
              className="ask-input mono"
              inputMode="numeric"
              value={h}
              onChange={(e) => setH(e.target.value)}
            />
          </label>
          <span className="mono ask-px">px</span>
        </div>
      )}

      {problem && <div className="ask-problem" role="alert">{problem}</div>}

      <div className="fr ask-makes" title={makes}>makes {makes}</div>

      <div className="more-foot">
        <span>Esc to close</span>
        <button type="button" className="ask-go" disabled={busy} onClick={submit}>
          <span className="kbd">Enter</span> makes it
        </button>
      </div>
    </div>
  );
}
