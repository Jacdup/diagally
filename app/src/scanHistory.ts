import type { Card, Fault, ObdFaults, Readiness, VehicleInformation } from "./api";
import type { Diagnostics } from "./diagnosticReport";
import type { summarize } from "./overview";
import type { VehicleProfile } from "./vehicleProfiles";

export function historyKey(profile: VehicleProfile | undefined, demo = false) {
  if (!profile?.choice || profile.unconfirmed) return;
  const { name, make, model } = profile.choice;
  return demo ? "demo:" + JSON.stringify([name, make, model]) : profile.key;
}

const conventional = ["stored", "pending", "permanent"] as const;
type Kind = typeof conventional[number];
type Check = Kind | "enhanced" | "manufacturer" | "individual";
type Availability = ObdFaults["services"][number]["status"] | "Skipped";
const checks: Record<number, Check> = {
  3: "stored", 7: "pending", 10: "permanent", 24: "manufacturer", 25: "enhanced",
};

export type SavedFault = {
  source: "standard" | "enhanced" | "manufacturer" | "individual";
  code: string;
  kinds?: Kind[];
  status?: number;
  failed?: boolean | null;
  fields?: Fault;
};

export type ScanUnit = {
  id: string;
  name?: string;
  match?: Card["matched"];
  historyKey?: string;
  coverage: Partial<Record<Check, Availability>>;
  faults: SavedFault[];
  lamp?: boolean | null;
  monitors?: Readiness["monitors"];
};

export type SavedScan = {
  vehicle: string;
  time: number;
  status: ReturnType<typeof summarize>["status"];
  units: ScanUnit[];
};

function individualFault(fields: Fault): SavedFault {
  // Failure type distinguishes two different faults on the same component.
  // Status flags can change between reads and aren't part of the code.
  const names = Object.keys(fields);
  const device = names.find(name => /DeviceIdentifier|FirstDTC|^DTC$|^(?:fault|dtc)?\s*code$/i.test(name))
    ?? names.find(name => !/status|active|intermittent|testFailed|failureType/i.test(name));
  const type = names.find(name => /FailureType/i.test(name));
  const code = device && fields[device] ? [fields[device], type && fields[type]].filter(Boolean).join(" · ") : "";
  return { source: "individual", code, fields };
}

/** Copy only evidence from this pass. Live cards, clear confirmations and
 * adapter details must never be restored from a history entry. */
export function recordScan(vehicle: string, data: Diagnostics, status: SavedScan["status"],
  information?: VehicleInformation): SavedScan {
  const units = new Map<string, ScanUnit>();
  function standard(ecu: string, secondLine = data.obd?.second_line) {
    const id = (secondLine ? "secondary:" : "standard:") + ecu;
    let unit = units.get(id);
    if (!unit) {
      const name = information?.obd.find(row => row.ecu === ecu)?.ecu_name || undefined;
      unit = { id, name, coverage: {}, faults: [] };
      units.set(id, unit);
    }
    return unit;
  }
  for (const row of data.obd?.services ?? []) {
    const check = checks[row.service];
    if (check) standard(row.ecu).coverage[check] = row.status;
  }
  for (const row of data.obd?.codes ?? []) {
    standard(row.ecu).faults.push({
      source: row.uds_status == null ? "standard" : "enhanced", code: row.code,
      kinds: conventional.filter(kind => row[kind]), status: row.uds_status ?? undefined, failed: row.test_failed,
    });
  }
  for (const { ecu, code, status } of data.obd?.kwp_codes ?? []) {
    standard(ecu).faults.push({ source: "manufacturer", code, status });
  }
  for (const { ecu, lamp, monitors, second_line } of data.readiness ?? []) {
    Object.assign(standard(ecu, second_line), { lamp, monitors });
  }
  for (const { card, faults, complete, historyKey } of data.ecus) {
    // A diagnostic address and a standard request ID can look identical.
    const id = card.bus + ":" + card.address;
    units.set(id, {
      id, name: card.name, match: card.matched, historyKey,
      coverage: { individual: faults ? complete ? "Available" : "Malformed"
        : card.matched === "unknown" ? "Skipped" : "Failed" },
      faults: faults?.map(individualFault) ?? [],
    });
  }
  return { vehicle, time: Date.now(), status, units: [...units.values()] };
}

