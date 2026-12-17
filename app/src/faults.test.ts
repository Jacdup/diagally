import assert from "node:assert/strict";
import test from "node:test";
import { title } from "./faults.ts";

test("names a fault by its faulty part, whatever the ECU file calls it", () => {
  assert.equal(title({ Status: "Present", DTCDeviceIdentifier: "Battery voltage" }), "Battery voltage");
  assert.equal(title({ DTC: "9005", Status: "Stored" }), "9005");
  assert.equal(title({ Status: "Stored" }), "Stored");
});
