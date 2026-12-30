import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

test("the favicon uses the same car as the full logo", () => {
  const logo = readFileSync(new URL("../public/diagally-logo.svg", import.meta.url), "utf8");
  const icon = readFileSync(new URL("../public/diagally.svg", import.meta.url), "utf8");
  const car = logo.match(/<g id="car">[\s\S]*?<\/g>/);
  assert.ok(car, "The logo needs a car group for the icon generator");
  assert.ok(icon.includes(car[0]), "Run npm run icons to update the favicon and desktop icons");
});
