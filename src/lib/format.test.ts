import { test } from "node:test";
import assert from "node:assert/strict";
import { formatBytes, formatElapsed } from "./format.ts";

test("formatElapsed", () => {
  assert.equal(formatElapsed(0), "0:00");
  assert.equal(formatElapsed(8000), "0:08");
  assert.equal(formatElapsed(65000), "1:05");
  assert.equal(formatElapsed(81000), "1:21");
});

test("formatBytes", () => {
  assert.equal(formatBytes(2516582), "2.4 MB");
  assert.equal(formatBytes(98304), "96 KB");
  assert.equal(formatBytes(190464), "186 KB");
});

test("large conversions stay readable and rounding carries to the next unit", () => {
  assert.equal(formatBytes(1024 ** 2 - 1), "1 MB");
  assert.equal(formatBytes(1.5 * 1024 ** 3), "1.5 GB");
  assert.equal(formatBytes(2 * 1024 ** 4), "2 TB");
});
