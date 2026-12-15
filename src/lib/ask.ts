// Pure helpers for the More panel and the question card. Mirrors
// `size_label` / `size_suffix` in src-tauri/src/engine/mod.rs.

const MB = 1_048_576;

/** `1 MB` / `1.5 MB` / `300 KB` (1 KB = 1024 bytes). */
export function sizeLabel(bytes: number): string {
  const tenths = Math.round((bytes * 10) / MB);
  if (bytes >= MB && Math.round((tenths * MB) / 10) === bytes) {
    return tenths % 10 === 0
      ? `${tenths / 10} MB`
      : `${Math.floor(tenths / 10)}.${tenths % 10} MB`;
  }
  return `${Math.ceil(bytes / 1024)} KB`;
}

/** `-300kb`, `-1.5mb` for file names. */
export function sizeSuffix(bytes: number): string {
  return `-${sizeLabel(bytes).replace(" ", "").toLowerCase()}`;
}

/** Typed number + unit → bytes. KB whole numbers, MB to one decimal. */
export function toBytes(value: string, unit: "kb" | "mb"): number | null {
  const v = value.trim().replace(",", ".");
  if (!/^\d+(\.\d+)?$/.test(v)) return null;
  const n = Number(v);
  if (!Number.isFinite(n) || n <= 0) return null;
  const bytes = unit === "kb" ? Math.round(n) * 1024 : Math.round((Math.round(n * 10) * MB) / 10);
  return Number.isSafeInteger(bytes) && bytes > 0 ? bytes : null;
}

/** `90`, `1:30`, `1:02:03`, `1:30.5` → milliseconds. */
export function parseClock(text: string): number | null {
  const t = text.trim();
  if (!/^\d+(:\d{1,2}){0,2}(\.\d{1,3})?$/.test(t)) return null;
  const [whole, frac = ""] = t.split(".");
  const parts = whole.split(":").map(Number);
  if (parts.slice(1).some((p) => p >= 60)) return null;
  const secs = parts.reduce((acc, p) => acc * 60 + p, 0);
  const ms = secs * 1000 + Number(frac.padEnd(3, "0") || "0");
  return Number.isSafeInteger(ms) ? ms : null;
}

/** `m:ss` or `h:mm:ss`. */
export function formatClock(ms: number): string {
  const s = Math.floor(ms / 1000);
  const fraction = (ms % 1000) ? "." + String(ms % 1000).padStart(3, "0").replace(/0+$/, "") : "";
  const two = (n: number) => String(n).padStart(2, "0");
  if (s >= 3600) {
    return `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}${fraction}`;
  }
  return `${Math.floor(s / 60)}:${two(s % 60)}${fraction}`;
}

/** Fill `{size}`, `{w}`, `{h}` in an output-name pattern. */
export function fillMakes(
  pattern: string,
  v: { bytes?: number | null; w?: string; h?: string },
): string {
  return pattern
    .replace("{size}", v.bytes ? sizeSuffix(v.bytes) : "-…")
    .replace("{w}", v.w?.trim() || "…")
    .replace("{h}", v.h?.trim() || "…");
}

export type Piece = { text: string; mark: boolean };

/** Split `label` around the first case-insensitive match of `q`. */
export function highlight(label: string, q: string): Piece[] {
  const query = q.trim().toLowerCase();
  const at = query ? label.toLowerCase().indexOf(query) : -1;
  if (at < 0) return [{ text: label, mark: false }];
  const out: Piece[] = [];
  if (at > 0) out.push({ text: label.slice(0, at), mark: false });
  out.push({ text: label.slice(at, at + query.length), mark: true });
  if (at + query.length < label.length) {
    out.push({ text: label.slice(at + query.length), mark: false });
  }
  return out;
}
