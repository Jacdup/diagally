import test from "node:test";
import assert from "node:assert/strict";
import { collect, documentHtml, reportVin } from "./diagnosticReport.ts";

test("reports the VIN source and prefers Mode 09 over standard fallbacks", () => {
  const doip = "ZZZTEST0000000003";
  const uds = [{ vin: "ZZZTEST0000000002", ecu: "7E0" }];
  const obd = [{ vin: "ZZZTEST0000000001", ecu: "7E1" }];
  assert.deepEqual(reportVin({ obd, uds }, doip), {
    value: "ZZZTEST0000000001", ecu: "7E1", source: "obd",
  });
  assert.equal(reportVin({ obd: [], uds }, doip).source, "uds");
  assert.equal(reportVin({ obd: [], uds: [] }, doip).source, "doip");
  assert.equal(reportVin({ obd: [], uds: [] }, "00000000000000000"), null);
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
  assert.match(data.ecus[0].problem, /No reply/);
  assert.deepEqual(data.ecus[1].faults, []);
  assert.equal(data.ecus[2].card.matched, "unknown");
});

test("tries readiness separately if the OBD fault read fails", async () => {
  const data = await collect({
    obdFaults: async () => { throw Error("No OBD"); },
    obdReadiness: async () => [{ ecu: "02" }],
  }, [], () => {});
  assert.match(data.obdProblem, /No OBD/);
  assert.equal(data.readiness[0].ecu, "02");
});

test("standalone report escapes its title and includes print styles", () => {
  const html = documentHtml("</title><script>", "en", "article{color:black}", "<article>Ready</article>");
  assert.ok(!html.includes("<script>"));
  assert.match(html, /article\{color:black\}/);
  assert.match(html, /<article>Ready/);
});
