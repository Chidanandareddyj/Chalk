import { useEffect, useMemo, useRef, useState } from "react";
import type { MorePayload, MoreRow } from "../window";
import { highlight } from "../lib/ask";
import { filterActions } from "../lib/search";
import { dismiss, runMoreAction } from "../lib/ipc";

function SearchIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="7" cy="7" r="5.2" fill="none" stroke="#AAB5AC" strokeWidth="1.6" />
      <path d="M11,11 L15,15" stroke="#AAB5AC" strokeWidth="1.6" />
    </svg>
  );
}

export function MorePanel({
  more,
  initialQuery = "",
}: {
  more: MorePayload;
  initialQuery?: string;
}) {
  const rows = useMemo(() => more.groups.flatMap((g) => g.rows), [more]);
  const [query, setQuery] = useState(initialQuery);
  const searching = query.trim().length > 0;
  const results = filterActions(rows, query);
  const [selected, setSelected] = useState(searching ? 0 : -1);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    input.current?.focus();
  }, []);

  useEffect(() => {
    const active = list.current?.querySelector(".on");
    if (active) active.scrollIntoView({ block: "nearest" });
    else list.current?.scrollTo(0, 0);
  }, [query, selected]);

  const pick = (row: MoreRow | undefined) => {
    if (!row || busy) return;
    setProblem(null);
    setBusy(true);
    runMoreAction(row.id).catch((e) => {
      setBusy(false);
      setProblem(typeof e === "string" ? e : "Couldn’t start. Try again.");
    });
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      void dismiss();
    } else if (e.target === input.current) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const delta = e.key === "ArrowDown" ? 1 : -1;
        setSelected((i) => Math.min(results.length - 1, Math.max(0, i + delta)));
      } else if (e.key === "Enter") {
        e.preventDefault();
        pick(results[selected]);
      }
    }
  };

  return (
    <div className="card panel more-panel ui" onKeyDown={onKey}>
      <div className="more-head">
        <span className="more-title" title={more.title}>{more.title}</span>
        <button
          type="button"
          className="more-close"
          aria-label="Close"
          onClick={() => void dismiss()}
        >
          ✕
        </button>
      </div>
      <div className="mono more-meta">{more.meta}</div>

      <label className="msrch f">
        <SearchIcon />
        <input
          ref={input}
          className="msrch-input"
          value={query}
          placeholder={`Search ${more.total} actions`}
          aria-label="Search actions"
          onChange={(e) => {
            setQuery(e.target.value);
            setSelected(e.target.value.trim() ? 0 : -1);
            setProblem(null);
          }}
          spellCheck={false}
          autoComplete="off"
        />
        {searching ? (
          <span className="mono msrch-count" role="status">
            {results.length} of {more.total}
          </span>
        ) : (
          <span className="kbd">Esc</span>
        )}
      </label>

      <span className="sr-only" role="status">
        {results[selected]?.label} {results[selected]?.tag}
      </span>
      <div className="more-list" ref={list}>
        {searching ? (
          <>
            <div className="grp">
              <span>Results</span>
              <span />
            </div>
            <div className="more-results">
              {results.map((r, i) => (
                <button
                  type="button"
                  disabled={busy}
                  key={r.id}
                  className={`mrow${i === selected ? " on" : ""}`}
                  onMouseMove={() => setSelected(i)}
                  onFocus={() => setSelected(i)}
                  onClick={() => pick(r)}
                >
                  <div>
                    <div className="t">
                      {highlight(r.label, query).map((p, k) =>
                        p.mark ? <mark key={k}>{p.text}</mark> : <span key={k}>{p.text}</span>,
                      )}
                      {r.tag && <small className="mono"> {r.tag}</small>}
                    </div>
                    <div className="d" title={r.desc}>{r.desc}</div>
                  </div>
                  {i === selected && <span className="kbd kbd-on">Enter</span>}
                </button>
              ))}
              {results.length === 0 && (
                <div className="more-none" role="status">Nothing matches “{query.trim()}”.</div>
              )}
            </div>
            <div className="more-hint">{more.hint}</div>
          </>
        ) : (
          more.groups.map((g) => (
            <div key={g.title}>
              <div className="grp">
                <span>{g.title}</span>
                <span>{g.rows.length}</span>
              </div>
              <div className="chips">
                {g.rows.map((r) => {
                  const i = rows.indexOf(r);
                  const cls = [
                    "ch",
                    r.mono ? "mono" : "",
                    r.asks && r.mono === false && r.label.startsWith("Custom") ? "dashed" : "",
                    i === selected ? "on" : "",
                  ]
                    .filter(Boolean)
                    .join(" ");
                  return (
                    <button
                      type="button"
                      key={r.id}
                      className={cls}
                      disabled={busy}
                      onFocus={() => setSelected(i)}
                      title={r.desc}
                      onClick={() => pick(r)}
                    >
                      {r.label}
                      {r.tag && <small>{r.tag}</small>}
                    </button>
                  );
                })}
              </div>
            </div>
          ))
        )}
      </div>
      {problem && <div className="ask-problem" role="alert">{problem}</div>}

      <div className="more-foot">
        <span>{searching ? "↑↓ to move · Esc to close" : "Type to filter · ↑↓ to move"}</span>
        <span>
          <span className="kbd">Enter</span> makes it
        </span>
      </div>
    </div>
  );
}
