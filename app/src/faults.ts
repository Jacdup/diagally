import type { Card, EcuReading, Fault, ObdFaults } from "./api";

/** What a fault is named by: the field naming the faulty part, which ECU files call differently, else its first. */
export function title(fault: Fault): string {
  const key = Object.keys(fault).find((k) => /DeviceIdentifier|FirstDTC|^DTC$/i.test(k));
  return key ? fault[key] : (Object.values(fault)[0] ?? "");
}

// Cards are replaced on each scan, even when the new car has the same addresses.
export class FaultScans {
  private report?: Promise<ObdFaults>;
  private readings = new WeakMap<Card, Promise<EcuReading>>();

  reset(card?: Card) {
    this.report = undefined;
    if (card) this.readings.delete(card);
    else this.readings = new WeakMap();
  }

  obd(read: () => Promise<ObdFaults>, refresh = false) {
    if (!refresh && this.report) return this.report;
    const request = read();
    this.report = request;
    request.catch(() => {
      if (this.report === request) this.report = undefined;
    });
    return request;
  }

  ecu(card: Card, read: () => Promise<EcuReading>, refresh = false) {
    const cached = this.readings.get(card);
    if (!refresh && cached) return cached;
    const request = read();
    this.readings.set(card, request);
    request.catch(() => {
      if (this.readings.get(card) === request) this.readings.delete(card);
    });
    return request;
  }
}
