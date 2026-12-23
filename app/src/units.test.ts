import assert from "node:assert/strict";
import test from "node:test";
import { convert, summary } from "./units.ts";

const near = ([value, unit]: [number, string] | null = [NaN, ""], expected: number, expectedUnit: string) => {
  assert.equal(unit, expectedUnit);
  assert.ok(Math.abs(value - expected) < 0.01, `${value} ≉ ${expected}`);
};

test("converts to imperial", () => {
  near(convert(100, "km/h", "imperial"), 62.14, "mph");
  near(convert(100, "°C", "imperial"), 212, "°F");
  near(convert(-40, "°C", "imperial"), -40, "°F");
  near(convert(-1000, "Pa", "imperial"), -0.145, "psi");
  near(convert(100, "N\u00b7m", "imperial"), 73.76, "lb-ft");
  near(convert(10, "kg/h", "imperial"), 22.05, "lb/h");
  near(convert(100, "kPa", "imperial"), 14.5, "psi");
  near(convert(10, "g/s", "imperial"), 1.32, "lb/min");
  near(convert(10, "L", "imperial"), 2.64, "gal");
});

test("leaves metric, and units both share, as they are", () => {
  assert.deepEqual(convert(88, "°C", "metric"), [88, "°C"]);
  assert.deepEqual(convert(2000, "rpm", "imperial"), [2000, "rpm"]);
  assert.deepEqual(convert(62, "%", "imperial"), [62, "%"]);
});

test("uses vehicle distance and runtime including idling in either unit system", () => {
  const day = { distance_tenths_km: 1000, engine_s: 7200 };
  const metric = summary(day, "metric");
  assert.deepEqual(metric.distance, [100, "km"]);
  assert.deepEqual(metric.average, [50, "km/h"]);
  const imperial = summary(day, "imperial");
  near(imperial.distance, 62.14, "mi");
  near(imperial.average, 31.07, "mph");
});

test("never substitutes sampled totals for unavailable vehicle counters", () => {
  const old = { sampled_s: 60, driving_s: 45, distance_km: 1, max_speed_kmh: 90 };
  for (const engine_s of [null, 0, 60]) {
    const day = { ...old, distance_tenths_km: null, engine_s };
    assert.deepEqual(summary(day, "metric"), { distance: null, average: null });
  }
  assert.equal(summary({ distance_tenths_km: 10, engine_s: 0 }, "metric").average, null);
  assert.equal(summary({ distance_tenths_km: 10, engine_s: null }, "metric").average, null);
});
