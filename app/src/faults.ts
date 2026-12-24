import type { Card, EcuReading, Fault, ObdFaults, Readiness } from "./api";

/** What a fault is named by: the field naming the faulty part, which ECU files call differently, else its first. */
export function title(fault: Fault): string {
  const key = Object.keys(fault).find((k) => /DeviceIdentifier|FirstDTC|^DTC$/i.test(k));
  return key ? fault[key] : (Object.values(fault)[0] ?? "");
}

// Cards are replaced on each scan, even when the new car has the same addresses.
export class FaultScans {
  private report?: Promise<ObdFaults>;
  private readiness?: Promise<Readiness[]>;
  private readings = new WeakMap<Card, Promise<EcuReading>>();

  reset(card?: Card) {
    this.report = undefined;
    this.readiness = undefined;
    if (card) this.readings.delete(card);
    else this.readings = new WeakMap();
  }

  /** Opening the tab can reuse a scan, but must never initiate one. */
  get cachedObd() {
    return this.report;
  }

  scanObd(read: () => Promise<ObdFaults>) {
    const request = read();
    this.report = request;
    // A fault scan includes the same self-tests as a standalone Readiness scan.
    this.scanReadiness(() => request.then((report) => report.readiness));
    request.catch(() => {
      if (this.report === request) this.report = undefined;
    });
    return request;
  }

  get cachedReadiness() {
    return this.readiness;
  }

  scanReadiness(read: () => Promise<Readiness[]>) {
    const request = read();
    this.readiness = request;
    request.catch(() => {
      if (this.readiness === request) this.readiness = undefined;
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