export function coverageState(unit?: ScanUnit) {
  const checks = Object.values(unit?.coverage ?? {});
  const available = checks.includes("Available");
  if (!available && !unit?.faults.length && !checks.includes("Malformed")) return "unavailable";
  return available && checks.every(result => result === "Available" || result === "Unsupported")
    ? "complete" : "partial";
}

function replied(unit?: ScanUnit) {
  return !!unit && (unit.faults.length > 0 || unit.lamp != null || !!unit.monitors?.length
    || coverageState(unit) !== "unavailable");
}

function rechecked(fault: SavedFault, before: ScanUnit, after?: ScanUnit) {
  if (!after || !fault.code) return false;
  if (fault.source === "individual") {
    return coverageState(after) === "complete"
      && after.faults.every(row => row.code);
  }
  if (fault.source !== "standard") return after.coverage[fault.source] === "Available";
  // A code may move from pending to stored. Require all previously available
  // lists and every list that actually reported it, even on a partial scan.
  return !!fault.kinds?.length && conventional.every(kind => {
    const result = after.coverage[kind];
    if (before.coverage[kind] === "Available" || fault.kinds?.includes(kind)) return result === "Available";
    return !result || result === "Available" || result === "Unsupported";
  });
}

function monitors(unit?: ScanUnit) {
  const values = new Map<string, boolean>();
  if (unit?.lamp != null) values.set("lamp", unit.lamp);
  for (const { name, ready } of unit?.monitors ?? []) values.set(name, ready);
  return values;
}

type Change = "recurring" | "resolved" | "indeterminate" | "new";
type FaultRow = { code: string; before?: SavedFault; after?: SavedFault; change?: Change };

function faultRows(before: ScanUnit | undefined, after: ScanUnit | undefined, comparing: boolean) {
  const rows: FaultRow[] = [];
  const remaining = after?.faults.slice() ?? [];
  // Same logical address alone is insufficient for decoded individual faults.
  const comparable = !before?.match || !after || (before.match === "exact" && after.match === "exact"
    && !!before.historyKey && before.historyKey === after.historyKey);
  if (before) {
    for (const fault of before.faults) {
      if (!comparable) {
        rows.push({ code: fault.code, before: fault, change: "indeterminate" });
        continue;
      }
      const index = remaining.findIndex(next => !!fault.code && next.source === fault.source && next.code === fault.code);
      const match = index === -1 ? undefined : remaining.splice(index, 1)[0];
      rows.push({ code: fault.code, before: fault, after: match,
        change: match ? "recurring" : rechecked(fault, before, after) ? "resolved" : "indeterminate" });
    }
  }
  for (const fault of remaining) {
    const change = comparable && fault.code ? "new" : "indeterminate";
    rows.push({ code: fault.code, after: fault, change: comparing ? change : undefined });
  }
  return rows;
}

/** A single scan uses the same rows without change labels. */
export function compare(earlier: SavedScan | undefined, later: SavedScan) {
  if (earlier && earlier.vehicle !== later.vehicle) throw new RangeError("Different vehicles");
  const old = new Map(earlier?.units.map(unit => [unit.id, unit]));
  const current = new Map(later.units.map(unit => [unit.id, unit]));
  return Array.from(new Set([...old.keys(), ...current.keys()]), id => {
    const before = old.get(id);
    const after = current.get(id);
    const start = monitors(before);
    const end = monitors(after);
    return {
      name: after?.name || before?.name,
      missing: replied(before) && !replied(after),
      before, after,
      faults: faultRows(before, after, !!earlier),
      readiness: Array.from(new Set([...start.keys(), ...end.keys()]), name =>
        ({ name, before: start.get(name), after: end.get(name) })),
    };
  });
}
