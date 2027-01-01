import assert from "node:assert/strict";
import test from "node:test";
import { identify } from "./vehicleProfiles.ts";
import { collect } from "./diagnosticReport.ts";
import { compare, recordScan, historyKey, coverageState } from "./scanHistory.ts";

const vin = "ZZZTEST0000000001";
const profile = (value = vin, demo = false, conflicts = []) =>
  identify({ value, conflicts }, demo, { getItem: () => null });
const choice = { name: "Blue", make: "Suzuki", model: "Swift" };
const key = historyKey({ ...profile(), choice });
const service = (service = 3, status = "Available", ecu = "a") => ({ service, status, ecu });
const code = (code, ecu = "a") => ({ ecu, code, stored: true, pending: false, permanent: false,
  uds_status: null, test_failed: null });
const readiness = (ready) => [{ ecu: "a", lamp: !ready, monitors: [{ name: "fuelSystem", ready }] }];
const scan = (codes = [], services = [service()], monitors = [], ecus = [], kwp_codes = []) =>
  recordScan(key, { obd: { services, codes, kwp_codes }, readiness: monitors, ecus }, "partial");
const card = { name: "Body", address: "a", bus: "CAN", matched: "exact" };
const checked = { card, complete: true, historyKey: "original" };

test("a repair resolves only absent faults and retains status and readiness changes in stored records", () => {
  const before = scan([code("P0001"), code("P0002")], [service(), service(7)], readiness(false));
  const after = scan([{ ...code("P0002"), stored: false, pending: true }, code("P0003")],
    [service(), service(7)], readiness(true));
  const [unit] = compare(structuredClone(before), structuredClone(after));
  assert.deepEqual(unit.faults.map(row => [row.code, row.change]),
    [["P0001", "resolved"], ["P0002", "recurring"], ["P0003", "new"]]);
  assert.deepEqual(unit.faults[1].before.kinds, ["stored"]);
  assert.deepEqual(unit.faults[1].after.kinds, ["pending"]);
  assert.deepEqual(unit.readiness, [
    { name: "lamp", before: true, after: false },
    { name: "fuelSystem", before: false, after: true },
  ]);
  assert.ok(Number.isFinite(before.time));
});

test("an incomplete check of the same unit cannot resolve stored or pending codes", () => {
  const before = scan([{ ...code("P0001"), pending: true }], [service(), service(7)], readiness(false));
  for (const status of ["Failed", "Silent", "Malformed", "Unsupported", undefined]) {
    const after = scan([], status ? [service(), service(7, status)] : [service()]);
    const [unit] = compare(before, after);
    assert.equal(unit.faults[0].change, "indeterminate");
    assert.equal(unit.readiness[1].after, undefined);
  }
  const [missing, other] = compare(before, scan([code("P0001", "b")], [service(3, "Available", "b")]));
  assert.equal(missing.missing, true);
  assert.equal(missing.faults[0].change, "indeterminate");
  assert.equal(other.faults[0].change, "new");
  assert.equal(compare(before, scan([], [service(3, "Silent")]))[0].missing, true);
});

test("a failed rescan and a skipped unit stay distinct from a successful empty read", async () => {
  const fault = { DTCDeviceIdentifier: "Switch", DTCFailureType: "Open", "DTCStatus.testFailed": "Yes" };
  const before = scan([code("P0001")], [service()], [], [{ ...checked, faults: [fault] }]);
  const fail = async () => { throw Error("offline"); };
  const failed = await collect({ obdFaults: fail, obdReadiness: fail, readEcuFaults: fail }, [card], () => {});
  for (const after of [recordScan(key, failed, "failed"), scan([], [], [], [{ card: { ...card, matched: "unknown" } }]),
    scan([], [], [], [{ card: { ...card, bus: "ISO8" }, faults: [] }])]) {
    const [standard, body] = compare(before, after);
    assert.equal(standard.faults[0].change, "indeterminate");
    assert.equal(body.faults[0].change, "indeterminate");
    assert.equal(body.missing, true);
  }
  const after = scan([], [service()], [], [{ ...checked, faults: [] }]);
  assert.deepEqual(compare(before, after).map(unit => unit.faults[0].change), ["resolved", "resolved"]);
  const changed = scan([], [], [], [{ ...checked, faults: [{ ...fault, "DTCStatus.testFailed": "No" }] }]);
  assert.equal(compare(before, changed)[1].faults[0].change, "recurring");
});

