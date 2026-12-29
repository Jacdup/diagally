import type { Fault, InspectionCounters } from "./api";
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

/** A confirmed fault with a passing latest test is historical. Leave the
 * status unknown when a definition doesn't supply both pieces of evidence. */
export function faultState(fault: Fault) {
  function flag(name: string) {
    const value = Object.entries(fault).find(([key]) =>
      key.toLowerCase().replace(/^dtcstatus\./, "") === name)?.[1].trim();
    if (value && /^(?:0*1|yes|true|on)$/i.test(value)) return true;
    if (value && /^(?:0+|no|false|off)$/i.test(value)) return false;
  }
  const failed = flag("testfailed");
  if (failed) return "active";
  if (failed === false && flag("confirmeddtc")) return "previous";
}

export function inspectionSummary({ ecus, obd }: Diagnostics, counters?: InspectionCounters) {
  const history = ecus.flatMap(({ reading }) =>
    reading?.inspection && !reading.approximate ? [reading.inspection] : []);
  const reported = history.map((row) => row.average_km).find(distance);
  const mileage = [counters?.odometer_km, ...history.map((row) => row.odometer_km)].find(distance);
  const starts = [counters?.starts, ...history.map((row) => row.starts)].find(count);
  const deployed = history.some((row) => row.deployed === true)
    || ecus.some(({ faults, reading }) => !reading?.approximate && faults?.some((fault) =>
      Object.values(fault).some((value) => deployment.test(value.trim()))));
  const faults = (obd?.codes.length ?? 0) + (obd?.kwp_codes.length ?? 0)
    + ecus.reduce((total, row) => total + (row.faults?.length ?? 0), 0);
  const checks = obd?.services.filter((row) => [3, 7, 10, 0x18, 0x19].includes(row.service));
  return {
    mileage, starts, trip: average(reported, mileage, starts, counters),
    deployed: deployed ? true : history.some((row) => row.deployed === false) ? false : undefined,
    faults,
    incomplete: !ecus.length || ecus.some((row) => !row.faults || row.reading?.approximate)
      || !checks?.some((row) => row.status === "Available")
      || checks.some((row) => row.status === "Failed" || row.status === "Malformed"),
  };
}
