import type { Card, EcuReading, Fault, ObdFaults, Readiness } from "./api";
import type { Snapshot } from "./overview";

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
  private time?: Date;
  private revision = 0;

  reset(card?: Card) {
    this.revision++;
    this.time = undefined;
    this.report = undefined;
    this.readiness = undefined;
    if (card) this.readings.delete(card);
    else this.readings = new WeakMap();
  }

  /** A single view of the current inventory. An old promise can settle after
   * a disconnect or a newer read has replaced it. */
  async snapshot(cards: Card[]): Promise<Snapshot> {
    const revision = this.revision;
    const [obd, readiness, ecus] = await Promise.all([
      this.report?.catch(() => undefined),
      this.readiness?.catch(() => undefined),
      Promise.all(cards.map(async (card) => ({
        card, faults: (await this.readings.get(card)?.catch(() => undefined))?.faults,
      }))),
    ]);
    if (revision !== this.revision) return { ecus: [] };
    return { time: this.time, obd, readiness, ecus };
  }

  private started() {
    this.revision++;
    this.time = new Date();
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
    this.started();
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
    this.started();
    const request = read();
    this.readings.set(card, request);
    request.catch(() => {
      if (this.readings.get(card) === request) this.readings.delete(card);
    });
    return request;
  }
}
