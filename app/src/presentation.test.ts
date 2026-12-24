import test from "node:test";
import assert from "node:assert/strict";
import { layoutColor, refreshDelay, resolveTheme } from "./presentation.ts";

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
