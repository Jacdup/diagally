import assert from "node:assert/strict";
import test from "node:test";
import { merge, pick, resolveLanguage } from "./i18n.ts";
import { readdirSync } from "node:fs";

test("each language offers the main navigation and recording controls", async () => {
  const locales = new URL("./locales/", import.meta.url);
  for (const file of readdirSync(locales).filter(name => name.endsWith(".ts"))) {
    const { default: lang } = await import(new URL(file, locales).href);
    for (const label of [lang.language, lang.systemLanguage, lang.screens.ecu, lang.screens.diagnostics, lang.screens.dashboards,
      lang.screens.logs, lang.logs.start, lang.logs.stop, lang.connect.connect, lang.disconnect, lang.disconnected,
      lang.settingsPanel.theme, lang.settingsPanel.themes.system, lang.settingsPanel.themes.light, lang.settingsPanel.themes.dark]) {
      assert.ok(label.trim(), file);
    }
    assert.notEqual(lang.settingsPanel.themes.light, lang.settingsPanel.themes.dark, file);
    assert.notEqual(lang.logs.start, lang.logs.stop, file);
  }
});

test("explicit language overrides the system, including an explicit English choice", () => {
  const resolve = (saved: string | null) => resolveLanguage(saved, ["fr-CA"], ["en", "de", "fr"]);
  assert.deepEqual(resolve("en"), { value: "en", language: "en" });
  assert.deepEqual(resolve("de"), { value: "de", language: "de" });
  assert.deepEqual(resolve(null), { value: "", language: "fr" });
  assert.deepEqual(resolve("unavailable"), resolve(null));
  assert.equal(resolveLanguage("", ["is"], ["en"]).language, "en");
});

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
