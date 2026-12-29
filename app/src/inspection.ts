import type { Fault, InspectionCounters, Measurement, ObdCode } from "./api";
import type { Diagnostics } from "./diagnosticReport";

function distance(value?: number | null): value is number {
  return value != null && Number.isFinite(value) && value >= 0;
}

function count(value?: number | null): value is number {
  return value != null && Number.isSafeInteger(value) && value > 0;
}

function average(reported?: number, mileage?: number, starts?: number, counters?: InspectionCounters) {
  if (reported != null) return { km: reported, basis: "reported" } as const;
  if (mileage != null && starts != null) return { km: mileage / starts, basis: "starts" } as const;
  if (distance(counters?.distance_since_clear_km) && count(counters?.trips_since_clear)) {
    return { km: counters.distance_since_clear_km / counters.trips_since_clear, basis: "recent" } as const;
  }
}

// Match an explicit event, never a fault in a deployment circuit or sensor.
const deployment = /^(?:(?:driver|passenger|front|side|curtain) )?air ?bags? (?:deployed|deployment recorded)$/i;

/** Stored or pending alone doesn't establish whether a fault is active. */
export function codeState(code: ObdCode) {
  if (code.test_failed) return "active";
  if (code.test_failed === false && code.stored) return "previous";
}

export function faultState(fault: Fault) {
  function flag(name: string) {
    const value = Object.entries(fault).find(([key]) =>
      key.toLowerCase().replace(/^dtcstatus\./, "") === name)?.[1].trim();
    if (value && /^(?:0*1|yes|true|on)$/i.test(value)) return true;
    if (value && /^(?:0+|no|false|off)$/i.test(value)) return false;
  }
  const failed = flag("testfailed");
  const status = Object.entries(fault).find(([key]) => /^(?:fault|dtc)?status$/i.test(key))?.[1].trim();
  if (failed || flag("active") || status?.match(/^(active|present|current)$/i)) return "active";
  if (flag("intermittent") || status?.match(/^(intermittent|sporadic)$/i)) return "intermittent";
  if (status?.match(/^(previous|historical|past)$/i)) return "previous";
  if (failed === false && flag("confirmeddtc")) return "previous";
}

function faultCounts({ ecus, obd }: Diagnostics) {
  const states = { active: 0, previous: 0, intermittent: 0, unknown: obd?.kwp_codes.length ?? 0 };
  for (const code of obd?.codes ?? []) states[codeState(code) ?? "unknown"]++;
  for (const { faults, reading } of ecus) {
    for (const fault of faults ?? []) {
      const state = reading?.approximate ? undefined : faultState(fault);
      states[state ?? "unknown"]++;
    }
  }
  return states;
}

/** Don't let the same unit corroborate its own reading through two routes. */
function odometerReadings(ecus: Diagnostics["ecus"], counters?: InspectionCounters) {
  const readings = Object.entries(counters?.odometers ?? {}).map(([ecu, km]) => ({
    ecu, km, name: ecus.find(({ reading }) => reading?.inspection?.can_id === ecu)?.card.name,
  }));
  for (const { card, reading } of ecus) {
    const unit = reading?.inspection;
    if (!unit || reading?.approximate || !distance(unit.odometer_km)) continue;
    if (unit.can_id && readings.some(({ ecu }) => ecu === unit.can_id)) continue;
    readings.push({ ecu: card.address, km: unit.odometer_km, name: card.name });
  }
  return readings;
}

export function inspectionSummary(data: Diagnostics, counters?: InspectionCounters) {
  const { ecus, obd } = data;
  const units = ecus.flatMap(({ card, reading }) =>
    reading?.inspection && !reading.approximate ? [{ name: card.name, ...reading.inspection }] : []);
  const odometers = odometerReadings(ecus, counters);
  const distances = odometers.map((row) => row.km);
  // Round to the displayed metre before comparing independently scaled values.
  const spread = distances.length > 1
    ? Math.round((Math.max(...distances) - Math.min(...distances)) * 1000) / 1000
    : undefined;
  const reported = units.map((row) => row.average_km).find(distance);
  const mileage = [counters?.odometer_km, ...distances].find(distance);
  const starts = [counters?.starts, ...units.map((row) => row.starts)].find(count);
  const hours = [counters?.engine_hours, ...units.map((row) => row.engine_hours)].find(distance);
  const speed = hours && mileage != null ? mileage / hours : undefined;
  const sinceClear = [counters?.distance_since_clear_km, ...units.map((row) => row.distance_since_clear_km)].find(distance);
  const warmups = [counters?.warmups, ...units.map((row) => row.warmups)].find(distance);
  function recorded(key: "deployed" | "crash" | "pretensioner", pattern: RegExp) {
    if (units.some((unit) => unit[key] === true)) return true;
    if (ecus.some(({ faults, reading }) => !reading?.approximate && faults?.some((fault) =>
      Object.values(fault).some((value) => pattern.test(value.trim()))))) return true;
    if (units.some((unit) => unit[key] === false)) return false;
  }
  const states = faultCounts(data);
  const faults = Object.values(states).reduce((a, b) => a + b, 0);
  const monitors = (data.readiness ?? obd?.readiness ?? []).flatMap((unit) => unit.monitors);
  const readiness = { total: monitors.length, ready: monitors.filter((m) => m.ready).length };
  const checked = ecus.filter((row) => row.faults != null && !row.reading?.approximate).length;
  const checks = obd?.services.filter((row) => [3, 7, 10, 0x18, 0x19].includes(row.service));
  return {
    mileage, starts, trip: average(reported, mileage, starts, counters),
    deployed: recorded("deployed", deployment),
    crash: recorded("crash", /^(?:crash|collision) (?:recorded|detected|data stored)$/i),
    pretensioner: recorded("pretensioner", /^(?:seat ?belt )?pretensioner (?:activated|deployed|fired)$/i),
    faults, states, checked, readiness, units, odometers, spread, hours, speed, sinceClear, warmups,
    incomplete: !ecus.length || checked < ecus.length
      || !checks?.some((row) => row.status === "Available")
      || checks.some((row) => row.status === "Failed" || row.status === "Malformed"),
  };
}

export function measured(value: number, unit: string) {
  const text = value.toLocaleString(undefined, { maximumFractionDigits: 3 });
  return unit ? `${text} ${unit}` : text;
}

export function conditionReadings(units: ReturnType<typeof inspectionSummary>["units"], counters?: InspectionCounters) {
  const readings: (Measurement & { name?: string })[] = [];
  function add(kind: Measurement["kind"], value: number | null | undefined, unit: string) {
    if (distance(value)) readings.push({ kind, value, unit, cylinder: null });
  }
  add("voltage", counters?.voltage, "V");
  add("regenDistance", counters?.regen_km, "km");
  add("regenInterval", counters?.regen_minutes, "min");
  add("tractionHealth", counters?.traction_health, "%");
  add("cellSpread", counters?.cell_spread_mv, "mV");
  const standard = new Set(readings.map((item) => item.kind));
  for (const { name, condition } of units) {
    for (const item of condition ?? []) {
      if (!standard.has(item.kind)) readings.push({ ...item, name });
    }
  }
  return readings;
}
