import type { api, Card, Fault, ObdFaults, Readiness } from "./api";

type Reader = Pick<typeof api, "obdFaults" | "obdReadiness" | "readEcuFaults">;
type EcuResult = { card: Card; faults?: Fault[]; problem?: string };

export type Diagnostics = {
  obd?: ObdFaults;
  obdProblem?: string;
  readiness?: Readiness[];
  readinessProblem?: string;
  ecus: EcuResult[];
};

/** Read sequentially on the one adapter. A failed section must never look clear. */
export async function collect(reader: Reader, cards: Card[], progress: (card: Card) => void) {
  const data: Diagnostics = { ecus: [] };
  try {
    data.obd = await reader.obdFaults();
    data.readiness = data.obd.readiness;
  } catch (error) {
    data.obdProblem = String(error);
    try {
      data.readiness = await reader.obdReadiness();
    } catch (error) {
      data.readinessProblem = String(error);
    }
  }

  for (const card of cards) {
    const row: EcuResult = { card };
    data.ecus.push(row);
    if (card.matched === "unknown") continue;
    progress(card);
    try {
      row.faults = await reader.readEcuFaults(card.address, card.bus);
    } catch (error) {
      row.problem = String(error);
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
