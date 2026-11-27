import assert from "node:assert/strict";
import test from "node:test";
import { explain, glossary, meanings } from "./glossary.ts";

test("explains abbreviations as whole words, in capitals only", () => {
  assert.deepEqual(meanings("ABS-VDC_29b"), ["Anti-lock braking system", "Vehicle dynamics control"]);
  assert.deepEqual(meanings("BCM95_SW10"), ["Body control module"]);
  assert.deepEqual(meanings("UCH2"), ["Body control module"]);
  assert.deepEqual(meanings("ATCU 2"), ["Automatic transmission control unit"]);
  assert.deepEqual(meanings("Abs and bcm"), []);
  assert.deepEqual(meanings("HEADUNIT"), []);
});

test("explains French terms whatever the case and accents", () => {
  assert.deepEqual(meanings("Direction assistée"), ["Power steering"]);
  assert.deepEqual(meanings("Lecture - Ecriture"), ["Read", "Write"]);
  assert.deepEqual(meanings("LECTURE"), ["Read"]);
  assert.deepEqual(meanings("Boite de vitesses"), ["Gearbox"]);
});

test("leaves out what the name or the reader already knows", () => {
  assert.deepEqual(meanings("AAU -Audio Amplifier Unit"), []);
  assert.deepEqual(meanings("FAP - DPF"), ["Diesel particulate filter"]);
  assert.equal(explain("BCM - Configuration", ["Body control module"]), "");
  assert.equal(explain("TPMS - IO"), "Tyre pressure monitoring system · Inputs and outputs");
});

test("has a meaning for every key", () => {
  for (const [key, meaning] of Object.entries(glossary)) {
    assert.ok(key.trim() === key && meaning.trim(), key);
    assert.ok(meanings(key).length === 1 || meaning.toLowerCase().includes(key.toLowerCase()), key);
  }
});
