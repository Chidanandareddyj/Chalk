import { test } from "node:test";
import assert from "node:assert/strict";
import {
  fillMakes,
  formatClock,
  highlight,
  parseClock,
  sizeLabel,
  sizeSuffix,
  toBytes,
} from "./ask.ts";

test("size label and suffix match the Rust names", () => {
  assert.equal(sizeLabel(300 * 1024), "300 KB");
  assert.equal(sizeLabel(1_048_576), "1 MB");
  assert.equal(sizeLabel(1_572_864), "1.5 MB");
  assert.equal(sizeSuffix(300 * 1024), "-300kb");
  assert.equal(sizeSuffix(1_572_864), "-1.5mb");
});

test("toBytes", () => {
  assert.equal(toBytes("300", "kb"), 307200);
  assert.equal(toBytes("1.5", "mb"), 1_572_864);
  assert.equal(toBytes("1,5", "mb"), 1_572_864);
  assert.equal(toBytes("", "kb"), null);
  assert.equal(toBytes("-3", "kb"), null);
  assert.equal(toBytes("abc", "mb"), null);
});

test("clock parse and format", () => {
  assert.equal(parseClock("90"), 90_000);
  assert.equal(parseClock("1:30"), 90_000);
  assert.equal(parseClock("1:02:03"), 3_723_000);
  assert.equal(parseClock("0:05.5"), 5_500);
  assert.equal(parseClock("1:75"), null);
  assert.equal(parseClock("x"), null);
  assert.equal(formatClock(192_000), "3:12");
  assert.equal(formatClock(3_723_000), "1:02:03");
});

test("fillMakes and highlight", () => {
  assert.equal(fillMakes("photo{size}.jpg", { bytes: 307200 }), "photo-300kb.jpg");
  assert.equal(fillMakes("photo-{w}x{h}.png", { w: "800", h: "600" }), "photo-800x600.png");
  assert.deepEqual(highlight("Searchable PDF", "pdf"), [
    { text: "Searchable ", mark: false },
    { text: "PDF", mark: true },
  ]);
  assert.deepEqual(highlight("JPG", "zz"), [{ text: "JPG", mark: false }]);
});

test("decimal targets survive byte rounding in the output name", () => {
  assert.equal(sizeSuffix(toBytes("1.2", "mb")!), "-1.2mb");
  assert.equal(sizeLabel(1258292), "1229 KB");
  assert.equal(toBytes("0.01", "kb"), null);
  assert.equal(toBytes("9".repeat(200), "mb"), null);
});

test("trim preserves the full duration of short clips", () => {
  for (const ms of [125, 1001, 192050, 3723650]) {
    assert.equal(parseClock(formatClock(ms)), ms);
  }
  assert.equal(parseClock("9".repeat(200)), null);
});
