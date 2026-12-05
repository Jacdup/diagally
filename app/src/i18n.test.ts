import assert from "node:assert/strict";
import test from "node:test";
import { merge, pick } from "./i18n.ts";

test("picks the first of the user's languages there is", () => {
  const have = ["en", "fr", "pt-BR"];
  assert.equal(pick(["de-DE", "fr-CA", "en"], have), "fr");
  assert.equal(pick(["en-GB", "fr"], have), "en");
  assert.equal(pick(["PT-br"], have), "pt-BR");
  assert.equal(pick(["pt-PT"], have), undefined);
  assert.equal(pick([], have), undefined);
});

test("keeps the English text a translation leaves out", () => {
  const en = {
    back: "Back",
    faults: { clear: "Clear faults", count: (n: number) => `${n} faults` },
  };
  const fr = merge(en, { faults: { count: (n: number) => `${n} défauts` } });
  assert.equal(fr.back, "Back");
  assert.equal(fr.faults.clear, "Clear faults");
  assert.equal(fr.faults.count(2), "2 défauts");
  assert.equal(en.faults.count(2), "2 faults");
  assert.equal(merge(en, undefined), en);
});
