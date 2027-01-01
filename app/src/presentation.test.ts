import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { layoutColor, refreshDelay, resolveTheme } from "./presentation.ts";

test("both themes keep status text, actions and control edges visible", () => {
  const css = readFileSync(new URL("./app.css", import.meta.url), "utf8");
  function luminance(rgb: number[]) {
    return rgb.reduce((sum, byte, i) => {
      const c = byte / 255;
      return sum + [0.2126, 0.7152, 0.0722][i] * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
    }, 0);
  }
  for (const selector of [":root", ':root[data-theme="dark"]']) {
    const block = css.split(selector + " {")[1].split("}")[0];
    const colors = Object.fromEntries([...block.matchAll(/--([\w-]+): #([\da-f]{6})/gi)]
      .map(([, key, hex]) => [key, hex.match(/../g)!.map(pair => parseInt(pair, 16))]));
    const contrast = (a: string, b: string, minimum: number) => {
      const ratio = (luminance(colors[a]) + 0.05) / (luminance(colors[b]) + 0.05);
      assert.ok(Math.max(ratio, 1 / ratio) >= minimum, `${selector} ${a} on ${b}`);
    };
    for (const background of ["bg", "surface", "sunken"]) {
      for (const text of ["text", "muted", "accent", "good", "warn", "danger"]) contrast(text, background, 4.5);
      contrast("control", background, 3);
    }
    contrast("accent-text", "accent", 4.5);
  }
});

test("old layouts accept RGB and hex colours without injecting other styles", () => {
  assert.equal(layoutColor("rgb(15, 3, 0)"), "rgb(15, 3, 0)");
  assert.equal(layoutColor("#ffeedd"), "#ffeedd");
  for (const bad of ["rgb(256,1,1)", "#abcd", "red;position:fixed", "url(x)", ""]) {
    assert.equal(layoutColor(bad), undefined);
  }
});

test("an invalid refresh preference keeps the original delay", () => {
  for (const delay of [undefined, null, "", "0", "100000", "no"]) assert.equal(refreshDelay(delay), 250);
  assert.equal(refreshDelay("500"), 500);
});

test("a saved theme overrides the system until the user switches back", () => {
  assert.deepEqual(resolveTheme("light", true), { value: "light", scheme: "light" });
  assert.deepEqual(resolveTheme("dark", false), { value: "dark", scheme: "dark" });
  for (const saved of [null, "system", "invalid"]) {
    assert.deepEqual(resolveTheme(saved, true), { value: "system", scheme: "dark" });
    assert.deepEqual(resolveTheme(saved, false), { value: "system", scheme: "light" });
  }
});
