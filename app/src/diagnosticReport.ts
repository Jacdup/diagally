import type { api, Card, EcuReading, Fault, ObdFaults, Reading, Readiness, VehicleInformation } from "./api";
import type { FaultScans } from "./faults";

export function reportVersion(description: string) {
  return /^(.+-\d+)-g[0-9a-f]+$/.exec(description)?.[1];
}

export function reportVins(information: VehicleInformation, ecus: EcuResult[] = []) {
  // Standard emissions replies use a CAN request ID, scanned units a diagnostic address.
  const address = (id: string) => ecus.find((row) => !row.reading?.approximate && row.card.bus === "CAN"
    && row.reading?.inspection?.can_id === id)?.card.address ?? id;
  const readings = [
    ...information.obd.flatMap(({ ecu, vin }) => vin ? [{ ecu: address(ecu), bus: "CAN", vin }] : []),
    ...information.uds.flatMap(({ ecu, bus, vin }) => vin ? [{ ecu: bus === "CAN" ? address(ecu) : ecu, bus, vin }] : []),
    ...(information.gateway_vin ? [{ ecu: null, bus: null, vin: information.gateway_vin }] : []),
    ...ecus.flatMap(({ card, reading }) => reading?.vin && !reading.approximate
      ? [{ ecu: card.address, bus: card.bus, vin: reading.vin }] : []),
  ];
  return readings.filter((row, index) => readings.findIndex((other) =>
    other.ecu === row.ecu && other.bus === row.bus && other.vin === row.vin) === index);
}

export function reportVin(information: VehicleInformation, ecus: EcuResult[] = []) {
  const readings = reportVins(information, ecus);
  const vin = readings[0]?.vin ?? null;
  const conflicts = readings.some((row) => row.vin !== vin);
  // Only value can identify a returning car or key its saved history.
  if (information.provisional && !conflicts && vin) return { value: null, provisional: vin, conflicts: [] };
  return { value: conflicts ? null : vin, conflicts: conflicts ? readings : [] };
}

/** The worker starts reads for up to three seconds. Give its last reply a
 * short grace period so an unresponsive adapter can't hold the preview open. */
export async function identifyForReport(read: typeof api.vehicleInformation, waitMs = 4000) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let latest: VehicleInformation | undefined;
  try {
    const cutoff = new Promise<VehicleInformation | undefined>((resolve) => {
      timer = setTimeout(() => resolve(latest && { ...latest, provisional: true }), waitMs);
    });
    return await Promise.race([read(info => { latest = info ?? undefined; }), cutoff]);
  } catch {
    return undefined;
  } finally {
    clearTimeout(timer);
  }
}

type Reader = Pick<typeof api, "obdFaults" | "obdReadiness"> & {
  readEcuFaults: (card: Card) => Promise<EcuReading | Reading>;
};
type EcuResult = { card: Card; faults?: Fault[]; complete?: boolean; historyKey?: string; reading?: Reading };

export type Diagnostics = {
  obd?: ObdFaults;
  readiness?: Readiness[];
  ecus: EcuResult[];
};

type Identification = {
  name: string;
  obd?: VehicleInformation["obd"][number];
  uds?: VehicleInformation["uds"][number];
};

/** Group results from the same control unit and give unnamed units a report label. */
export function reportUnits(
  information: VehicleInformation,
  data: Diagnostics,
  unnamed: (number: number) => string,
) {
  const units = new Map<string, Identification>();
  const get = (bus: string, address: string) => {
    const key = `${bus}:${address}`;
    let unit = units.get(key);
    if (!unit) {
      const name = data.ecus.find(({ card }) => card.bus === bus && card.address === address)?.card.name;
      unit = { name: name || unnamed(units.size + 1) };
      units.set(key, unit);
    }
    return unit;
  };
  for (const row of information.obd) {
    const unit = get("CAN", row.ecu);
    unit.obd = row;
    if (row.ecu_name) unit.name = row.ecu_name;
  }
  for (const row of information.uds) get(row.bus, row.ecu).uds = row;
  for (const row of data.obd?.codes ?? []) get("CAN", row.ecu);
  for (const row of data.obd?.kwp_codes ?? []) get("CAN", row.ecu);
  for (const row of data.readiness ?? []) get("CAN", row.ecu);
  return {
    name: (ecu: string, bus = "CAN") => get(bus, ecu).name,
    identification: [...units.values()].filter(({ obd, uds }) =>
      obd?.ecu_name || obd?.calibration_ids.length || obd?.calibration_verification_numbers.length || uds),
  };
}

/** Read sequentially on the one adapter. A failed section must never look clear. */
export async function collect(reader: Reader, cards: Card[],
  progress: (card: Card, index: number, total: number) => void, signal?: AbortSignal) {
  const data: Diagnostics = { ecus: [] };
  signal?.throwIfAborted();
  try {
    data.obd = await reader.obdFaults();
    data.readiness = data.obd.readiness;
  } catch {
    signal?.throwIfAborted();
    try {
      data.readiness = await reader.obdReadiness();
    } catch {
      // Readiness is unavailable when both requests fail.
    }
  }

  const total = cards.filter(card => card.matched !== "unknown").length;
  let index = 0;
  for (const card of cards) {
    signal?.throwIfAborted();
    const row: EcuResult = { card };
    data.ecus.push(row);
    if (card.matched === "unknown") continue;
    progress(card, ++index, total);
    try {
      const reading = await reader.readEcuFaults(card);
      row.faults = reading.faults ?? undefined;
      if ("inspection" in reading) row.reading = reading;
      else {
        row.complete = reading.complete;
        row.historyKey = reading.history_key ?? undefined;
      }
    } catch {
      // Leave the faults unavailable for this unit and continue with the next.
    }
  }
  signal?.throwIfAborted();
  return data;
}

/** Use only this connection's readings. A mixed report expires with its oldest
 * reused reading, so repeatedly opening the preview cannot prolong its life. */
export async function generalReport(
  scans: FaultScans, reader: Pick<typeof api, "obdFaults" | "obdReadiness" | "readEcuFaults" | "vehicleInformation">,
  cards: Card[], progress: Parameters<typeof collect>[2], identifying: () => void, signal: AbortSignal,
) {
  signal.throwIfAborted();
  const scan = scans.recentScan(cards);
  if (scan) return scan;

  let oldest: Date | undefined;
  function reuse<T>(cached: { request: Promise<T>; time: Date } | undefined, read: () => Promise<T>) {
    if (!cached) return read();
    if (!oldest || cached.time < oldest) oldest = cached.time;
    return cached.request;
  }
  const standard = scans.recentReading(scans.cachedObd);
  const readiness = standard && scans.recentReading(scans.cachedReadiness);
  const data = await collect({
    obdFaults: () => reuse(standard, () => scans.scanObd(reader.obdFaults)),
    obdReadiness: () => scans.scanReadiness(reader.obdReadiness),
    readEcuFaults: card => reuse(scans.recentEcu(card), () => scans.ecu(card, () => reader.readEcuFaults(card), true)),
  }, cards, progress, signal);
  // A separate Readiness refresh supersedes the monitors in the original reply.
  if (standard) data.readiness = await readiness?.request;
  identifying();
  const identification = await identifyForReport(reader.vehicleInformation);
  signal.throwIfAborted();
  return scans.completedScan(data, identification, oldest);
}

/** The body is the preview's serialized DOM, with all data escaped by Svelte. */
export function documentHtml(title: string, language: string, css: string, body: string) {
  const safe = title.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
  return `<!doctype html>
<html lang="${language}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${safe}</title><style>${css}</style></head>
<body>${body}</body></html>`;
}
