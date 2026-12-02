import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ProgressPayload, UiShowPayload } from "../window";

export function onUiShow(cb: (payload: UiShowPayload) => void) {
  return listen<UiShowPayload>("ui://show", (event) => cb(event.payload));
}

export function onUiProgress(cb: (payload: ProgressPayload) => void) {
  return listen<ProgressPayload>("ui://progress", (event) => cb(event.payload));
}

export function onUiHide(cb: () => void) {
  return listen("ui://hide", () => cb());
}

export function getCurrentCard() {
  return invoke<UiShowPayload | null>("get_current_card");
}

export function cancelJob(id: string) {
  return invoke("cancel_job", { id });
}

export function openOutput(path: string) {
  return invoke("open_output", { path });
}

export function showInExplorer(path: string) {
  return invoke("show_in_explorer", { path });
}

export function copyOutput(path: string) {
  return invoke("copy_output", { path });
}

export function undoJob(id: string) {
  return invoke("undo_job", { id });
}

export function dismiss() {
  return invoke("dismiss");
}

export function tryAgain(jobId: string) {
  return invoke("try_again", { jobId });
}
