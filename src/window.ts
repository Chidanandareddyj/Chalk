export type Surface = "progress" | "done" | "error" | "more" | "settings";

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

export type UiShowPayload = {
  surface: Surface;
  payload: unknown;
};
