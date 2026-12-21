import test from "node:test";
import assert from "node:assert/strict";
import { collect, documentHtml, reportUnits, reportVin } from "./diagnosticReport.ts";

test("prefers the Mode 09 VIN over standard fallbacks", () => {
  const doip = "ZZZTEST0000000003";
  const uds = [{ vin: "ZZZTEST0000000002", ecu: "7E0" }];
  const obd = [{ vin: "ZZZTEST0000000001", ecu: "7E1" }];
  assert.equal(reportVin({ obd, uds }, doip), "ZZZTEST0000000001");
  assert.equal(reportVin({ obd: [], uds }, doip), "ZZZTEST0000000002");
  assert.equal(reportVin({ obd: [], uds: [] }, doip), doip);
  assert.equal(reportVin({ obd: [], uds: [] }, "00000000000000000"), null);
});

test("groups identification by control unit and supplies names without addresses", () => {
  const units = reportUnits({
    obd: [{ ecu: "7E0", ecu_name: "Engine", calibration_ids: [], calibration_verification_numbers: [] }],
    uds: [{ ecu: "7E0", bus: "CAN", uds_version: "3.0.0.0" }],
  }, { ecus: [], readiness: [{ ecu: "7E1" }] }, (n) => `Control unit ${n}`);
  assert.equal(units.identification.length, 1);
  assert.equal(units.identification[0].uds.uds_version, "3.0.0.0");
  assert.equal(units.name("7E0"), "Engine");
  assert.equal(units.name("7E1"), "Control unit 2");
});

test("uses the monitors from the fault read and keeps failures separate from clean ECUs", async () => {
  const readiness = [{ ecu: "01", lamp: false, monitors: [] }];
  const read = [];
  const data = await collect({
    obdFaults: async () => ({ readiness }),
    readEcuFaults: async (address, bus) => {
      read.push([address, bus]);
      if (bus === "CAN") throw Error("No reply");
      return [];
    },
  }, [
    { address: "01", bus: "CAN" }, { address: "01", bus: "DoIP" }, { matched: "unknown" },
  ], () => {});
  assert.deepEqual(read, [["01", "CAN"], ["01", "DoIP"]]);
  assert.deepEqual(data.readiness, readiness);
  assert.equal(data.ecus[0].faults, undefined);
  assert.deepEqual(data.ecus[1].faults, []);
  assert.equal(data.ecus[2].card.matched, "unknown");
});

test("tries readiness separately if the OBD fault read fails", async () => {
  const data = await collect({
    obdFaults: async () => { throw Error("No OBD"); },
    obdReadiness: async () => [{ ecu: "02" }],
  }, [], () => {});
  assert.equal(data.obd, undefined);
  assert.equal(data.readiness[0].ecu, "02");
});

test("standalone report escapes its title and includes print styles", () => {
  const html = documentHtml("</title><script>", "en", "article{color:black}", "<article>Ready</article>");
  assert.ok(!html.includes("<script>"));
  assert.match(html, /article\{color:black\}/);
  assert.match(html, /<article>Ready/);
});
