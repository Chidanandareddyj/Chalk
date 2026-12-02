import { useEffect, useRef, useState } from "react";
import "./tokens.css";
import "./App.css";
import type {
  DonePayload,
  ErrorPayload,
  ProgressPayload,
  Surface,
  UiShowPayload,
} from "./window";
import { getCurrentCard, onUiHide, onUiProgress, onUiShow } from "./lib/ipc";
import { ProgressCard } from "./cards/ProgressCard";
import { DoneCard } from "./cards/DoneCard";
import { ErrorCard } from "./cards/ErrorCard";
import { dismiss } from "./lib/ipc";

type CardState = {
  surface: Surface;
  payload: unknown;
};

const DEMO_PAYLOADS: Record<string, { surface: Surface; payload: unknown }> = {
  progress: {
    surface: "progress",
    payload: {
      jobId: "demo",
      title: "Shrinking to fit 100 KB",
      subtitle: "photo.png → photo-100kb.jpg",
      percent: 58,
      elapsedMs: 1000,
      nFiles: 1,
    } satisfies ProgressPayload,
  },
  done: {
    surface: "done",
    payload: {
      jobId: "demo",
      badge: "UNDER 100 KB",
      outputName: "photo-100kb.jpg",
      sourceLabel: "Saved next to photo.png. Original unchanged.",
      oldSizeBytes: 2516582,
      newSizeBytes: 98304,
      primaryOutputPath: "C:\\demo\\photo-100kb.jpg",
      outputPaths: ["C:\\demo\\photo-100kb.jpg"],
      nFiles: 1,
    } satisfies DonePayload,
  },
  error: {
    surface: "error",
    payload: {
      jobId: "demo",
      title: "Couldn't read intro.mp4",
      body: "The video stops partway through, so it may be damaged or still downloading. Nothing was made.",
      meta: "intro.mp4 is unchanged · Fit under 10 MB",
      elapsedMs: 3000,
      originalPath: "C:\\demo\\intro.mp4",
    } satisfies ErrorPayload,
  },
};

function demoState(): CardState | null {
  const demo = new URLSearchParams(window.location.search).get("demo");
  return demo ? (DEMO_PAYLOADS[demo] ?? null) : null;
}

export default function App() {
  const [card, setCard] = useState<CardState | null>(() => demoState());
  const [elapsedMs, setElapsedMs] = useState(0);
  const jobIdRef = useRef<string | null>(null);
  const stateTouchedRef = useRef(false);

  useEffect(() => {
    const unlistenShow = onUiShow((p: UiShowPayload) => {
      stateTouchedRef.current = true;
      setCard({ surface: p.surface, payload: p.payload });
    });
    const unlistenProgress = onUiProgress((p: ProgressPayload) => {
      setCard((prev) => {
        const prevJob =
          prev?.surface === "progress" ? (prev.payload as ProgressPayload) : null;
        const merged =
          prevJob && prevJob.jobId === p.jobId ? { ...prevJob, ...p } : p;
        return { surface: "progress", payload: merged };
      });
      stateTouchedRef.current = true;
      setElapsedMs(p.elapsedMs);
    });
    const unlistenHide = onUiHide(() => {
      stateTouchedRef.current = true;
      setCard(null);
    });
    if (!new URLSearchParams(window.location.search).has("demo")) {
      void getCurrentCard().then((p) => {
        if (!p || stateTouchedRef.current) return;
        setCard({ surface: p.surface, payload: p.payload });
        if (p.surface === "progress") {
          const prog = p.payload as ProgressPayload;
          if (typeof prog.elapsedMs === "number") setElapsedMs(prog.elapsedMs);
        }
      }).catch(() => {});
    }
    return () => {
      void unlistenShow.then((f) => f());
      void unlistenProgress.then((f) => f());
      void unlistenHide.then((f) => f());
    };
  }, []);

  const progressPayload =
    card?.surface === "progress" ? (card.payload as ProgressPayload) : null;
  const jobId = progressPayload?.jobId ?? null;

  useEffect(() => {
    if (jobId !== jobIdRef.current) {
      jobIdRef.current = jobId;
      if (progressPayload) setElapsedMs(progressPayload.elapsedMs);
    }
  }, [jobId, progressPayload]);

  useEffect(() => {
    if (!progressPayload) return;
    const t = setInterval(() => setElapsedMs((e) => e + 500), 500);
    return () => clearInterval(t);
  }, [progressPayload !== null]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && (card?.surface === "done" || card?.surface === "error")) {
        void dismiss();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [card?.surface]);

  const shownProgress =
    card?.surface === "progress" && progressPayload
      ? { ...progressPayload, elapsedMs }
      : null;

  return (
    <div className="app">
      {shownProgress && <ProgressCard job={shownProgress} />}
      {card?.surface === "done" && <DoneCard job={card.payload as DonePayload} />}
      {card?.surface === "error" && <ErrorCard job={card.payload as ErrorPayload} />}
    </div>
  );
}
