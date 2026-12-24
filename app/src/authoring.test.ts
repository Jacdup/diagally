import test from "node:test";
import assert from "node:assert/strict";
import { blank, addReading, parseDocument, objects, position } from "./authoring.ts";

test("bad raw edits are rejected before replacing the visible draft", () => {
  const doc = blank();
  const source = JSON.stringify(doc);
  for (const broken of [source.replace('"data":{}', '"data":[]'),
    source.replace('"requests":[]', '"requests":[{}]'),
    source.replace('"layout":null', '"layout":{"screens":{"A":{"inputs":[null]}},"categories":{}}')]) {
    assert.throws(() => parseDocument(broken));
  }
});

test("layout changes move the original rectangles and stay inside the screen", () => {
  const box = { top: 0, left: 0, width: 240, height: 40 };
  const layout = { width: 800, height: 480, labels: [{ text: "Caption", bbox: { ...box } }],
    inputs: [{ text: "Number", rect: { ...box } }], displays: [{ text: "Speed", rect: { ...box } }],
    buttons: [{ text: "Run", rect: { ...box }, send: [{ RequestName: "Read" }] }] };
  const items = objects(layout);
  assert.equal(items.length, 4);
  for (const { rect } of items) position(layout, rect, { left: -1, top: 500 });
  assert.equal(layout.labels[0].bbox.top, 440);
  assert.equal(layout.inputs[0].rect.left, 0);
  assert.equal(layout.displays[0].rect.top, 440);
  assert.equal(layout.buttons[0].send[0].RequestName, "Read");
  position(layout, items[0].rect, { width: 9999, height: 80.1 });
  assert.deepEqual(layout.labels[0].bbox, { width: 800, height: 80, left: 0, top: 400 });
  position(layout, items[0].rect, { left: NaN });
  assert.equal(layout.labels[0].bbox.left, 0);
});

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
