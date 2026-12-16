import { test } from "node:test";
import assert from "node:assert/strict";
import { filterActions } from "./search.ts";

const rows = [
  { label: "PDF", keywords: "document", tag: "" },
  { label: "100 KB", keywords: "fit under size jpg", tag: "" },
  { label: "Text", keywords: "read", tag: "OCR" },
  { label: "Searchable PDF", keywords: "read text", tag: "" },
].map((row) => ({ ...row, id: row.label, mono: false, asks: false, desc: "photo.pdf" }));

test("search keeps catalog order and accepts tags, keywords and compact sizes", () => {
  assert.deepEqual(filterActions(rows, "  PdF  "), [rows[0], rows[3]]);
  assert.deepEqual(filterActions(rows, "100kb"), [rows[1]]);
  assert.deepEqual(filterActions(rows, "fit under"), [rows[1]]);
  assert.deepEqual(filterActions(rows, "OCR"), [rows[2]]);
  assert.deepEqual(filterActions(rows, "read"), [rows[2], rows[3]]);
  assert.deepEqual(filterActions(rows, " "), rows);
  assert.deepEqual(filterActions(rows, "no-match"), []);
});
