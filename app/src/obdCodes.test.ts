import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { CodeInfo } from "./obdCodes.ts";

const codes: Record<string, CodeInfo> = JSON.parse(
  readFileSync(new URL("../public/obd-codes.json", import.meta.url), "utf8"),
);

test("describes every standard code it lists", () => {
  for (const [code, info] of Object.entries(codes)) {
    assert.match(code, /^[PCBU][0-3][0-9A-F]{3}$/);
    assert.ok(info.title && info.description, code);
    assert.ok(
      info.causes.every((cause) => ["high", "medium", "low"].includes(cause.likelihood) && cause.text),
      code,
    );
  }
  assert.equal(codes.P0420.title, "Catalyst System Efficiency Below Threshold Bank 1");
  assert.equal(codes.P1000, undefined, "a manufacturer's own code");
});
