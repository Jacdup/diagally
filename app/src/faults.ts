import type { Card, EcuReading, Fault, ObdFaults, Readiness, VehicleInformation } from "./api";
import type { Diagnostics } from "./diagnosticReport";
import type { Snapshot } from "./overview";

/** What a fault is named by: the field naming the faulty part, which ECU files call differently, else its first. */
export function title(fault: Fault): string {
  const key = Object.keys(fault).find((k) => /DeviceIdentifier|FirstDTC|^DTC$/i.test(k));
  return key ? fault[key] : (Object.values(fault)[0] ?? "");
}

function recent(time: Date) {
  const age = Date.now() - time.getTime();
  return age >= 0 && age < 5 * 60_000;
}

// Cards are replaced on each scan, even when the new car has the same addresses.
export class FaultScans {
  private completed?: { data: Diagnostics; identification?: VehicleInformation; time: Date };
  private report?: Promise<ObdFaults>;
  private readiness?: Promise<Readiness[]>;
  private readings = new WeakMap<Card, Promise<EcuReading>>();
  private times = new WeakMap<Promise<unknown>, Date>();
  private attempted = false;
  private revision = 0;

  reset(card?: Card) {
    this.completed = undefined;
    this.revision++;
    this.attempted = false;
    this.report = undefined;
    this.readiness = undefined;
    if (card) this.readings.delete(card);
    else this.readings = new WeakMap();
  }

  /** Keep the whole pass, including units that did not answer. Exporting it
   * must not retry those units or change the scan time. */
  completedScan(data: Diagnostics, identification?: VehicleInformation, time = new Date()) {
    const scan = { data, identification, time };
    if (data.obd || data.readiness?.length || data.ecus.some(row => row.faults)) this.completed = scan;
    return scan;
  }

  recentScan(cards: Card[]) {
    const scan = this.completed;
    if (scan && recent(scan.time) && cards.length === scan.data.ecus.length
      && cards.every((card, i) => card === scan.data.ecus[i].card)) return scan;
  }

  /** A single Diagnostics tab may already have read part of the report. */
  recentReading<T>(request: Promise<T> | undefined) {
    const time = request && this.times.get(request);
    if (time && recent(time)) return { request, time };
  }

  recentEcu(card: Card) {
    return this.recentReading(this.readings.get(card));
  }

  /** A single view of the current inventory. An old promise can settle after
   * a disconnect or a newer read has replaced it. */
  async snapshot(cards: Card[]): Promise<Snapshot> {
    const revision = this.revision;
    const [obd, readiness, ecus] = await Promise.all([
      this.report?.catch(() => undefined),
      this.readiness?.catch(() => undefined),
      Promise.all(cards.map(async (card) => {
        const request = this.readings.get(card);
        const reading = await request?.catch(() => undefined);
        return { card, faults: reading?.faults, complete: reading?.complete, time: request && this.times.get(request) };
      })),
    ]);
    if (revision !== this.revision) return { ecus: [] };
    return {
      attempted: this.attempted, obd, readiness, ecus,
      time: this.report && this.times.get(this.report),
      readinessTime: this.readiness && this.times.get(this.readiness),
    };
  }

  // A timestamp belongs to the reply it accompanies. Refreshing one panel
  // must not update the age of results from other panels.
  private track<T>(request: Promise<T>, failed: () => void) {
    this.completed = undefined;
    this.revision++;
    this.attempted = true;
    request.then(() => this.times.set(request, new Date()), failed);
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
    this.track(request, () => {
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
    this.track(request, () => {
      if (this.readiness === request) this.readiness = undefined;
    });
    return request;
  }

  ecu(card: Card, read: () => Promise<EcuReading>, refresh = false) {
    const cached = this.readings.get(card);
    if (!refresh && cached) return cached;
    const request = read();
    this.readings.set(card, request);
    this.track(request, () => {
      if (this.readings.get(card) === request) this.readings.delete(card);
    });
    return request;
  }
}
