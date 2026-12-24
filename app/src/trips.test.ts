import assert from "node:assert/strict";
import test from "node:test";
import type { Day } from "./api";
import { tableIds, recordedIds, byCar, tripCsv, TripSampler } from "./trips.ts";

test("exports only the chosen car, latest first, with quoted fields", () => {
  const day = {} as Day;
  const groups = byCar({
    "2026-01-01|vin:ONE": day, "2026-01-02|vin:TWO": day, "2026-01-03|vin:ONE": day,
    "2026-01-01": day, "2026-01-01|demo": day, "2026-01-01|old": day,
  });
  assert.equal(groups.size, 5);
  const csv = tripCsv(["Car", "Date", "Distance"], "ONE", groups.get("vin:ONE")!, () => ["1,2 km"]);
  assert.deepEqual(csv.trim().split("\r\n"), [
    '"Car","Date","Distance"', '"ONE","2026-01-03","1,2 km"', '"ONE","2026-01-01","1,2 km"',
  ]);
});

test("dashboard reads suppress background polls and stop waits for the final sample", async () => {
  const sampler = new TripSampler();
  const trip = { generation: 1, vin: null };
  let resolve!: () => void;
  const gate = new Promise<void>((done) => { resolve = done; });
  const reading = sampler.read(async (pids, current) => {
    assert.equal(current, trip);
    await gate;
    return { values: {}, demo: false, missing: pids, generation: 1, problem: null };
  }, [13], trip);
  assert.equal(sampler.due(Infinity), false);
  const done = sampler.finish();
  resolve();
  await reading;
  assert.equal((await done).length, 1);
  assert.equal(sampler.due(performance.now()), false);
  assert.equal(sampler.due(performance.now() + 1000), true);
});

test("stop waits for the final read and the disk flush, including flush failures", async () => {
  const sampler = new TripSampler();
  const order: string[] = [];
  let release!: () => void;
  const gate = new Promise<void>((resolve) => { release = resolve; });
  const stopped = sampler.stop(async () => { order.push("read"); }, async () => {
    order.push("flush");
    await gate;
    throw Error("disk full");
  });
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(order, ["read", "flush"]);
  release();
  await assert.rejects(stopped, /disk full/);
  await assert.rejects(sampler.stop(async () => { throw Error("offline"); },
    async () => { order.push("retry"); }), /offline/);
  assert.equal(order.at(-1), "retry");
});

test("includes values from every day in a car's export, including older days with no selections", () => {
  const sample = {unit: "V", min: 0, max: 1, last: 1};
  const day = {engine_s: null, distance_tenths_km: null};
  const rows = byCar({a: day, b: {...day, readings: {276: sample}}, c: {...day, readings: {20: sample,276: sample}}});
  assert.deepEqual(recordedIds(rows.get("")!), [20,276]);
});

test("collapsed cars add no columns to live readings or another car's history", () => {
  const sample = { unit: "V", min: 0, max: 1, last: 1 };
  const day = { engine_s: null, distance_tenths_km: null };
  const groups = byCar({
    "2026-01-01|vin:ONE": { ...day, readings: { 20: sample, 276: sample } },
    "2026-01-02|old": { ...day, readings: { 42: sample } },
  });
  const selected = [{ id: 94 }, { id: 276 }];
  const expanded = new Set<string>();
  assert.deepEqual(tableIds(selected, groups, expanded), [94, 276]);
  expanded.add("vin:ONE");
  assert.deepEqual(tableIds(selected, groups, expanded), [94, 276, 20]);
  expanded.add("old");
  assert.deepEqual(tableIds(selected, groups, expanded), [94, 276, 20, 42]);
  expanded.delete("vin:ONE");
  assert.deepEqual(tableIds([], groups, expanded), [42]);
});