test("manufacturer codes keep their status and require their own successful check", () => {
  const before = scan([{ ...code("1234"), uds_status: 8 }], [service(25), service(24)], [], [],
    [{ ecu: "a", code: "1234", status: 2 }]);
  const [unit] = compare(before, scan([], [service(25), service(24, "Failed")]));
  assert.deepEqual(unit.faults.map(row => [row.before.status, row.change]), [[8, "resolved"], [2, "indeterminate"]]);
});

test("a partial rescan can resolve one unit while another still lacks a comparable fault list", () => {
  const before = scan([code("P0001")], [service()], [], [{ ...checked, faults: [{ FirstDTC: "0001" }] }]);
  for (const body of [
    { ...checked, faults: [{ "Status DTC": "Present" }] },
    { ...checked, card: { ...card, matched: "closest" }, faults: [] },
  ]) {
    const [motor, unit] = compare(before, scan([], [service()], [], [body]));
    assert.equal(motor.faults[0].change, "resolved");
    assert.equal(unit.faults[0].change, "indeterminate");
  }
});

test("changed or missing controller evidence never confirms absence or recurrence", () => {
  const faults = [{ FirstDTC: "0001" }];
  const before = scan([], [], [], [{ ...checked, faults }]);
  for (const historyKey of ["different-exact", "second-line", undefined]) {
    for (const records of [[], faults]) {
      const after = scan([], [], [], [{ ...checked, historyKey, faults: records }]);
      assert.equal(compare(before, after)[0].faults[0].change, "indeterminate");
    }
  }
  const primary = scan([code("P0001")]);
  const other = recordScan(key, { obd: { second_line: true, services: [service()] }, ecus: [] }, "partial");
  assert.equal(compare(primary, other)[0].faults[0].change, "indeterminate");
});

test("a truncated individual reply retains present codes without resolving omitted ones", async () => {
  const faults = [{ FirstDTC: "0001" }, { FirstDTC: "0002" }];
  const before = scan([], [], [], [{ ...checked, faults }]);
  const data = await collect({
    obdFaults: async () => ({ readiness: [] }),
    readEcuFaults: async () => ({ faults: faults.slice(0, 1), complete: false, history_key: "original" }),
  }, [card], () => {});
  const [unit] = compare(before, recordScan(key, data, "partial"));
  assert.equal(coverageState(unit.after), "partial");
  assert.deepEqual(unit.faults.map(row => row.change), ["recurring", "indeterminate"]);
});

test("one empty list cannot hide an incomplete check on a single scan", () => {
  for (const status of ["Failed", "Silent", "Malformed"]) {
    const [unit] = compare(undefined, scan([], [service(), service(7, status)]));
    assert.equal(coverageState(unit.after), "partial");
  }
  assert.equal(coverageState(scan([], [service(), service(7, "Unsupported")]).units[0]), "complete");
  assert.equal(coverageState(scan([], [service(3, "Silent")]).units[0]), "unavailable");
});

test("history requires a selected car and a confirmed live VIN outside Demo", () => {
  assert.equal(historyKey(undefined), undefined);
  assert.equal(historyKey(profile()), undefined);
  assert.equal(historyKey({ ...profile(), hint: choice }), undefined);
  assert.equal(historyKey({ ...profile(), choice, unconfirmed: true }), undefined);
  assert.equal(key, "vehicle:" + vin);
  assert.equal(historyKey(profile(vin, true), true), undefined);
});

test("two cars on one adapter and Demo never share comparisons or write permissions", () => {
  const other = historyKey({ ...profile("ZZZTEST0000000002"), choice });
  const simulated = profile(vin, true);
  const demo = historyKey({ ...simulated, choice }, true);
  assert.notEqual(demo, historyKey({ ...simulated, choice: { ...choice, name: "Red" } }, true));
  const saved = recordScan(key, { obd: { confirmation: "private", targets: ["a"], services: [service()],
    codes: [], kwp_codes: [] }, ecus: [{ card: { ...card, ident: "private" }, faults: [] }] }, "complete");
  assert.doesNotMatch(JSON.stringify(saved), /private|confirmation|targets/);
  assert.equal(new Set([key, other, demo]).size, 3);
  for (const vehicle of [other, demo]) assert.throws(() => compare(saved, { ...saved, vehicle }));
  for (const uncertain of [profile(null), profile("short"), profile("demo"), profile(vin, false, [{ vin }, { vin: "other" }])]) {
    assert.equal(historyKey({ ...uncertain, choice }), undefined);
  }
});
