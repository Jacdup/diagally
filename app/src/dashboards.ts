// The gauges Dashboards shows, as the user chose them.

/** Shown at first: speed, engine speed, coolant, fuel level, intake air and battery. */
export const defaultGauges: readonly number[] = [0x0d, 0x0c, 0x05, 0x2f, 0x0f, 0x42];

/** The gauges saved as `text` (JSON), or the defaults where there is none or it is garbled. */
export function savedGauges(text: string | null): readonly number[] {
  try {
    const saved: unknown = JSON.parse(text ?? "null");
    const pid = (id: unknown) => Number.isInteger(id) && (id as number) >= 0 && (id as number) <= 0xff;
    if (Array.isArray(saved) && saved.every(pid)) return saved;
  } catch {
    // Garbled: the defaults, rather than a screen that won't open.
  }
  return defaultGauges;
}

/** Keep the saved order, including when a profile supplies only a few gauges. */
export function availableGauges<T extends { id: number }>(chosen: readonly number[], supported: readonly T[]) {
  return chosen.flatMap((id) => supported.filter((pid) => pid.id === id));
}

export type DisplayStyle = "instruments" | "digital";

export function savedStyle(value: string | null): DisplayStyle {
  return value === "digital" ? value : "instruments";
}

export function dialScale(id: number, maximum: number) {
  const divisor = id === 0x0c ? 1000 : 1;
  const interval = id === 0x0c ? 1000 : 20;
  const steps = Math.ceil(maximum / interval);
  return { max: steps * interval, steps, divisor };
}

export type Sample = { time: number; values: Record<number, number> };
export const trendSeconds = 30;

/** Relative movement over time. Unit conversions are linear, so use the raw samples. */
export function trendPath(samples: Sample[], id: number): string {
  const values = samples.map((point) => point.values[id]).filter(Number.isFinite);
  if (!values.length) return "";
  const low = Math.min(...values);
  const range = Math.max(...values) - low;
  const end = samples[samples.length - 1].time;
  let previous: number | undefined;
  let path = "";
  for (const { time, values } of samples) {
    const value = values[id];
    if (!Number.isFinite(value)) {
      previous = undefined;
      continue;
    }
    const x = 300 * (1 - (end - time) / (trendSeconds * 1000));
    const y = range ? 44 - 40 * (value - low) / range : 24;
    const move = previous === undefined || time - previous >= 5000;
    path += (move ? "M" : "L") + x.toFixed(1) + " " + y.toFixed(1);
    previous = time;
  }
  return path;
}
