import type { ObdReading } from "./api";

export type Live = { reading: ObdReading | null; last: number | null; error: string };

export function sample(reading: ObdReading, now: number): Live {
  return { reading, last: now, error: "" };
}

export function interrupted(previous: Live, error: unknown): Live {
  return { reading: null, last: previous.last, error: String(error) };
}

// Match the maximum interval accepted for dashboard history.
export function visibleSample(live: Live, now: number): Live {
  return live.reading && live.last !== null && now - live.last >= 5000
    ? interrupted(live, "")
    : live;
}
