import test from "node:test";
import assert from "node:assert/strict";
import { collect, documentHtml, identifyForReport, reportUnits, reportVin, reportVins } from "./diagnosticReport.ts";
import { FaultScans } from "./faults.ts";

test("compares live VINs and retains each source when they disagree", () => {
  const gateway_vin = "ZZZTEST0000000003";
  const uds = [{ vin: "ZZZTEST0000000002", ecu: "7E0", bus: "CAN" }];
  const obd = [{ vin: "ZZZTEST0000000001", ecu: "7E1" }];
  assert.deepEqual(reportVin({ obd, uds, gateway_vin }), {
    value: null,
    conflicts: [
      { ...obd[0], bus: "CAN" }, uds[0], { ecu: null, bus: null, vin: gateway_vin },
    ],
  });
  assert.deepEqual(reportVin({ obd: [obd[0], { ...obd[0], ecu: "7E2" }], uds: [], gateway_vin: null }),
    { value: obd[0].vin, conflicts: [] });
  assert.deepEqual(reportVin({ obd: [], uds: [], gateway_vin }), { value: gateway_vin, conflicts: [] });
  assert.deepEqual(reportVin({ obd: [], uds: [], gateway_vin: null }), { value: null, conflicts: [] });
});

test("an inspection compares scanned VINs even when the fault list is unavailable", async () => {
  const vin = "ZZZTEST0000000001";
  const card = { address: "01", bus: "CAN", name: "Body" };
  const data = await collect({
    obdFaults: async () => ({ readiness: [] }),
    readEcuFaults: async () => ({ vin, inspection: { can_id: "701" }, faults: null }),
  }, [card], () => {});
  assert.equal(data.ecus[0].faults, undefined);
  const info = { obd: [{ ecu: "701", vin }], uds: [{ ecu: "01", bus: "CAN", vin }], gateway_vin: null };
  assert.equal(reportVins(info, data.ecus).length, 1);
  const other = "ZZZTEST0000000002";
  const result = reportVin({ obd: [], uds: [], gateway_vin: other }, data.ecus);
  assert.equal(result.value, null);
  assert.deepEqual(result.conflicts.map((item) => item.vin), [other, vin]);
});

test("a stalled identification read does not prevent a report", async () => {
  assert.equal(await identifyForReport(() => new Promise(() => {}), 1), undefined);
  const info = { obd: [], uds: [], gateway_vin: "ZZZTEST0000000001" };
  assert.equal(await identifyForReport(async () => info), info);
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
    readEcuFaults: async ({ address, bus }) => {
      read.push([address, bus]);
      if (bus === "CAN") throw Error("No reply");
      return { faults: [], confirmation: null };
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

test("the live preview and report retain incomplete lists even when no record decoded", async () => {
  const scans = new FaultScans();
  const cards = [{ matched: "exact" }, { matched: "exact" }];
  const data = await collect({
    obdFaults: async () => ({ readiness: [] }),
    readEcuFaults: card => scans.ecu(card, async () => ({
      faults: card === cards[0] ? [{ DTC: "0001" }] : [], complete: false, confirmation: null,
    })),
  }, cards, () => {});
  for (const result of [data, await scans.snapshot(cards)]) {
    assert.deepEqual(result.ecus.map(row => row.complete), [false, false]);
    assert.deepEqual(result.ecus.map(row => row.faults), [[{ DTC: "0001" }], []]);
  }
});

test("cancelling a scan waits for the current read and skips the remaining units and fallback", async () => {
  for (const stage of ["standard", "unit"]) {
    const cancel = new AbortController();
    const calls = [];
    await assert.rejects(collect({
      obdFaults: async () => {
        calls.push("standard");
        if (stage === "standard") {
          cancel.abort();
          throw Error("No reply");
        }
        return { readiness: [] };
      },
      obdReadiness: async () => { calls.push("fallback"); return []; },
      readEcuFaults: async () => {
        calls.push("unit");
        cancel.abort();
        return { faults: [] };
      },
    }, [{}, {}], () => {}, cancel.signal), { name: "AbortError" });
    assert.deepEqual(calls, stage === "standard" ? ["standard"] : ["standard", "unit"]);
  }
});

test("progress counts only readable units and advances after a failed read", async () => {
  const updates = [];
  await collect({
    obdFaults: async () => ({ readiness: [] }),
    readEcuFaults: async () => { throw Error("No reply"); },
  }, [{ name: "Motor" }, { matched: "unknown" }, { name: "Body" }],
  (card, index, total) => updates.push([card.name, index, total]));
  assert.deepEqual(updates, [["Motor", 1, 2], ["Body", 2, 2]]);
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

test("approximate VINs cannot supply the header, corroborate it or contradict it", () => {
  const info = { obd: [], uds: [], gateway_vin: null };
  const row = { card: { bus: "CAN", address: "01" }, reading: { approximate: true, vin: "ZZZTEST0000000001" } };
  assert.deepEqual(reportVin(info, [row]), { value: null, conflicts: [] });
  for (const vin of [row.reading.vin, "ZZZTEST0000000002"]) {
    const live = { ...info, gateway_vin: vin };
    assert.equal(reportVins(live, [row]).length, 1);
    assert.deepEqual(reportVin(live, [row]), { value: vin, conflicts: [] });
  }
});
