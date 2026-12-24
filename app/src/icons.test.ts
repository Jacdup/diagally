import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { iconNames } from "./icons.ts";

const artwork = readFileSync(new URL("./IconSprite.svelte", import.meta.url), "utf8");
const ids = [...artwork.matchAll(/\bid="([^"]+)"/g)].map((match) => match[1]);

test("every icon has unique artwork in the shared sprite", () => {
  assert.equal(new Set(ids).size, ids.length);
  assert.deepEqual(ids.filter((id) => id.startsWith("icon-")).sort(), iconNames.map((name) => "icon-" + name).sort());
});

test("all icon paints and reused shapes resolve within the sprite", () => {
  for (const [, id] of artwork.matchAll(/(?:url\(#|href="#)([\w-]+)/g)) {
    assert.ok(ids.includes(id), "Missing SVG definition " + id);
  }
});
