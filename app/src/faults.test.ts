import assert from "node:assert/strict";
import test from "node:test";
import { FaultScans, title } from "./faults.ts";

test("names a fault by its faulty part, whatever the ECU file calls it", () => {
  assert.equal(title({ Status: "Present", DTCDeviceIdentifier: "Battery voltage" }), "Battery voltage");
  assert.equal(title({ DTC: "9005", Status: "Stored" }), "9005");
  assert.equal(title({ Status: "Stored" }), "Stored");
});

test("shares an OBD scan across visits until refresh or disconnect", async () => {
  const scans = new FaultScans();
  let calls = 0;
  const read = async () => ({ confirmation: String(++calls), codes: [], targets: [], services: [], readiness: [], kwp_codes: [] });
  const first = scans.scanObd(read);
  assert.equal(scans.cachedObd, first);
  assert.equal((await first).confirmation, "1");
  assert.equal((await scans.cachedObd)?.confirmation, "1");
  assert.equal((await scans.scanObd(read)).confirmation, "2");
  scans.reset();
  assert.equal(scans.cachedObd, undefined);
  assert.equal(calls, 2);
});

test("new connections and failed scans stay idle until the user scans", async () => {
  const scans = new FaultScans();
  assert.equal(scans.cachedObd, undefined);
  await assert.rejects(scans.scanObd(async () => { throw Error("offline"); }));
  assert.equal(scans.cachedObd, undefined);
});

test("Readiness reuses pending and completed scans across visits until reset", async () => {
  const scans = new FaultScans();
  const rows = [{ ecu: "01", protocols: [], lamp: false, monitors: [{ name: "misfire", ready: false }] }];
  const pending = scans.scanReadiness(async () => rows);
  assert.equal(scans.cachedReadiness, pending);
  await pending;
  assert.deepEqual(await scans.cachedReadiness, rows);
  assert.equal(scans.cachedObd, undefined);
  scans.reset();
  assert.equal(scans.cachedReadiness, undefined);
});

test("OBD scans supply readiness and a direct refresh replaces only those results", async () => {
  const scans = new FaultScans();
  const readiness = [{ ecu: "01", protocols: [], lamp: true, monitors: [{ name: "misfire", ready: false }] }];
  const report = await scans.scanObd(async () => ({
    readiness, confirmation: "example", codes: [], targets: [], services: [], kwp_codes: [],
  }));
  assert.deepEqual(await scans.cachedReadiness, readiness);
  const updated = [{ ...readiness[0], monitors: [{ name: "misfire", ready: true }] }];
  await scans.scanReadiness(async () => updated);
  assert.deepEqual(await scans.cachedReadiness, updated);
  assert.equal(await scans.cachedObd, report);
  scans.reset({} as import("./api").Card);
  assert.equal(scans.cachedReadiness, undefined);
});

test("a failed readiness read can be retried and a late failure cannot erase a newer scan", async () => {
  const scans = new FaultScans();
  const fail = async () => { throw Error("offline"); };
  await assert.rejects(scans.scanReadiness(fail));
  assert.equal(scans.cachedReadiness, undefined);
  const old = scans.scanReadiness(fail);
  const next = scans.scanReadiness(async () => []);
  await assert.rejects(old);
  assert.equal(scans.cachedReadiness, next);
});

test("retries failed ECUs but keeps successful empty reads only for the same inventory", async () => {
  const scans = new FaultScans();
  const card = { address: "01", bus: "CAN" } as import("./api").Card;
  await assert.rejects(scans.ecu(card, async () => { throw Error("offline"); }));
  let calls = 0;
  const read = async () => { calls++; return { faults: [], confirmation: null }; };
  await scans.ecu(card, read);
  await scans.ecu(card, read);
  assert.equal(calls, 1);
  const other = { ...card };
  await scans.ecu(other, read);
  assert.equal(calls, 2);
  scans.reset(card);
  await scans.ecu(other, read);
  await scans.ecu(card, read);
  assert.equal(calls, 3);
});

test("report refresh replaces the cached confirmation together with its faults", async () => {
  const scans = new FaultScans();
  const card = { address: "01", bus: "CAN" } as import("./api").Card;
  const read = async () => ({ faults: [{ DTC: "example" }], confirmation: "first" });
  await scans.ecu(card, read);
  await scans.ecu(card, async () => ({ faults: [], confirmation: null }), true);
  assert.deepEqual(await scans.ecu(card, read), { faults: [], confirmation: null });
});
