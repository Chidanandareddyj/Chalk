import { useEffect, useRef, useState } from "react";
import type { CSSProperties, KeyboardEvent as ReactKeyboardEvent, PointerEvent as ReactPointerEvent } from "react";
import "./demo.css";

type DemoAction = {
  id: string;
  label: string;
  sub: string;
  output?: string;
  result: string;
};

// The image wheel labels and order mirror src-tauri/src/catalog.rs.
const ACTIONS: DemoAction[] = [
  { id: "imageJpg", label: "JPG", sub: "Convert", output: "photo.jpg", result: "Converting to JPG" },
  { id: "imagePdf", label: "PDF", sub: "Convert", output: "photo.pdf", result: "Making a PDF" },
  { id: "imageWebp", label: "WebP", sub: "Convert", output: "photo.webp", result: "Converting to WebP" },
  { id: "imageCompress", label: "Compress", sub: "Edit", output: "photo-compressed.png", result: "Compressing photo.png" },
  { id: "more", label: "More", sub: "All actions", result: "Opening image actions" },
  { id: "imageFit1Mb", label: "1 MB", sub: "Fit under", output: "photo-1mb.jpg", result: "Shrinking to fit 1 MB" },
  { id: "imageFit100Kb", label: "100 KB", sub: "Fit under", output: "photo-100kb.jpg", result: "Shrinking to fit 100 KB" },
  { id: "imageFit50Kb", label: "50 KB", sub: "Fit under", output: "photo-50kb.jpg", result: "Shrinking to fit 50 KB" },
];

type Stage = "idle" | "wheel" | "working" | "done";

function ChalkMark() {
  return (
    <svg viewBox="0 0 44 44" aria-hidden="true" focusable="false">
      <circle cx="22" cy="22" r="14" fill="none" stroke="currentColor" strokeWidth="3" strokeDasharray="4 4" />
      <circle cx="22" cy="22" r="3.25" fill="currentColor" />
      <circle cx="22" cy="8" r="2.7" fill="var(--yellow)" />
    </svg>
  );
}

function FolderIcon() {
  return (
    <svg viewBox="0 0 22 18" aria-hidden="true" focusable="false">
      <path d="M1.5 3.5h7l2 2h10v10.7H1.5z" fill="currentColor" />
      <path d="M1.5 5.5h19" stroke="var(--slate)" strokeWidth="1.2" opacity=".35" />
    </svg>
  );
}

function PhotoThumb() {
  return (
    <svg viewBox="0 0 64 44" aria-hidden="true" focusable="false">
      <rect x="1" y="1" width="62" height="42" rx="3" fill="#d8dfcf" />
      <circle cx="47" cy="13" r="5" fill="#e8b64c" />
      <path d="M3 37 19 19l9 9 11-13 22 22v4H3z" fill="#566e68" />
      <path d="m12 37 16-14 7 7 8-8 17 17v3H12z" fill="#263c38" />
      <path d="M1 35h62v7H1z" fill="#b9aa85" opacity=".75" />
    </svg>
  );
}

function FileGlyph({ type }: { type: "pdf" | "doc" | "video" }) {
  const label = type === "pdf" ? "PDF" : type === "doc" ? "DOCX" : "▶";
  const color = type === "pdf" ? "#e78b79" : type === "doc" ? "#93b3a8" : "#d9b56b";
  return (
    <span className="demo-file-glyph" style={{ "--glyph-color": color } as CSSProperties & { "--glyph-color": string }} aria-hidden="true">
      <span>{label}</span>
    </span>
  );
}

function fileNameFor(action: DemoAction) {
  return action.output ?? "Image actions";
}

function fileTypeFor(action: DemoAction) {
  if (!action.output) return "Action list";
  const extension = action.output.split(".").pop()?.toUpperCase();
  return `${extension ?? "Image"} File`;
}

