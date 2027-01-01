import assert from "node:assert/strict";
import test from "node:test";
import type { Day } from "./api";
import { visibleDays, hiddenColumns, recordedIds, byCar, tripCsv, TripSampler } from "./trips.ts";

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

test("history columns depend only on the selected car, even when both cars are expanded", () => {
  const sample = { unit: "V", min: 0, max: 1, last: 1 };
  const day = { engine_s: null, distance_tenths_km: null };
  const groups = byCar({
    "2026-01-01|vin:ONE": { ...day, readings: { 20: sample, 276: sample } },
    "2026-01-02|old": { ...day, readings: { 42: sample } },
  });
  assert.deepEqual(recordedIds(groups.get("vin:ONE")!), [20,276]);
  assert.deepEqual(recordedIds(groups.get("old")!), [42]);
});

test("filtering and sorting trips keeps zeros, puts missing readings last and leaves exports unchanged", () => {
  const rows = byCar({
    "2026-02-01": { engine_s: 0 }, "2026-02-02": { engine_s: null },
    "2026-02-03": { engine_s: 10 }, "2026-01-01": { engine_s: 2 },
  }).get("")!;
  const seconds = row => row.day.engine_s;
  for (const [desc, expected] of [[true, [10, 2, 0, null]], [false, [0, 2, 10, null]]]) {
    assert.deepEqual(visibleDays(rows, "", date => date, seconds, desc).map(seconds), expected);
  }
  assert.deepEqual(visibleDays(rows, " Feb ", date => date.includes("-02-") ? "February" : "January",
    row => row.date, true).map(seconds), [10, null, 0]);
  assert.deepEqual(visibleDays(rows, "2026-01", () => "", seconds, true).map(seconds), [2]);
  assert.deepEqual(rows.map(seconds), [10, null, 0, 2]);
});

test("column preferences use stable keys without car identifiers and always keep the date", () => {
  assert.deepEqual([...hiddenColumns('["date","distance",13,"unknown",null,-1]')], ["distance", 13]);
  for (const text of [null, "invalid", "{}"]) assert.equal(hiddenColumns(text).size, 0);
});
