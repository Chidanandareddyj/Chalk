/** How long the hint card stays up before it hides itself. */
export const HINT_MS = 4000;
export const WELCOME_MS = 12000;

/**
 * Focus can bounce around right after the card opens (the tray or the
 * taskbar takes it back for a moment). Blur events inside this window are
 * not a click-away.
 */
export const BLUR_GRACE_MS = 600;

export function shouldDismissOnBlur(shownAt: number, now: number): boolean {
  return now - shownAt >= BLUR_GRACE_MS;
}

/** Surfaces that close on Esc and on click-away. */
export function closesOnAway(surface: string | undefined): boolean {
  return surface === "hint" || surface === "welcome" || surface === "settings";
}
