import assert from "node:assert/strict";
import test from "node:test";
import { defaultGauges, savedGauges } from "./dashboards.ts";

test("keeps the gauges saved, none included", () => {
  assert.deepEqual(savedGauges("[13, 47]"), [13, 47]);
  assert.deepEqual(savedGauges("[]"), []);
});

test("falls back to the defaults when nothing usable is saved", () => {
  for (const text of [null, "", "{", "42", '["0D"]', "[1.5]", "[300]", '{"0": 13}']) {
    assert.deepEqual(savedGauges(text), defaultGauges, String(text));
  }
});
