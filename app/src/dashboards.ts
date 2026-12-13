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
