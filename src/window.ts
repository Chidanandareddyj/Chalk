export type Surface = "progress" | "done" | "error" | "more" | "settings";

export type UiShowPayload = {
  surface: Surface;
  payload: unknown;
};
