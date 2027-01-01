import type { VehicleInformation } from "./api";
import type { Diagnostics } from "./diagnosticReport";

export type Snapshot = Omit<Diagnostics, "ecus"> & {
  attempted?: boolean;
  time?: Date;
  readinessTime?: Date;
  ecus: (Diagnostics["ecus"][number] & { time?: Date })[];
};

/** A unit replying to identification or self-tests alone hasn't reported its faults. */
export function faultCoverage(obd: Diagnostics["obd"], readiness = obd?.readiness ?? []) {
  const services = obd?.services ?? [];
  const responders = new Set([
    ...services.map(row => row.ecu), ...readiness.map(row => row.ecu),
    ...(obd?.codes ?? []).map(row => row.ecu), ...(obd?.kwp_codes ?? []).map(row => row.ecu),
  ]);
  const checks = services.filter(row => [3, 7, 10, 0x18, 0x19].includes(row.service));
  const answered = new Set(checks.filter(row => row.status === "Available").map(row => row.ecu));
  const incomplete = checks.some(row => !["Available", "Unsupported"].includes(row.status))
    || [...responders].some(id => !answered.has(id));
  const codes = (obd?.codes.length ?? 0) + (obd?.kwp_codes.length ?? 0);
  const standard = codes > 0 || (answered.size > 0 && !incomplete) ? codes : undefined;
  const missing = checks.filter(row => row.status !== "Available");
  return { responders, available: !!answered.size || codes > 0, incomplete, standard, missing };
}

export function summarize({ attempted, obd, readiness = [], ecus }: Snapshot, info?: VehicleInformation) {
  const { responders, available, incomplete, standard } = faultCoverage(obd, readiness);
  const monitors = readiness.flatMap(row => row.monitors);
  const units = ecus.map(({ card, faults, time, complete }) => ({
    card, time, complete, faults: complete === false && !faults?.length ? undefined : faults?.length,
  }));
  // Scanned units and standard responders have different addressing schemes.
  // Never add both totals and count the same control unit twice.
  const named = new Set(info?.obd.filter(row => row.ecu_name || row.calibration_ids.length).map(row => row.ecu));
  for (const row of info?.uds ?? []) {
    if (row.bus === "CAN" && (row.supplier || row.hardware_number || row.software_version)) named.add(row.ecu);
  }
  const identified = units.length ? units.filter(row => row.card.matched === "exact").length
    : [...responders].filter(id => named.has(id)).length;
  const total = units.length || responders.size;
  const someResults = available || units.some(row => row.faults != null)
    || readiness.some(row => row.lamp != null || row.monitors.length);
  const partial = incomplete || standard == null || !readiness.length || readiness.some(row => row.lamp == null)
    || obd?.services.some(row => !["Available", "Unsupported"].includes(row.status))
    || units.some(row => row.complete === false || row.faults == null || row.card.matched !== "exact");
  const status = !attempted ? "unscanned" : !someResults ? "failed" : partial ? "partial" : "complete";
  return { status, standard, identified, unidentified: total - identified, total, units,
    monitors: { total: monitors.length, ready: monitors.filter(row => row.ready).length } } as const;
}