export default function DemoStub() {
  const [stage, setStage] = useState<Stage>("idle");
  const [activeIndex, setActiveIndex] = useState(6);
  const [dragging, setDragging] = useState(false);
  const [progress, setProgress] = useState(0);
  const [ghostPoint, setGhostPoint] = useState({ x: 0, y: 0 });
  const sceneRef = useRef<HTMLDivElement>(null);
  const sourceRef = useRef<HTMLButtonElement>(null);
  const puckRef = useRef<HTMLButtonElement>(null);
  const wheelRef = useRef<HTMLDivElement>(null);
  const tileRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const dragOrigin = useRef<{ x: number; y: number } | null>(null);
  const dragStarted = useRef(false);
  const selectedAction = ACTIONS[activeIndex];

  useEffect(() => {
    if (stage !== "working") return;
    setProgress(0);
    const startedAt = performance.now();
    const timer = window.setInterval(() => {
      const elapsed = performance.now() - startedAt;
      setProgress(Math.min(100, Math.round((elapsed / 2200) * 100)));
    }, 80);
    const finish = window.setTimeout(() => {
      setProgress(100);
      setStage("done");
    }, 2250);
    return () => {
      window.clearInterval(timer);
      window.clearTimeout(finish);
    };
  }, [stage]);

  function openWheel(focusTile = false) {
    setActiveIndex(6);
    setStage("wheel");
    if (focusTile) {
      window.requestAnimationFrame(() => tileRefs.current[6]?.focus());
    }
  }

  function reset() {
    setStage("idle");
    setDragging(false);
    setProgress(0);
    setActiveIndex(6);
  }

  function chooseAction(index = activeIndex) {
    const action = ACTIONS[index];
    setActiveIndex(index);
    if (action.id === "more") {
      setStage("done");
      return;
    }
    setStage("working");
  }

  function insidePuck(x: number, y: number) {
    const rect = puckRef.current?.getBoundingClientRect();
    return !!rect && x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
  }

  function updateGhost(x: number, y: number) {
    const rect = sceneRef.current?.getBoundingClientRect();
    if (rect) setGhostPoint({ x: x - rect.left, y: y - rect.top });
  }

  function onSourcePointerDown(event: ReactPointerEvent<HTMLButtonElement>) {
    if (event.button !== 0) return;
    event.preventDefault();
    dragOrigin.current = { x: event.clientX, y: event.clientY };
    dragStarted.current = false;
    updateGhost(event.clientX, event.clientY);
    event.currentTarget.setPointerCapture(event.pointerId);
  }

  function onSourcePointerMove(event: ReactPointerEvent<HTMLButtonElement>) {
    if (!dragOrigin.current) return;
    const dx = event.clientX - dragOrigin.current.x;
    const dy = event.clientY - dragOrigin.current.y;
    if (!dragStarted.current && Math.hypot(dx, dy) > 8) {
      dragStarted.current = true;
      setDragging(true);
    }
    if (!dragStarted.current) return;
    updateGhost(event.clientX, event.clientY);
    if (insidePuck(event.clientX, event.clientY)) setStage("wheel");
    const hoveredTile = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-demo-action]");
    const hoveredIndex = hoveredTile ? ACTIONS.findIndex((action) => action.id === hoveredTile.dataset.demoAction) : -1;
    if (hoveredIndex >= 0) setActiveIndex(hoveredIndex);
  }

  function onSourcePointerUp(event: ReactPointerEvent<HTMLButtonElement>) {
    const wasDrag = dragStarted.current;
    dragOrigin.current = null;
    dragStarted.current = false;
    setDragging(false);

    if (!wasDrag) {
      openWheel(false);
      return;
    }

    const target = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-demo-action]");
    const tileIndex = target ? ACTIONS.findIndex((action) => action.id === target.dataset.demoAction) : -1;
    if (tileIndex >= 0) {
      chooseAction(tileIndex);
    } else if (insidePuck(event.clientX, event.clientY)) {
      openWheel(false);
    } else {
      setStage("idle");
    }
  }

  function onSourceKeyDown(event: ReactKeyboardEvent<HTMLButtonElement>) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      openWheel(true);
    }
  }

  function onTileKeyDown(event: ReactKeyboardEvent<HTMLButtonElement>, index: number) {
    let next: number | null = null;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") next = (index + 1) % ACTIONS.length;
    if (event.key === "ArrowLeft" || event.key === "ArrowUp") next = (index - 1 + ACTIONS.length) % ACTIONS.length;
    if (next !== null) {
      event.preventDefault();
      setActiveIndex(next);
      tileRefs.current[next]?.focus();
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      chooseAction(index);
    }
  }

  const isSampleFit = selectedAction.id === "imageFit100Kb";
  const sceneStyle = {
    "--ghost-x": `${ghostPoint.x}px`,
    "--ghost-y": `${ghostPoint.y}px`,
    "--progress": `${progress}%`,
    } as CSSProperties & { "--ghost-x": string; "--ghost-y": string; "--progress": string };

  return (
    <section id="try" className="section section--dark demo-section">
      <div className="container">
        <header className="demo-heading">
          <p className="eyebrow">Interactive demo</p>
          <h2 className="section-title">A small wheel. A new file.</h2>
          <p className="section-lede">
            Drag the sample photo to the corner puck. Pick an action and watch the new file appear beside it.
          </p>
        </header>

        <ol className="demo-steps" aria-label="Three steps">
          <li className={stage === "idle" ? "is-current" : ""}><span>1</span><i>Drag to the corner</i></li>
          <li className={stage === "wheel" ? "is-current" : ""}><span>2</span><i>Pick an action</i></li>
          <li className={stage === "working" || stage === "done" ? "is-current" : ""}><span>3</span><i>Done</i></li>
        </ol>

        <p id="demo-file-instructions" className="sr-only">
          Press Enter or Space to open the action wheel. Use the arrow keys to choose an action, then press Enter to start. On a touch screen, tap the file and then tap an action.
        </p>

        <div
          className={`demo-scene demo-scene--${stage}${dragging ? " is-dragging" : ""}`}
          ref={sceneRef}
          style={sceneStyle}
          role="group"
          aria-label="Interactive sample desktop"
        >
          <div className="demo-desktop-label"><span className="demo-live-dot" /> Sample desktop</div>

          <div className="demo-explorer" aria-label="Sample files folder">
            <div className="demo-window-title">
              <span className="demo-folder-icon"><FolderIcon /></span>
              <span>Sample files</span>
              <span className="demo-window-controls" aria-hidden="true"><i /> <i /> <i>×</i></span>
            </div>
            <div className="demo-address">
              <span aria-hidden="true">‹</span><span aria-hidden="true">›</span>
              <span className="demo-path">This PC <b>›</b> Pictures <b>›</b> Sample files</span>
              <span className="demo-search">Search Sample files</span>
            </div>
            <div className="demo-toolbar" aria-hidden="true"><span>＋ New</span><span>↕ Sort</span><span>▦ View</span><span>···</span></div>
            <div className="demo-file-area">
              <nav className="demo-nav" aria-label="Folders">
                <span>⌂ <b>Home</b></span><span>▧ <b>Gallery</b></span><hr />
                <span>▰ <b>Desktop</b></span><span>▰ <b>Downloads</b></span><span>▰ <b>Documents</b></span>
                <span className="demo-nav-active">▰ <b>Pictures</b></span><span className="demo-nav-indent">▰ <b>Sample files</b></span>
                <hr /><span>▰ <b>This PC</b></span>
              </nav>
              <div className="demo-file-list" role="group" aria-label="Files in Sample files">
                <button
                  type="button"
                  className={`demo-file demo-file--photo${dragging ? " is-source-hidden" : ""}`}
                  data-demo-file
                  aria-describedby="demo-file-instructions"
                  ref={sourceRef}
                  onPointerDown={onSourcePointerDown}
                  onPointerMove={onSourcePointerMove}
                  onPointerUp={onSourcePointerUp}
                  onPointerCancel={() => { dragOrigin.current = null; dragStarted.current = false; setDragging(false); setStage("idle"); }}
                  onKeyDown={onSourceKeyDown}
                  onClick={(event) => { if (event.detail === 0 && stage === "idle") openWheel(true); }}
                >
                  <span className="demo-photo-frame"><PhotoThumb /></span>
                  <span className="demo-file-copy"><strong>photo.png</strong><small>PNG File</small><small>2.4 MB</small></span>
                </button>
                {stage === "done" && selectedAction.output && (
                  <div className="demo-file demo-file--result" aria-label={`${selectedAction.output}, new file`}>
                    <span className="demo-photo-frame"><PhotoThumb /></span>
                    <span className="demo-file-copy"><strong>{selectedAction.output}</strong><small>{fileTypeFor(selectedAction)}</small><small>{isSampleFit ? "96 KB" : "New file"}</small></span>
                  </div>
                )}
                <div className="demo-file demo-file--video"><FileGlyph type="video" /><span className="demo-file-copy"><strong>intro.mp4</strong><small>MP4 File</small></span></div>
                <div className="demo-file demo-file--doc"><FileGlyph type="doc" /><span className="demo-file-copy"><strong>notes.docx</strong><small>Microsoft Word</small></span></div>
                <div className="demo-file demo-file--pdf"><FileGlyph type="pdf" /><span className="demo-file-copy"><strong>resume.pdf</strong><small>PDF Document</small></span></div>
              </div>
            </div>
            <div className="demo-window-status"><span>Sample files</span><span>photo.png selected · 2.4 MB</span><span className="demo-status-note">This preview does not change files</span></div>
          </div>

          <div className="demo-taskbar" aria-hidden="true"><span className="demo-windows-mark">▦</span><span className="demo-task-search">⌕ &nbsp; Search</span><span className="demo-task-folder"><FolderIcon /></span><span>◉</span><span>✉</span><span>▣</span><span>⚙</span><i /> <span>◜</span><span>ENG</span><span>◖</span><span>▰</span></div>

          <div className="demo-drop-zone">
            <span className="demo-drop-label">Drop here</span>
            <button
              type="button"
              className="demo-puck"
              ref={puckRef}
              aria-label={stage === "wheel" ? "Action wheel open" : "Corner puck. Drop the sample photo here."}
              onClick={() => stage === "idle" && openWheel(false)}
            >
              <ChalkMark />
            </button>
          </div>

          {stage === "wheel" && (
            <div className="demo-wheel" ref={wheelRef} role="group" aria-label="Image actions">
              <div className="demo-wheel-caption" aria-live="polite">
                <span className="demo-caption-text">
                  {selectedAction.output ? <>makes <strong>{selectedAction.output}</strong></> : <>opens <strong>image actions</strong></>}
                </span>
                <span className="demo-caption-scribble" aria-hidden="true" />
              </div>
              <div className="demo-wheel-ring" aria-hidden="true" />
              {ACTIONS.map((action, index) => (
                <button
                  key={action.id}
                  type="button"
                  className={`demo-tile demo-tile--${index}${activeIndex === index ? " is-active" : ""}`}
                  data-demo-action={action.id}
                  aria-label={action.output ? `${action.label}: makes ${action.output}` : `${action.label}: shows all image actions`}
                  aria-current={activeIndex === index ? "true" : undefined}
                  ref={(el) => { tileRefs.current[index] = el; }}
                  onPointerEnter={(event) => { if (event.pointerType === "mouse") setActiveIndex(index); }}
                  onFocus={() => setActiveIndex(index)}
                  onClick={() => chooseAction(index)}
                  onKeyDown={(event) => onTileKeyDown(event, index)}
                >
                  <span className="demo-tile-copy">
                    <strong>{action.label}</strong><small>{action.sub}</small>
                  </span>
                </button>
              ))}
              <div className="demo-wheel-hub" aria-hidden="true"><ChalkMark /></div>
            </div>
          )}

          {(stage === "working" || stage === "done") && (
            <div className={`demo-result-card ${stage === "done" ? "demo-result-card--done" : "demo-result-card--working"}`} aria-live="polite" aria-atomic="true">
              <div className="demo-card-topline">
                <span className="demo-card-label">{stage === "working" ? "Working" : "Done."}</span>
              </div>
              {stage === "working" ? (
                <>
                  <p className="demo-card-title">{selectedAction.result}</p>
                  <p className="demo-card-subtitle">photo.png <span>→</span> {fileNameFor(selectedAction)}</p>
                  <div
                    className="demo-progress-track"
                    role="progressbar"
                    aria-label={selectedAction.result}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={progress}
                  ><span /></div>
                  <div className="demo-progress-meta"><span>{fileNameFor(selectedAction)}</span></div>
                  <button className="demo-card-button demo-card-button--quiet" type="button" onClick={() => setStage("wheel")}>Cancel</button>
                </>
              ) : (
                <>
                  <p className="demo-card-title demo-card-title--done">{selectedAction.id === "more" ? "Image actions are ready." : "A new file is ready."}</p>
                  {isSampleFit ? (
                    <div className="demo-size-result"><s>2.4 MB</s><span aria-hidden="true">→</span><strong>96 KB</strong><em>UNDER 100 KB</em></div>
                  ) : (
                    <p className="demo-card-subtitle">{selectedAction.id === "more" ? "Image actions are ready to explore." : `Saved ${selectedAction.output} next to photo.png.`}</p>
                  )}
                  <p className="demo-card-subtitle">
                    {selectedAction.id === "more"
                      ? "The original stays unchanged."
                      : `Saved next to photo.png. Original unchanged.`}
                  </p>
                  <div className="demo-card-actions"><button className="demo-card-button demo-card-button--primary" type="button" onClick={reset}>Try again</button><button className="demo-card-button demo-card-button--quiet" type="button" onClick={reset}>Close</button></div>
                </>
              )}
            </div>
          )}

          {dragging && <div className="demo-drag-ghost" aria-hidden="true"><span className="demo-photo-frame"><PhotoThumb /></span><span>photo.png</span><b>+</b></div>}
        </div>

        <div className="demo-footnote">
          <p>The app makes a copy and leaves the original alone. This is a visual preview; it does not process files.</p>
          {stage !== "idle" && <button type="button" className="demo-reset" onClick={reset}>Try again <span aria-hidden="true">↺</span></button>}
        </div>
      </div>
    </section>
  );
}
