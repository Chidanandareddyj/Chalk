import { useEffect, useRef, useState } from "react";
import "./tokens.css";
import "./App.css";
import type {
  AskPayload,
  DonePayload,
  HintPayload,
  MorePayload,
  ErrorPayload,
  ProgressPayload,
  Surface,
  UiShowPayload,
} from "./window";
import { getCurrentCard, onUiHide, onUiProgress, onUiShow } from "./lib/ipc";
import { ProgressCard } from "./cards/ProgressCard";
import { DoneCard } from "./cards/DoneCard";
import { ErrorCard } from "./cards/ErrorCard";
import { MorePanel } from "./cards/MorePanel";
import { AskCard } from "./cards/AskCard";
import { SettingsPanel } from "./cards/SettingsPanel";
import { HintCard } from "./cards/HintCard";
import { closesOnAway, shouldDismissOnBlur } from "./lib/away";
import { dismiss } from "./lib/ipc";

type CardState = {
  surface: Surface;
  payload: unknown;
};

const DEMO_MORE: MorePayload = {
  title: "What should photo.png become?",
  meta: "PNG · 2.4 MB",
  total: 17,
  hint: "Not it? Try “ico”, “webp” or “kb”.",
  groups: [
    {
      title: "Convert to",
      rows: [
        ["imageJpg", "JPG", "Convert to JPG → photo.jpg"],
        ["imagePdf", "PDF", "One page, the photo at full size → photo.pdf"],
        ["imageWebp", "WebP", "Smaller file, same look → photo.webp"],
        ["imageAvif", "AVIF", "Very small, newer format → photo.avif"],
        ["imageTiff", "TIFF", "Lossless, for print → photo.tiff"],
        ["imageGif", "GIF", "Simple picture, 256 colours → photo.gif"],
        ["imageBmp", "BMP", "Plain bitmap, no compression → photo.bmp"],
        ["imageIco", "ICO", "Windows icon, up to 256 px → photo.ico"],
      ].map(([id, label, desc]) => ({ id, label, desc, tag: "", mono: false, asks: false })),
    },
    {
      title: "Fit under a size",
      rows: [
        ...["50 KB", "100 KB", "200 KB", "500 KB", "1 MB", "2 MB"].map((label) => ({
          id: `imageFit${label.replace(" ", "").replace("KB", "Kb").replace("MB", "Mb")}`,
          label,
          desc: `Fit under ${label} as JPG → photo-${label.replace(" ", "").toLowerCase()}.jpg`,
          tag: "",
          mono: true,
          asks: false,
        })),
        { id: "imageFitCustom", label: "Custom size…", desc: "Fit under a size you type", tag: "", mono: false, asks: true },
      ],
    },
    {
      title: "Edit",
      rows: [
        { id: "imageCompress", label: "Compress", desc: "Smaller, same format → photo-compressed.png", tag: "", mono: false, asks: false },
        { id: "imageResize", label: "Resize to exact size…", desc: "Width × height you type", tag: "", mono: false, asks: true },
      ],
    },
  ],
};

const demoAsk = (question: AskPayload["question"], extra: Partial<AskPayload>): AskPayload => ({
  action: "pdfPassword",
  question,
  title: "",
  meta: "",
  makes: "",
  unit: "",
  durationMs: null,
  width: null,
  height: null,
  inMore: false,
  ...extra,
});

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
  more: { surface: "more", payload: DEMO_MORE },
  password: {
    surface: "ask",
    payload: demoAsk("password", {
      title: "Lock resume.pdf",
      meta: "Needed to open the copy · never saved",
      makes: "resume-protected.pdf",
    }),
  },
  trim: {
    surface: "ask",
    payload: demoAsk("trim", {
      action: "audioTrim",
      title: "Trim talk.m4a",
      meta: "Length 3:12",
      makes: "talk-trim.m4a",
      durationMs: 192000,
    }),
  },
  size: {
    surface: "ask",
    payload: demoAsk("size", {
      action: "imageFitCustom",
      title: "Fit photo.png under…",
      meta: "Now 2.4 MB",
      makes: "photo{size}.jpg",
      unit: "kb",
      inMore: true,
    }),
  },
  resize: {
    surface: "ask",
    payload: demoAsk("resize", {
      action: "imageResize",
      title: "Resize photo.png to…",
      meta: "Now 4032 × 3024 px",
      makes: "photo-{w}x{h}.png",
      width: 4032,
      height: 3024,
      inMore: true,
    }),
  },
  hint: { surface: "hint", payload: { paused: false } satisfies HintPayload },
  paused: { surface: "hint", payload: { paused: true } satisfies HintPayload },
  welcome: { surface: "welcome", payload: { paused: false, welcome: true } satisfies HintPayload },
  settings: { surface: "settings", payload: {} },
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

  // Hint and Settings close on Esc and on click-away. The demo pages stay up.
  const awaySurface = card?.surface;
  useEffect(() => {
    if (!closesOnAway(awaySurface)) return;
    if (new URLSearchParams(window.location.search).has("demo")) return;
    const shownAt = Date.now();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") void dismiss();
    };
    const onBlur = () => {
      if (shouldDismissOnBlur(shownAt, Date.now())) void dismiss();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("blur", onBlur);
    };
  }, [awaySurface]);

  const shownProgress =
    card?.surface === "progress" && progressPayload
      ? { ...progressPayload, elapsedMs }
      : null;

  return (
    <div className="app">
      {shownProgress && <ProgressCard job={shownProgress} />}
      {card?.surface === "done" && <DoneCard job={card.payload as DonePayload} />}
      {card?.surface === "error" && <ErrorCard job={card.payload as ErrorPayload} />}
      {card?.surface === "more" && (
        <MorePanel
          key={(card.payload as MorePayload).title}
          more={card.payload as MorePayload}
          initialQuery={new URLSearchParams(window.location.search).get("q") ?? ""}
        />
      )}
      {card?.surface === "ask" && (
        <AskCard
          key={`${(card.payload as AskPayload).action}-${(card.payload as AskPayload).title}`}
          ask={card.payload as AskPayload}
        />
      )}
      {card?.surface === "settings" && <SettingsPanel />}
      {(card?.surface === "hint" || card?.surface === "welcome") && (
        <HintCard hint={card.payload as HintPayload} />
      )}
    </div>
  );
}
