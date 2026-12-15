import { useEffect, useState } from "react";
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
  SettingsPayload,
  UiShowPayload,
} from "./window";
import { dismiss, getCurrentCard, onUiHide, onUiProgress, onUiShow } from "./lib/ipc";
import { ProgressCard } from "./cards/ProgressCard";
import { DoneCard } from "./cards/DoneCard";
import { ErrorCard } from "./cards/ErrorCard";
import { MorePanel } from "./cards/MorePanel";
import { AskCard } from "./cards/AskCard";
import { SettingsPanel } from "./cards/SettingsPanel";
import { HintCard } from "./cards/HintCard";
import { closesOnAway, shouldDismissOnBlur } from "./lib/away";
import { invoke, isTauri } from "@tauri-apps/api/core";

type CardState = {
  surface: Surface;
  payload: unknown;
};

const DEMO_MORE: MorePayload = {
  title: "What should photo.png become?",
  meta: "PNG · 2.4 MB",
  total: 19,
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
    {
      title: "Read the text",
      rows: [
        { id: "imageOcr", label: "Text", tag: "OCR", desc: "Read the text → photo.txt", mono: false, asks: false },
        { id: "imageSearchablePdf", label: "Searchable PDF", tag: "", desc: "Photo with searchable text → photo-searchable.pdf", mono: false, asks: false },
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
  const [panelId, setPanelId] = useState(0);
  const [corner, setCorner] = useState<SettingsPayload["corner"]>("bottom_right");

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let touched = false;
    const show = (p: UiShowPayload | null) => {
      if (!active) return;
      touched = true;
      // Different folders can contain identically named files. Never carry
      // a draft (especially a password) across two drops with the same title.
      setPanelId((id) => id + 1);
      setCard(p);
    };
    const listeners = [
      onUiShow(show),
      onUiHide(() => show(null)),
      onUiProgress((progress) => {
        if (!active) return;
        // A delayed tick must never reopen a dismissed job or cover a form.
        setCard((current) =>
          current?.surface === "progress" &&
          (current.payload as ProgressPayload).jobId === progress.jobId
            ? { surface: "progress", payload: progress }
            : current,
        );
      }),
    ];
    // Subscribe before reading the snapshot so a fast first job can't
    // finish in a gap between starting WebView2 and listening for events.
    void Promise.all(listeners).then(getCurrentCard).then((p) => {
      if (p && !touched) show(p);
    });
    return () => {
      active = false;
      for (const listener of listeners) void listener.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (!card?.surface || !isTauri()) return;
    let active = true;
    void invoke<SettingsPayload>("get_settings")
      .then((settings) => { if (active) setCorner(settings.corner); })
      .catch(() => {});
    return () => { active = false; };
  }, [card?.surface]);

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

  const jobId = (card?.payload as { jobId?: string } | undefined)?.jobId;
  return (
    <div className={`app ${corner}`}>
      {card?.surface === "progress" && <ProgressCard key={jobId} job={card.payload as ProgressPayload} />}
      {card?.surface === "done" && <DoneCard key={jobId} job={card.payload as DonePayload} />}
      {card?.surface === "error" && <ErrorCard key={jobId} job={card.payload as ErrorPayload} />}
      {card?.surface === "more" && (
        <MorePanel
          key={panelId}
          more={card.payload as MorePayload}
          initialQuery={new URLSearchParams(window.location.search).get("q") ?? ""}
        />
      )}
      {card?.surface === "ask" && (
        <AskCard
          key={panelId}
          ask={card.payload as AskPayload}
        />
      )}
      {card?.surface === "settings" && <SettingsPanel initial={card.payload as SettingsPayload} />}
      {(card?.surface === "hint" || card?.surface === "welcome") && (
        <HintCard hint={card.payload as HintPayload} />
      )}
    </div>
  );
}
