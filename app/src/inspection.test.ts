import test from "node:test";
import assert from "node:assert/strict";
import { faultState, inspectionSummary } from "./inspection.ts";

const counters = { odometer_km: 10000, starts: 500, distance_since_clear_km: 250, trips_since_clear: 10 };
const row = (inspection, faults = []) => ({ reading: { inspection }, faults, card: { name: "Test" } });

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
