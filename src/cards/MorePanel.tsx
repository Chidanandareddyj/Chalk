import { useEffect, useMemo, useRef, useState } from "react";
import type { ActionId, MorePayload, MoreRow } from "../window";
import { highlight } from "../lib/ask";
import { dismiss, runMoreAction, searchMore } from "../lib/ipc";

function SearchIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="7" cy="7" r="5.2" fill="none" stroke="#AAB5AC" strokeWidth="1.6" />
      <path d="M11,11 L15,15" stroke="#AAB5AC" strokeWidth="1.6" />
    </svg>
  );
}

function localSearch(rows: MoreRow[], q: string): ActionId[] {
  const query = q.trim().toLowerCase();
  return rows
    .filter((r) => (r.label + " " + r.tag).toLowerCase().includes(query))
    .map((r) => r.id);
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
  const [matches, setMatches] = useState<ActionId[]>(() =>
    initialQuery ? localSearch(rows, initialQuery) : [],
  );
  const [selected, setSelected] = useState(initialQuery ? 0 : -1);
  const [problem, setProblem] = useState<string | null>(null);
  const latest = useRef(query);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
  }, []);

  useEffect(() => {
    latest.current = query;
    if (!query.trim()) {
      setMatches([]);
      setSelected(-1);
      return;
    }
    searchMore(query)
      .then((ids) => {
        if (latest.current !== query) return;
        setMatches(ids);
        setSelected(0);
      })
      .catch(() => {
        if (latest.current !== query) return;
        setMatches(localSearch(rows, query));
        setSelected(0);
      });
  }, [query, rows]);

  const searching = query.trim().length > 0;
  const results = searching
    ? matches
        .map((id) => rows.find((r) => r.id === id))
        .filter((r): r is MoreRow => !!r)
    : rows;

  const pick = (row: MoreRow | undefined) => {
    if (!row) return;
    setProblem(null);
    runMoreAction(row.id).catch((e) => setProblem(String(e)));
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      void dismiss();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelected((s) => Math.min(results.length - 1, s + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelected((s) => Math.max(0, s - 1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      pick(results[selected]);
    }
  };

  return (
    <div className="card panel more-panel ui" onKeyDown={onKey}>
      <div className="more-head">
        <span className="more-title">{more.title}</span>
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
          onChange={(e) => setQuery(e.target.value)}
          spellCheck={false}
          autoComplete="off"
        />
        {searching ? (
          <span className="mono msrch-count">
            {results.length} of {more.total}
          </span>
        ) : (
          <span className="kbd">Esc</span>
        )}
      </label>

      {searching ? (
        <>
          <div className="grp">
            <span>Results</span>
            <span />
          </div>
          <div className="more-results">
            {results.map((r, i) => (
              <div
                key={r.id}
                className={`mrow${i === selected ? " on" : ""}`}
                onMouseEnter={() => setSelected(i)}
                onClick={() => pick(r)}
              >
                <div>
                  <div className="t">
                    {highlight(r.label, query).map((p, k) =>
                      p.mark ? <mark key={k}>{p.text}</mark> : <span key={k}>{p.text}</span>,
                    )}
                    {r.tag && <small className="mono"> {r.tag}</small>}
                  </div>
                  <div className="d">{r.desc}</div>
                </div>
                {i === selected && <span className="kbd kbd-on">Enter</span>}
              </div>
            ))}
            {results.length === 0 && (
              <div className="more-none">Nothing matches “{query.trim()}”.</div>
            )}
          </div>
          <div className="fr more-hint">{more.hint}</div>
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

      {problem && <div className="ask-problem">{problem}</div>}

      <div className="more-foot">
        <span>{searching ? "↑↓ to move · Esc to close" : "Type to filter · ↑↓ to move"}</span>
        <span>
          <span className="kbd">Enter</span> makes it
        </span>
      </div>
    </div>
  );
}
