import test from "node:test";
import assert from "node:assert/strict";
import { conditionReadings, faultState, inspectionSummary } from "./inspection.ts";

const counters = { odometer_km: 10000, starts: 500, distance_since_clear_km: 250, trips_since_clear: 10 };
const row = (inspection, faults = []) => ({ reading: { inspection }, faults, card: { name: "Test" } });

test("compares independent odometers and calculates average speed from total hours", () => {
  const ecus = [row({ can_id: "7E0", odometer_km: 10000 }), row({ odometer_km: 11000 })];
  const summary = inspectionSummary({ ecus }, { ...counters, engine_hours: 250, odometers: { "7E0": 10000 } });
  assert.equal(summary.odometers.length, 2);
  assert.equal(summary.spread, 1000);
  assert.equal(summary.speed, 40);
  assert.equal(inspectionSummary({ ecus: [row({ odometer_km: 20, engine_hours: 0 })] }).speed, undefined);
  assert.equal(inspectionSummary({ ecus: [] }, counters).spread, undefined);
  assert.equal(inspectionSummary({ ecus: [row({ odometer_km: 0.1 + 0.2 }), row({ odometer_km: 0.3 })] }).spread, 0);
});

test("tracks coverage, incomplete readiness and fault states without counting stored codes as active", () => {
  const data = {
    ecus: [row({}, [{ Status: "Intermittent" }, { "DTCStatus.TestFailed": "01" }]), { card: {} }],
    obd: { codes: [{ stored: true, uds_status: null }, { stored: true, uds_status: 8, test_failed: false }], kwp_codes: [], services: [] },
    readiness: [{ monitors: [{ ready: false }, { ready: true }] }],
  };
  const summary = inspectionSummary(data);
  assert.equal(summary.checked, 1);
  assert.deepEqual(summary.readiness, { ready: 1, total: 2 });
  assert.deepEqual(summary.states, { active: 1, previous: 1, intermittent: 1, unknown: 1 });
});

test("keeps separate crash, pretensioner and airbag records and independent clear counters", () => {
  const data = { ecus: [row({ crash: true, pretensioner: false, engine_hours: 500, warmups: 12 }),
    row({ pretensioner: true, deployed: false })] };
  const summary = inspectionSummary(data, { ...counters, warmups: 0 });
  assert.equal(summary.crash, true);
  assert.equal(summary.pretensioner, true);
  assert.equal(summary.deployed, false);
  assert.equal(summary.warmups, 0);
  assert.equal(summary.speed, 20);
});

test("a direct average wins over mileage per start and recent trips", () => {
  const data = { ecus: [row({ average_km: 12.5 })] };
  assert.deepEqual(inspectionSummary(data, counters).trip, { km: 12.5, basis: "reported" });
  assert.deepEqual(inspectionSummary({ ecus: [] }, counters).trip, { km: 20, basis: "starts" });
  assert.deepEqual(inspectionSummary({ ecus: [row({ starts: 24 }), row({ odometer_km: 300 })] }).trip,
    { km: 12.5, basis: "starts" });
});

test("never divides lifetime distance by resettable trips, zero or invalid counts", () => {
  const data = { ecus: [] };
  assert.deepEqual(inspectionSummary(data, { ...counters, starts: 0 }).trip, { km: 25, basis: "recent" });
  for (const starts of [null, 0, -1, Infinity, 2.5]) {
    assert.equal(inspectionSummary(data, { odometer_km: 4000, starts, trips_since_clear: 10 }).trip, undefined);
  }
});

test("only explicit deployment evidence counts and a positive overrides a zero", () => {
  const unknown = row({}, [{ DTC: "Airbag deployment circuit open" }, { DTC: "Airbag not deployed" }]);
  assert.equal(inspectionSummary({ ecus: [unknown] }).deployed, undefined);
  const zero = row({ deployed: false });
  assert.equal(inspectionSummary({ ecus: [zero] }).deployed, false);
  assert.equal(inspectionSummary({ ecus: [zero, row({ deployed: true })] }).deployed, true);
  assert.equal(inspectionSummary({ ecus: [row({}, [{ DTC: "Driver airbag deployed" }])] }).deployed, true);
});

test("includes historical faults even when no longer active and flags missing coverage", () => {
  const summary = inspectionSummary({
    ecus: [row({}, [{ DTC: "Old fault", active: "No" }]), { card: { name: "Silent" } }],
    obd: { codes: [{ stored: true }, { pending: true }], kwp_codes: [{ code: "1234" }], services: [] },
  });
  assert.equal(summary.faults, 4);
  assert.equal(summary.incomplete, true);
});

test("distinguishes a previous fault from one that is still active when status is known", () => {
  assert.equal(faultState({ "DTCStatus.TestFailed": "00", "DTCStatus.ConfirmedDTC": "01" }), "previous");
  assert.equal(faultState({ "DTCStatus.TestFailed": "Yes" }), "active");
  assert.equal(faultState({ "DTCStatus.TestFailed": "No" }), undefined);
  assert.equal(faultState({ DTC: "Example", Status: "Unknown" }), undefined);
});

test("a missing or approximate response never clears the deployment history", () => {
  const reading = row({ deployed: false });
  reading.reading.approximate = true;
  assert.equal(inspectionSummary({ ecus: [reading] }).deployed, undefined);
  assert.equal(inspectionSummary({ ecus: [] }).deployed, undefined);
});

test("uses standard readings first and keeps individual cylinder readings and measured zeros", () => {
  const units = [{ name: "Engine", condition: [
    { kind: "regenDistance", value: 260, unit: "km" },
    { kind: "injectorCorrection", cylinder: 2, value: -0.5, unit: "mg/stroke" },
    { kind: "misfires", cylinder: 1, value: 0, unit: "" },
  ] }];
  const result = conditionReadings(units, { regen_km: 310, cell_spread_mv: 0 });
  assert.deepEqual(result.map((item) => [item.kind, item.value]), [
    ["regenDistance", 310], ["cellSpread", 0], ["injectorCorrection", -0.5], ["misfires", 0],
  ]);
  assert.equal(result[2].cylinder, 2);
});

test("a crash sensor fault or a circuit fault cannot establish an accident", () => {
  const data = { ecus: [row({}, [{ DTC: "Crash sensor fault" }, { DTC: "Pretensioner circuit open" }])] };
  assert.equal(inspectionSummary(data).crash, undefined);
  assert.equal(inspectionSummary(data).pretensioner, undefined);
  assert.equal(inspectionSummary(data).speed, undefined);
});
