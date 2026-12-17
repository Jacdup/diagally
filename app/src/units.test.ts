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
  near(convert(100, "kPa", "imperial"), 14.5, "psi");
  near(convert(10, "g/s", "imperial"), 1.32, "lb/min");
  near(convert(10, "L", "imperial"), 2.64, "gal");
});

test("leaves metric, and units both share, as they are", () => {
  assert.deepEqual(convert(88, "°C", "metric"), [88, "°C"]);
  assert.deepEqual(convert(2000, "rpm", "imperial"), [2000, "rpm"]);
  assert.deepEqual(convert(62, "%", "imperial"), [62, "%"]);
});

const day = { speed_s: 7500, sampled_s: 7500, fuel_s: 7500, estimated_s: 0, distance_km: 100, fuel_l: 6, driving_s: 7200, engine_s: 7500, max_speed_kmh: 130 };

test("sums a day up in metric", () => {
  const metric = summary(day, "metric");
  assert.deepEqual(metric.distance, [100, "km"]);
  assert.deepEqual(metric.average, [50, "km/h"]);
  assert.deepEqual(metric.fuel, [6, "L"]);
  near(metric.economy, 6, "L/100 km");
});

test("sums a day up in imperial, economy as miles per gallon", () => {
  const imperial = summary(day, "imperial");
  near(imperial.distance, 62.14, "mi");
  near(imperial.top, 80.78, "mph");
  near(imperial.economy, 39.2, "mpg");
});

test("tells no economy or average speed it can't work out", () => {
  const unknownFuel = summary({ ...day, fuel_l: null }, "metric");
  assert.equal(unknownFuel.fuel, null);
  assert.equal(unknownFuel.economy, null);
  const parked = summary({ ...day, distance_km: 0, driving_s: 0 }, "metric");
  assert.equal(parked.average, null);
  assert.equal(parked.economy, null);
});

test("partial and legacy measurements cannot imply full-trip economy", () => {
  for (const change of [{ fuel_s: 3000 }, { speed_s: 0 }, { sampled_s: 0 }]) {
    const result = summary({ ...day, ...change }, "imperial");
    assert.equal(result.complete, false);
    assert.equal(result.economy, null);
  }
});

test("legacy totals stay visible with unverified coverage", () => {
  const legacy = JSON.parse('{"distance_km":100,"fuel_l":6,"driving_s":7200,"max_speed_kmh":130}');
  for (const row of [legacy, { ...legacy, sampled_s: 0, speed_s: 0, fuel_s: 0 }]) {
    const result = summary(row, "metric", true);
    assert.deepEqual(result.distance, [100, "km"]);
    assert.deepEqual(result.average, [50, "km/h"]);
    assert.deepEqual(result.top, [130, "km/h"]);
    assert.deepEqual(result.fuel, [6, "L"]);
    assert.equal(result.complete, false);
    assert.equal(result.economy, null);
  }
});
