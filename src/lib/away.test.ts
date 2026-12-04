import { test } from "node:test";
import assert from "node:assert/strict";
import { BLUR_GRACE_MS, closesOnAway, shouldDismissOnBlur } from "./away.ts";

test("blur right after opening is ignored", () => {
  assert.equal(shouldDismissOnBlur(1000, 1000 + BLUR_GRACE_MS - 1), false);
  assert.equal(shouldDismissOnBlur(1000, 1000 + BLUR_GRACE_MS), true);
});

test("hint, welcome, and settings close on click-away", () => {
  assert.equal(closesOnAway("hint"), true);
  assert.equal(closesOnAway("welcome"), true);
  assert.equal(closesOnAway("settings"), true);
  for (const s of ["progress", "done", "error", "more", "ask", undefined]) {
    assert.equal(closesOnAway(s), false, String(s));
  }
});
