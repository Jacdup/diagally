import test from "node:test";
import assert from "node:assert/strict";
import { screens } from "./screens.ts";
import { FaultScans } from "./faults.ts";
import { faultCoverage, summarize } from "./overview.ts";

const readiness = [{ ecu: "a", lamp: false, protocols: [], monitors: [{ name: "one", ready: true }] }];
const clean = {
  readiness, services: [{ ecu: "a", service: 3, status: "Available" }],
  codes: [], kwp_codes: [], targets: [], confirmation: "",
};

test("a fresh launch starts on Overview before connecting or scanning", async () => {
  assert.equal(screens[0].id, "overview");
  const snapshot = await new FaultScans().snapshot([]);
  assert.equal(snapshot.time, undefined);
  assert.equal(summarize(snapshot).status, "unscanned");
});

test("Demo reports the faults and self-tests that actually answered", async () => {
  const scans = new FaultScans();
  await scans.scanObd(async () => ({ ...clean, codes: [{ ecu: "a", code: "P0001" }],
    readiness: [{ ...readiness[0], monitors: [...readiness[0].monitors, { name: "two", ready: false }] }] }));
  const data = await scans.snapshot([]);
  assert.ok(data.time);
  const result = summarize(data, { obd: [{ ecu: "a", ecu_name: "Motor" }], uds: [], gateway_vin: null });
  assert.equal(result.status, "complete");
  assert.equal(result.standard, 1);
  assert.deepEqual(result.monitors, { ready: 1, total: 2 });
  assert.equal(result.identified, 1);
});

test("only a complete fault read can show zero", async () => {
  const scans = new FaultScans();
  await scans.scanObd(async () => clean);
  assert.equal(summarize(await scans.snapshot([])).standard, 0);
  for (const status of ["Silent", "Failed", "Malformed"]) {
    await scans.scanObd(async () => ({ ...clean, services: [...clean.services, { ecu: "b", service: 3, status }] }));
    const result = summarize(await scans.snapshot([]));
    assert.equal(result.status, "partial");
    assert.equal(result.standard, undefined);
    assert.equal(result.unidentified, 2);
  }
  await assert.rejects(scans.scanObd(async () => { throw Error(); }));
  const failed = summarize(await scans.snapshot([]));
  assert.equal(failed.status, "failed");
  assert.equal(failed.standard, undefined);
});

test("reports keep failed fault checks with their unit even when other checks returned codes", () => {
  const missing = [
    { ecu: "a", service: 7, status: "Silent" },
    { ecu: "b", service: 10, status: "Failed" },
    { ecu: "b", service: 25, status: "Malformed" },
  ];
  const coverage = faultCoverage({ ...clean, codes: [{ ecu: "a", code: "P0001" }],
    services: [...clean.services, ...missing, { ecu: "a", service: 1, status: "Silent" }] });
  assert.equal(coverage.standard, 1);
  assert.deepEqual(coverage.missing, missing);
});

test("a self-test or vehicle data alone cannot establish zero faults", () => {
  for (const service of [1, 0x22]) {
    const obd = { ...clean, services: [{ ecu: "a", service, status: "Available" }] };
    const result = summarize({ attempted: true, obd, readiness, ecus: [] });
    assert.equal(result.standard, undefined);
    assert.equal(result.status, "partial");
  }
});

test("a missing reply or unknown unit stays separate from an empty fault list", async () => {
  const scans = new FaultScans();
  const cards = [{ matched: "exact" }, { matched: "exact" }, { matched: "unknown" }];
  await scans.ecu(cards[0], async () => ({ faults: [] }));
  await assert.rejects(scans.ecu(cards[1], async () => { throw Error(); }));
  const result = summarize(await scans.snapshot(cards));
  assert.equal(result.status, "partial");
  assert.equal(result.identified, 2);
  assert.equal(result.unidentified, 1);
  assert.deepEqual(result.units.map(row => row.faults), [0, undefined, undefined]);
});

test("disconnect or switching cars drops results including a late response", async () => {
  const scans = new FaultScans();
  const pending = Promise.withResolvers<typeof clean>();
  const request = scans.scanObd(() => pending.promise);
  const old = scans.snapshot([]);
  scans.reset();
  pending.resolve(clean);
  await request;
  assert.equal((await old).obd, undefined);
  assert.equal(summarize(await scans.snapshot([])).status, "unscanned");
});

test("refreshing readiness or one unit never dates a cached fault scan as new", async (t) => {
  t.mock.timers.enable({ apis: ["Date"], now: 1000 });
  const scans = new FaultScans();
  const card = { matched: "exact" };
  await scans.scanObd(async () => clean);
  t.mock.timers.tick(1000);
  await scans.scanReadiness(async () => readiness);
  t.mock.timers.tick(1000);
  await scans.ecu(card, async () => ({ faults: [] }));
  const data = await scans.snapshot([card]);
  assert.equal(data.time.getTime(), 1000);
  assert.equal(data.readinessTime.getTime(), 2000);
  assert.equal(data.ecus[0].time.getTime(), 3000);
  t.mock.timers.tick(1000);
  await assert.rejects(scans.scanReadiness(async () => { throw Error(); }));
  const failed = await scans.snapshot([card]);
  assert.equal(failed.time.getTime(), 1000);
  assert.equal(failed.readinessTime, undefined);
  assert.equal(summarize(failed).status, "partial");
});
