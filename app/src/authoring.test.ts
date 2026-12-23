import test from "node:test";
import assert from "node:assert/strict";
import { blank, addReading, parseDocument } from "./authoring.ts";

test("create a data item and place readings without losing other definitions or layouts", () => {
  const doc = blank();
  doc.definition.ecuname = "Example";
  doc.definition.obd.funcaddr = "26";
  doc.definition.obd.funcname = "Body";
  doc.definition.data.other = { description: "Other", binary: true };
  addReading(doc, "Fuel", "2101", 3, 8, "L", "Engine", 10, 25);
  addReading(doc, "RPM", "2102", 4, 16, "", "Engine", 20, 75);
  assert.throws(() => addReading(doc, "Fuel", "2101", 3, 8, "", "Engine", 0, 0));
  assert.throws(() => addReading(doc, "Invalid", "2E0102", 1, 8, "", "Engine", 0, 0));
  const parsed = parseDocument(JSON.stringify(doc));
  assert.equal(parsed.entry.ecuname, "Example");
  assert.equal(parsed.entry.address, "26");
  assert.deepEqual(parsed.definition.data.other, doc.definition.data.other);
  assert.deepEqual(parsed.layout?.categories, { "Custom": ["Engine"] });
  assert.equal(parsed.layout?.screens.Engine.displays?.[1].rect.top, 600);
  assert.equal(parsed.definition.requests.length, 2);
});
