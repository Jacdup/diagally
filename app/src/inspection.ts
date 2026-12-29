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

// Diagnostic addresses and CAN request IDs occupy different namespaces.
function route(bus: string, address: string, canId?: string | null) {
  const request = bus === "CAN" && canId;
  const id = (request || address).toUpperCase().replace(/^0+(?=.)/, "");
  // Eight hex digits select extended CAN even when the numeric ID fits in 11 bits.
  const format = request ? (request.length === 8 ? "extended" : "standard") : "address";
  return [bus, format, id].join(":");
}

function odometerReadings(ecus: Diagnostics["ecus"], counters?: InspectionCounters) {
  const readings = Object.entries(counters?.odometers ?? {}).map(([ecu, km]) => ({
    ecu, km, key: route("CAN", ecu, ecu), name: "", standard: true,
  }));
  for (const { card, reading } of ecus) {
    const unit = reading?.inspection;
    if (!unit || reading?.approximate || !distance(unit.odometer_km)) continue;
    const key = route(card.bus, card.address, unit.can_id);
    const km = unit.odometer_km;
    const match = readings.find(row => row.key === key && row.km === km);
    for (const meter of readings) {
      if (meter.key === key && meter.standard) meter.name ||= card.name;
    }
    if (!match) {
      readings.push({ ecu: card.address, key, km, name: card.name, standard: false });
    }
  }
  return readings;
}

export function inspectionSummary(data: Diagnostics, counters?: InspectionCounters) {
  const { ecus, obd } = data;
  const units = ecus.flatMap(({ card, reading }) =>
    reading?.inspection && !reading.approximate ? [{
      name: card.name, key: route(card.bus, card.address, reading.inspection.can_id), ...reading.inspection,
    }] : []);
  const odometers = odometerReadings(ecus, counters);
  const distances = odometers.map((row) => row.km);
  // Equal readings on one route are already collapsed. A second value
  // leaves that route without a reliable distance for either estimate.
  const meters = new Map<string, number | undefined>();
  for (const { key, km } of odometers) meters.set(key, meters.has(key) ? undefined : km);
  const meterConflict = meters.size < odometers.length;
  const spread = !meterConflict && distances.length > 1
    ? Math.round((Math.max(...distances) - Math.min(...distances)) * 1000) / 1000
    : undefined;
  const reported = units.map((row) => row.average_km).find(distance);
  const mileage = [counters?.odometer_km, ...distances].find(distance);
  // Pair only explicitly cumulative counters with the same responder's odometer.
  const trips = units.find(u => u.total_starts && count(u.starts) && distance(meters.get(u.key)));
  const starts = trips?.starts ?? units.map(u => u.starts).find(count);
  const generic = counters?.engine_hours;
  const hourSources = [
    ...(generic ? [{ key: route("CAN", generic.ecu, generic.ecu), hours: generic.value }] : []),
    ...units.filter(u => u.total_hours).map(u => ({ key: u.key, hours: u.engine_hours })),
  ];
  const speedPair = hourSources.flatMap(({ key, hours }) => {
    const km = meters.get(key);
    return distance(km) && distance(hours) && hours > 0 ? [{ km, hours }] : [];
  })[0];
  const hours = speedPair?.hours ?? generic?.value ?? units.map(u => u.engine_hours).find(distance);
  const speed = speedPair && speedPair.km / speedPair.hours;
  const sinceClear = [counters?.distance_since_clear_km, ...units.map((row) => row.distance_since_clear_km)].find(distance);
  const warmups = [counters?.warmups, ...units.map((row) => row.warmups)].find(distance);
  const negatives = { deployed: [] as string[], crash: [] as string[], pretensioner: [] as string[] };
  function recorded(key: keyof typeof negatives, pattern: RegExp) {
    negatives[key] = units.flatMap(unit => (unit.negative_events?.[key] ?? [])
      .map(field => [unit.name, field].join(" · ")));
    if (units.some((unit) => unit[key] === true)) return true;
    if (ecus.some(({ faults, reading }) => !reading?.approximate && faults?.some((fault) =>
      Object.values(fault).some((value) => pattern.test(value.trim()))))) return true;
  }
  const states = faultCounts(data);
  const faults = Object.values(states).reduce((a, b) => a + b, 0);
  const monitors = (data.readiness ?? obd?.readiness ?? []).flatMap((unit) => unit.monitors);
  const readiness = { total: monitors.length, ready: monitors.filter((m) => m.ready).length };
  const checked = ecus.filter((row) => row.faults != null && !row.reading?.approximate).length;
  const checks = obd?.services.filter((row) => [3, 7, 10, 0x18, 0x19].includes(row.service));
  return {
    mileage, starts, meterConflict, negatives, trip: average(reported, trips && meters.get(trips.key), trips?.starts ?? undefined, counters),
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
