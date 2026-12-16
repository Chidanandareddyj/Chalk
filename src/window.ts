export type Surface = "progress" | "done" | "error" | "more" | "ask" | "settings" | "hint" | "welcome";

export type ProgressPayload = {
  jobId: string;
  title: string;
  subtitle: string;
  percent: number | null;
  elapsedMs: number;
  nFiles: number;
};

export type DonePayload = {
  jobId: string;
  badge: string | null;
  outputName: string;
  sourceLabel: string;
  oldSizeBytes: number;
  newSizeBytes: number;
  primaryOutputPath: string;
  outputPaths: string[];
  nFiles: number;
};

export type ErrorPayload = {
  jobId: string;
  title: string;
  body: string;
  meta: string;
  elapsedMs: number;
  originalPath: string;
};

export type HintPayload = {
  paused: boolean;
  welcome?: boolean;
};

export type SettingsPayload = {
  corner: "top_left" | "top_right" | "bottom_left" | "bottom_right";
  start_with_windows: boolean;
  first_run_done: boolean;
  auto_hide_idle: boolean;
  hide_puck: boolean;
  toggle_shortcut: string;
};

export type UiShowPayload = {
  surface: Surface;
  payload: unknown;
};

/** Action id as serialized by Rust (`imageJpg`, `pdfPassword`, …). */
export type ActionId = string;

export type MoreRow = {
  id: ActionId;
  label: string;
  tag: string;
  keywords?: string;
  mono: boolean;
  asks: boolean;
  desc: string;
};

export type MoreGroup = { title: string; rows: MoreRow[] };

export type MorePayload = {
  title: string;
  meta: string;
  total: number;
  hint: string;
  groups: MoreGroup[];
};

export type AskQuestion = "password" | "trim" | "size" | "resize";

export type AskPayload = {
  action: ActionId;
  question: AskQuestion;
  title: string;
  meta: string;
  /** Output name; `{size}`, `{w}`, `{h}` are filled in as the user types. */
  makes: string;
  unit: "kb" | "mb" | "";
  durationMs: number | null;
  width: number | null;
  height: number | null;
  inMore: boolean;
};

/** Answer sent to `submit_question` (matches Rust `JobParams`). */
export type JobParams = {
  password?: string;
  startMs?: number;
  endMs?: number;
  targetBytes?: number;
  width?: number;
  height?: number;
};
