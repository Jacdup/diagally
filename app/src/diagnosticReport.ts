import type { api, Card, Fault, ObdFaults, Readiness, VehicleInformation } from "./api";

export function reportVin(information: VehicleInformation) {
  const readings = [
    ...information.obd.flatMap(({ ecu, vin }) => vin ? [{ ecu, bus: "CAN", vin }] : []),
    ...information.uds.flatMap(({ ecu, bus, vin }) => vin ? [{ ecu, bus, vin }] : []),
    ...(information.gateway_vin ? [{ ecu: null, bus: null, vin: information.gateway_vin }] : []),
  ];
  const vin = readings[0]?.vin ?? null;
  const conflicts = readings.some((row) => row.vin !== vin);
  return { value: conflicts ? null : vin, conflicts: conflicts ? readings : [] };
}

/** The worker starts reads for up to three seconds. Give its last reply a
 * short grace period so an unresponsive adapter can't hold the preview open. */
export async function identifyForReport(read: () => Promise<VehicleInformation>, waitMs = 4000) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const cutoff = new Promise<undefined>((resolve) => { timer = setTimeout(resolve, waitMs); });
    return await Promise.race([read(), cutoff]);
  } catch {
    return undefined;
  } finally {
    clearTimeout(timer);
  }
}

type Reader = Pick<typeof api, "obdFaults" | "obdReadiness" | "readEcuFaults">;
type EcuResult = { card: Card; faults?: Fault[] };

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
export async function collect(reader: Reader, cards: Card[], progress: (card: Card) => void) {
  const data: Diagnostics = { ecus: [] };
  try {
    data.obd = await reader.obdFaults();
    data.readiness = data.obd.readiness;
  } catch {
    try {
      data.readiness = await reader.obdReadiness();
    } catch {
      // Readiness is unavailable when both requests fail.
    }
  }

  for (const card of cards) {
    const row: EcuResult = { card };
    data.ecus.push(row);
    if (card.matched === "unknown") continue;
    progress(card);
    try {
      row.faults = await reader.readEcuFaults(card.address, card.bus);
    } catch {
      // Leave the faults unavailable for this unit and continue with the next.
    }
  }
  return data;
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
