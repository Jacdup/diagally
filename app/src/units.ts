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
  Pa: ["psi", (v) => v * 0.0001450377],
  "N\u00b7m": ["lb-ft", (v) => v * 0.73756215],
  "kg/h": ["lb/h", (v) => v / 0.45359237],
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

/** Engine runtime includes idle time. Never use the app clock for trip statistics. */
export function summary(day: Day, units: Units) {
  const km = day.distance_tenths_km == null ? null : day.distance_tenths_km / 10;
  const seconds = day.engine_s;
  return {
    distance: km == null ? null : convert(km, "km", units),
    average: km != null && seconds != null && seconds > 0
      ? convert(km * 3600 / seconds, "km/h", units) : null,
  };
}
