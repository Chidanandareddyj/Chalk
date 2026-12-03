import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import "./sections.css";

type Shot = {
  file: string;
  title: string;
  text: string;
};

const SHOTS: Shot[] = [
  {
    file: "chalk-store-01-drop-on-the-corner",
    title: "Drop a file on the corner.",
    text: "Drag a photo, video, PDF, Word or audio file onto the puck. A wheel of actions opens.",
  },
  {
    file: "chalk-store-02-working",
    title: "See it work.",
    text: "A small card shows what Chalk is doing and how far along it is. Cancel any time.",
  },
  {
    file: "chalk-store-03-done",
    title: "Done. Original untouched.",
    text: "The new file is saved next to the original. Open it, show it, copy it or undo it.",
  },
  {
    file: "chalk-store-04-more-actions",
    title: "Every action, one search away.",
    text: "The More panel lists every action for the file. Type to filter, Enter to run.",
  },
  {
    file: "chalk-store-05-settings",
    title: "Choose your corner.",
    text: "Top left, top right, bottom left or bottom right. Start with Windows is optional.",
  },
  {
    file: "chalk-store-06-tray-hint",
    title: "A hint when you need it.",
    text: "Click the tray icon or the puck for a reminder. Right-click the tray icon for Settings, Pause and Quit.",
  },
];

function mediaPath(file: string, width: 900 | 1600) {
  return `/media/${file}-${width}.webp`;
}

function srcSet(file: string) {
  return `${mediaPath(file, 900)} 900w, ${mediaPath(file, 1600)} 1600w`;
}

function Chevron({ direction }: { direction: "left" | "right" }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d={direction === "left" ? "M10 3 5 8l5 5" : "M6 3l5 5-5 5"}
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function CloseMark() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d="m4 4 8 8M12 4l-8 8"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
      />
    </svg>
  );
}

export default function Screenshots() {
  const [open, setOpen] = useState<number | null>(null);
  const isOpen = open !== null;
  const railRef = useRef<HTMLDivElement>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const triggerRef = useRef<HTMLElement | null>(null);

  const openAt = useCallback((index: number) => {
    triggerRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setOpen(index);
  }, []);

  const close = useCallback(() => {
    setOpen(null);
    const trigger = triggerRef.current;
    if (trigger) {
      window.requestAnimationFrame(() => trigger.focus());
    }
  }, []);

  const step = useCallback((delta: number) => {
    setOpen((current) =>
      current === null ? null : (current + delta + SHOTS.length) % SHOTS.length,
    );
  }, []);

  useEffect(() => {
    if (!isOpen) return;

    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    closeRef.current?.focus();

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        close();
        return;
      }
      if (event.key === "ArrowRight") {
        event.preventDefault();
        step(1);
        return;
      }
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        step(-1);
        return;
      }
      if (event.key !== "Tab") return;

      const dialog = dialogRef.current;
      if (!dialog) return;
      const focusable = Array.from(dialog.querySelectorAll<HTMLElement>("button:not([disabled])"));
      if (focusable.length === 0) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];

      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };

    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      document.body.style.overflow = previousOverflow;
    };
  }, [isOpen, close, step]);

  const scrollRail = (direction: 1 | -1) => {
    const rail = railRef.current;
    if (!rail) return;
    const first = rail.querySelector<HTMLElement>(".shots-item");
    const amount = first ? first.offsetWidth + 20 : rail.clientWidth * 0.8;
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    rail.scrollBy({ left: direction * amount, behavior: reduceMotion ? "auto" : "smooth" });
  };

  const shot = open === null ? null : SHOTS[open];

  return (
    <section id="screenshots" className="section section--dark shots">
      <div className="container shots-head">
        <div className="shots-head-copy">
          <p className="eyebrow">App screens</p>
          <h2 className="section-title">A look around.</h2>
          <p className="section-lede">Screens from the app. Click any one to see it larger.</p>
        </div>
        <div className="shots-tools">
          <span className="shots-hint">Scroll</span>
          <button
            className="shots-arrow"
            type="button"
            onClick={() => scrollRail(-1)}
            aria-label="Scroll screenshots left"
          >
            <Chevron direction="left" />
          </button>
          <button
            className="shots-arrow"
            type="button"
            onClick={() => scrollRail(1)}
            aria-label="Scroll screenshots right"
          >
            <Chevron direction="right" />
          </button>
        </div>
      </div>

      <div className="shots-rail" ref={railRef}>
        <ul className="shots-row">
          {SHOTS.map((item, index) => (
            <li className="shots-item" key={item.file}>
              <button
                className="shots-figure"
                type="button"
                onClick={() => openAt(index)}
                aria-label={`${item.title} ${item.text}`}
              >
                <span className="shots-frame">
                  <img
                    src={mediaPath(item.file, 1600)}
                    srcSet={srcSet(item.file)}
                    sizes="(max-width: 760px) 84vw, 620px"
                    width={1920}
                    height={1080}
                    loading="lazy"
                    decoding="async"
                    alt=""
                  />
                </span>
                <span className="shots-caption">
                  <span className="shots-title">{item.title}</span>
                  <span className="shots-text">{item.text}</span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      </div>

      {isOpen &&
        shot &&
        createPortal(
          <div
            className="shots-lb"
            onClick={(event) => {
              if (event.target === event.currentTarget) close();
            }}
          >
            <div
              className="shots-lb-panel"
              role="dialog"
              aria-modal="true"
              aria-labelledby="shots-lb-title"
              aria-describedby="shots-lb-caption"
              ref={dialogRef}
            >
              <div className="shots-lb-bar">
                <span className="shots-lb-count">Screenshot</span>
                <button
                  className="shots-lb-close"
                  type="button"
                  onClick={close}
                  aria-label="Close screenshot"
                  ref={closeRef}
                >
                  <CloseMark />
                </button>
              </div>

              <figure className="shots-lb-figure">
                <div className="shots-lb-frame">
                  <img
                    src={mediaPath(shot.file, 1600)}
                    srcSet={srcSet(shot.file)}
                    sizes="(max-width: 1200px) 96vw, 1180px"
                    width={1920}
                    height={1080}
                    decoding="async"
                    alt={shot.title}
                  />
                </div>
                <figcaption className="shots-lb-foot">
                  <div className="shots-lb-caption">
                    <strong id="shots-lb-title">{shot.title}</strong>
                    <span id="shots-lb-caption">{shot.text}</span>
                  </div>
                  <div className="shots-lb-nav">
                    <button
                      className="shots-lb-step"
                      type="button"
                      onClick={() => step(-1)}
                      aria-label="Previous screenshot"
                    >
                      <Chevron direction="left" />
                    </button>
                    <button
                      className="shots-lb-step"
                      type="button"
                      onClick={() => step(1)}
                      aria-label="Next screenshot"
                    >
                      <Chevron direction="right" />
                    </button>
                  </div>
                </figcaption>
              </figure>
            </div>
          </div>,
          document.body,
        )}
    </section>
  );
}
