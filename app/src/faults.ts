import type { Fault } from "./api";

/** What a fault is named by: the field naming the faulty part, which ECU files call differently, else its first. */
export function title(fault: Fault): string {
  const key = Object.keys(fault).find((k) => /DeviceIdentifier|FirstDTC|^DTC$/i.test(k));
  return key ? fault[key] : (Object.values(fault)[0] ?? "");
}
