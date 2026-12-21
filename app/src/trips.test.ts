import assert from "node:assert/strict";
import test from "node:test";
import type { Day } from "./api";
import { byCar, tripCsv, TripSampler } from "./trips.ts";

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
