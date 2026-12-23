import type { Card, Ident } from "./api";

type Detail = Record<string, unknown>;
type Display = { text: string; rect: { top: number; left: number; width: number; height: number } };
type Design = { width: number; height: number; displays?: Display[] };
export type Document = {
  entry: { ecuname: string; group: string; address: string; protocol: Card["bus"]; projects: string[]; autoidents: Ident[] };
  definition: {
    ecuname: string;
    obd: { funcaddr: string; funcname: string; protocol: Card["bus"]; send_id?: string; recv_id?: string };
    requests: (Detail & { name: string })[];
    data: Record<string, Detail>;
    devices: Detail[];
  };
  layout: { screens: Record<string, Design>; categories: Record<string, string[]> } | null;
};

export function blank(): Document {
  return {
    entry: { ecuname: "", group: "", address: "", protocol: "CAN", autoidents: [], projects: [] },
    definition: { ecuname: "", obd: { funcaddr: "", funcname: "", protocol: "CAN", send_id: "", recv_id: "" },
      data: {}, requests: [], devices: [] },
    layout: null,
  };
}

export function parseDocument(text: string): Document {
  const doc: Document = JSON.parse(text);
  const { ecuname, obd, data, requests } = doc.definition;
  if (!obd || !data || !Array.isArray(requests) || !Array.isArray(doc.entry.autoidents) ||
      !Array.isArray(doc.entry.projects) || (doc.layout && (!doc.layout.screens || !doc.layout.categories))) throw Error();
  Object.assign(doc.entry, { ecuname, group: obd.funcname ?? "", address: obd.funcaddr, protocol: obd.protocol });
  return doc;
}

/** Create only read templates. Coordinates in DDT layouts use eighths of a pixel. */
export function addReading(doc: Document, label: string, request: string, first: number, bits: number,
  unit: string, screen: string, x: number, y: number) {
  const { data, requests } = doc.definition;
  const hex = request.replaceAll(" ", "").toUpperCase();
  if (!label.trim() || label in data || !screen.trim() || screen in Object.prototype ||
      !/^(21[0-9A-F]{2}|22[0-9A-F]{4})$/.test(hex) || !Number.isInteger(first) || first <= hex.length / 2 ||
      first > 4095 || ![8,16,24,32].includes(bits) || ![x,y].every((n) => Number.isInteger(n) && n >= 0 && n <= 4000) ||
      requests.some((r) => r.name === label)) throw Error();
  data[label] = { bitscount: bits, bytescount: bits / 8, scaled: true, unit };
  requests.push({ name: label, sentbytes: hex, receivebyte_dataitems: { [label]: { firstbyte: first } } });
  doc.layout ??= { screens: {}, categories: {} };
  const layout = doc.layout;
  if (!layout.screens[screen]) {
    layout.screens[screen] = { width: 4800, height: 3200, displays: [] };
    layout.categories.Custom ??= [];
    layout.categories.Custom.push(screen);
  }
  const target = layout.screens[screen];
  target.width = Math.max(target.width, (x + 300) * 8);
  target.height = Math.max(target.height, (y + 30) * 8);
  const field = { text: label, request: label, width: 1400, font: {size: 9},
    rect: { top: y * 8, left: x * 8, width: 2400, height: 240 } };
  target.displays ??= [];
  target.displays.push(field);
}
