import assert from "node:assert/strict";
import test from "node:test";
import { defaultGauges, savedGauges, availableGauges, dialScale, savedStyle, trendPath, readingText } from "./dashboards.ts";

test("keeps the gauges saved, none included", () => {
  assert.deepEqual(savedGauges("[13, 47]"), [13, 47]);
  assert.deepEqual(savedGauges("[]"), []);
});

test("shows both Swift gauges by default and preserves saved choices across cars", () => {
  const swift = [{ id: 12 }, { id: 66 }];
  assert.deepEqual(availableGauges(defaultGauges, swift), swift);
  const chosen = savedGauges("[66, 13, 12]");
  assert.deepEqual(availableGauges(chosen, []), []);
  assert.deepEqual(availableGauges(chosen, swift), [{ id: 66 }, { id: 12 }]);
  assert.deepEqual(availableGauges(chosen, [{ id: 13 }]), [{ id: 13 }]);
});

test("falls back to the defaults when nothing usable is saved", () => {
  for (const text of [null, "", "{", "42", '["0D"]', "[1.5]", "[65536]", '{"0": 13}']) {
    assert.deepEqual(savedGauges(text), defaultGauges, String(text));
  }
});

test("uses readable scales in either speed unit and thousands for RPM", () => {
  assert.deepEqual(dialScale(13, 220), { max: 220, steps: 11, divisor: 1 });
  assert.deepEqual(dialScale(13, 136.7), { max: 140, steps: 7, divisor: 1 });
  assert.deepEqual(dialScale(12, 7000), { max: 7000, steps: 7, divisor: 1000 });
  assert.deepEqual(dialScale(12, 16383), { max: 18000, steps: 9, divisor: 1000 });
  assert.equal(savedStyle("digital"), "digital");
  assert.equal(savedStyle("unknown"), "instruments");
});

test("trends preserve time gaps and flat readings", () => {
  const samples = [0, 1000, 2000, 3000, 9000].map((time) => ({
    time, values: time === 1000 ? {} : { 13: 50 },
  }));
  const path = trendPath(samples, 13);
  assert.equal(path.match(/M/g)?.length, 3);
  assert.ok(path.includes("L"));
  assert.ok(!path.includes("NaN"));
  assert.equal(trendPath(samples, 12), "");
});

test("keeps secondary sensors separate and never opts a new log into default gauges", () => {
  assert.deepEqual(savedGauges("[20,276,20]"), [20,276]);
  assert.deepEqual(savedGauges(null, []), []);
  assert.deepEqual(availableGauges([276,20], [{id: 20}]), [{id: 20}]);
});

test("formats fault, switch and fractional sensor readings", () => {
  assert.equal(readingText(2, 0xc123, {}), "U0123");
  assert.equal(readingText(1, 0, {1: {0: "Off"}}), "Off");
  assert.equal(readingText(0x124, 0.005, {}), (0.005).toLocaleString());
});
