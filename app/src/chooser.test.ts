import assert from "node:assert/strict";
import test from "node:test";
import { filterDefinitions, identity } from "./chooser.ts";

test("manual ECU selection keeps the full ordered list and matches multiple search terms", () => {
  const details = identity({ diagnostic_version: "01", supplier_code: " ABC ", soft_version: "", version: "42" });
  const rows = Array.from({ length: 350 }, (_, i) => ({ text: "sample " + i }));
  rows[349].text += " " + details.toLowerCase();
  assert.deepEqual(filterDefinitions(rows, " "), rows);
  assert.equal(filterDefinitions(rows, "Sample").length, 350);
  assert.deepEqual(filterDefinitions(rows, " ABC  349 "), [rows[349]]);
  assert.deepEqual(filterDefinitions(rows, "missing"), []);
});
