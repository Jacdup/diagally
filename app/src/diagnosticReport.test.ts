import test from "node:test";
import assert from "node:assert/strict";
import { collect, documentHtml, generalReport, identifyForReport, reportUnits, reportVersion, reportVin, reportVins } from "./diagnosticReport.ts";
import { FaultScans } from "./faults.ts";
import { identify, dashboardProfile } from "./vehicleProfiles.ts";
import { historyKey } from "./scanHistory.ts";

test("the report version keeps the Git tag and its build number, including a tagged release", () => {
  assert.equal(reportVersion("v1.0.0-58-gabc1234"), "v1.0.0-58");
  assert.equal(reportVersion("v1.0.0-0-gabc1234"), "v1.0.0-0");
  assert.equal(reportVersion("v2.0-rc-1-42-g123abcd"), "v2.0-rc-1-42");
  assert.equal(reportVersion(""), undefined);
});

function reportFixture() {
  const scans = new FaultScans();
  const calls: string[] = [];
  const cards = [{ matched: "exact" }, { matched: "unknown" }];
  const reader = {
    obdFaults: async () => { calls.push("standard"); return { codes: [], readiness: [], services: [], kwp_codes: [] }; },
    readEcuFaults: async () => { calls.push("unit"); return { faults: [], complete: true }; },
    vehicleInformation: async () => { calls.push("identity"); return { obd: [], uds: [], gateway_vin: null }; },
  };
  const preview = (signal = new AbortController().signal) =>
    generalReport(scans, reader, cards, () => {}, () => {}, signal);
  return { scans, calls, cards, reader, preview };
}

test("reports reuse a completed Overview pass including missing replies without extending five minutes", async t => {
  t.mock.timers.enable({ apis: ["Date"], now: 1000 });
  const { scans, calls, cards, preview } = reportFixture();
  const data = { readiness: [{ ecu: "01" }], ecus: cards.map(card => ({ card })) };
  const identity = { obd: [], uds: [], gateway_vin: "ZZZTEST0000000001" };
  scans.completedScan(data, identity);
  t.mock.timers.tick(299999);
  const first = await preview();
  assert.equal(first.data, data);
  assert.equal(first.identification, identity);
  assert.equal(first.time.getTime(), 1000);
  assert.deepEqual(calls, []);
  t.mock.timers.tick(1);
  await preview();
  await preview();
  assert.deepEqual(calls, ["standard", "unit", "identity"]);
});

test("a recent individual read is reused only for that unit and never for another car", async t => {
  t.mock.timers.enable({ apis: ["Date"], now: 1000 });
  const { scans, calls, cards, reader, preview } = reportFixture();
  await scans.ecu(cards[0], reader.readEcuFaults);
  t.mock.timers.tick(290000);
  await preview();
  assert.deepEqual(calls.splice(0), ["unit", "standard", "identity"]);
  t.mock.timers.tick(10001);
  await preview();
  assert.deepEqual(calls.splice(0), ["unit", "identity"]);
  scans.reset();
  await preview();
  assert.deepEqual(calls.splice(0), ["standard", "unit", "identity"]);
  cards[0] = { ...cards[0] };
  await preview();
  assert.deepEqual(calls, ["unit", "identity"]);
});

test("a separate readiness refresh updates the report without renewing the earlier fault scan", async t => {
  t.mock.timers.enable({ apis: ["Date"], now: 1000 });
  const { scans, calls, reader, preview } = reportFixture();
  await scans.scanObd(reader.obdFaults);
  t.mock.timers.tick(1000);
  const readiness = await scans.scanReadiness(async () => [{ ecu: "01", lamp: true, monitors: [] }]);
  const report = await preview();
  assert.equal(report.data.readiness, readiness);
  assert.equal(report.time.getTime(), 1000);
  assert.deepEqual(calls, ["standard", "unit", "identity"]);
});

test("cancelled and failed passes never qualify as completed reports", async () => {
  const { scans, calls, cards, reader, preview } = reportFixture();
  const cancel = new AbortController();
  const read = reader.readEcuFaults;
  reader.readEcuFaults = async () => { cancel.abort(); return read(); };
  await assert.rejects(preview(cancel.signal), { name: "AbortError" });
  assert.equal(scans.recentScan(cards), undefined);
  reader.readEcuFaults = read;
  scans.reset();
  scans.completedScan({ ecus: cards.map(card => ({ card })) });
  calls.length = 0;
  await preview();
  assert.deepEqual(calls, ["standard", "unit", "identity"]);
});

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

test("a slow optional read keeps the latest VIN snapshot for this report only", async () => {
  const first = { obd: [], uds: [], gateway_vin: "ZZZTEST0000000001" };
  const conflict = { ...first, obd: [{ ecu: "701", vin: "ZZZTEST0000000002" }] };
  const fallback = await identifyForReport(progress => {
    progress(first);
    progress(conflict);
    return new Promise(() => {});
  }, 5);
  assert.equal(reportVin(fallback).conflicts.length, 2);
  assert.equal(await identifyForReport(async progress => {
    progress(first);
    return conflict;
  }), conflict);
  assert.equal(await identifyForReport(progress => {
    progress(first);
    progress(null);
    return new Promise(() => {});
  }, 5), undefined);
});

test("a conflict or reconnect after the preview deadline cannot link partial results to a car", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const first = { obd: [], uds: [], gateway_vin: "ZZZTEST0000000001" };
  const conflict = { ...first, obd: [{ ecu: "701", vin: "ZZZTEST0000000002" }] };
  const saved = { getItem: () => JSON.stringify({ make: "Dacia", model: "Duster" }) };
  const previous = identify(reportVin(first), false, saved);
  assert.equal(historyKey(previous), "vehicle:" + first.gateway_vin);
  for (const late of [conflict, null]) {
    const { scans, cards, preview } = reportFixture();
    let update;
    const worker = Promise.withResolvers();
    const pending = identifyForReport(progress => {
      update = progress;
      progress(first);
      return worker.promise;
    });
    t.mock.timers.tick(4000);
    const snapshot = await pending;
    const vin = reportVin(snapshot);
    assert.equal(vin.provisional, first.gateway_vin);
    assert.equal(vin.value, null);
    assert.equal(historyKey(identify(vin, false, saved, previous)), undefined);
    assert.equal((await dashboardProfile(previous, 1, 2, false, saved, async () => vin)).key, undefined);
    scans.completedScan({ obd: {}, ecus: cards.map(card => ({ card })) }, snapshot);
    update(late);
    worker.resolve(late ?? first);
    const cached = await preview();
    assert.equal(cached.identification.provisional, true);
    assert.equal(reportVin(cached.identification).value, null);
    assert.equal(first.provisional, undefined);
  }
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
