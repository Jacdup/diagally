import type { ObdReading } from "./api";

export type Live = { reading: ObdReading | null; last: number | null; error: string };

export function sample(reading: ObdReading, now: number): Live {
  return { reading, last: now, error: "" };
}

export function interrupted(previous: Live, error: unknown): Live {
  return { reading: null, last: previous.last, error: String(error) };
}
