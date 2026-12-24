import test from "node:test";
import assert from "node:assert/strict";
import { preset } from "./connection.ts";

test("adapter presets start on the primary bus without forcing a speed change", () => {
  const adapter = preset("obdlink");
  assert.equal(adapter.rts_cts, true);
  assert.equal(adapter.prompt_ms, 2000);
  assert.equal(adapter.speed, 0);
  adapter.second = true;
  assert.equal(preset("obdlink").second, false);
  assert.equal(preset("vlinker").prompt_ms, 3000);
  assert.equal(preset("auto").rts_cts, false);
});
