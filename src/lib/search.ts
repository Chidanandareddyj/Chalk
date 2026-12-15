import type { MoreRow } from "../window";

/** Filter the catalog already shown on this card, in display order. */
export function filterActions(rows: MoreRow[], query: string): MoreRow[] {
  const normalized = (s: string) => s.toLowerCase().replace(/\s+/g, "");
  const needle = normalized(query);
  if (!needle) return rows;
  return rows.filter(({ label, tag, keywords }) =>
    [label, tag, keywords ?? "", label + tag].some((text) => normalized(text).includes(needle)),
  );
}
