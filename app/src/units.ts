// Measures in the user's units: metric, as cars report them, or imperial.
import type { Day } from "./api";

/** Imperial is mph, miles, °F, psi, lb/min and US gallons. */
export type Units = "metric" | "imperial";

const MILE_KM = 1.609344;
const GALLON_L = 3.785411784;

/** Each metric unit's imperial counterpart, and the conversion to it. */
const imperial: Record<string, [string, (value: number) => number]> = {
  "km/h": ["mph", (v) => v / MILE_KM],
  km: ["mi", (v) => v / MILE_KM],
  "°C": ["°F", (v) => (v * 9) / 5 + 32],
  kPa: ["psi", (v) => v * 0.1450377],
  "g/s": ["lb/min", (v) => (v * 60) / 453.59237],
  "L/h": ["gal/h", (v) => v / GALLON_L],
  L: ["gal", (v) => v / GALLON_L],
};

/** `value`, in metric `unit`, in `units`. Units both share, such as % and rpm, stay. */
export function convert(value: number, unit: string, units: Units): [number, string] {
  const to = units === "imperial" ? imperial[unit] : undefined;
  return to ? [to[1](value), to[0]] : [value, unit];
}

/** A day's driving in `units`: each measure as [value, unit], null where it can't be told. */
export function summary(day: Day, units: Units) {
  const hours = day.driving_s / 3600;
  return {
    distance: convert(day.distance_km, "km", units),
    average: hours ? convert(day.distance_km / hours, "km/h", units) : null,
    top: convert(day.max_speed_kmh, "km/h", units),
    fuel: day.fuel_l === null ? null : convert(day.fuel_l, "L", units),
    economy: economy(day, units),
  };
}

/** L/100 km, or miles per US gallon; null without fuel or distance to compare. */
function economy(day: Day, units: Units): [number, string] | null {
  if (!day.fuel_l || !day.distance_km) return null;
  if (units === "metric") return [(day.fuel_l / day.distance_km) * 100, "L/100 km"];
  return [day.distance_km / MILE_KM / (day.fuel_l / GALLON_L), "mpg"];
}
