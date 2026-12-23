import type { Card, Ident } from "./api";

type Detail = Record<string, unknown>;
type Data = Detail & {
  unit?: string; description?: string; comment?: string; step?: number; offset?: number; divideby?: number;
  format?: string; scaled?: boolean; signed?: boolean; byte?: boolean; binary?: boolean; bytesascii?: boolean;
};
type Request = Detail & {
  name: string; minbytes?: number; manualsend?: boolean; deny_sds?: string[];
  sendbyte_dataitems?: Record<string, Detail & { ref?: boolean }>;
  receivebyte_dataitems?: Record<string, Detail & { ref?: boolean }>;
};
type Device = Detail & { name: string; dtctype?: number; devicedata?: Record<string, string> };
export type Rect = { top: number; left: number; width: number; height: number };
type Display = { text: string; rect: Rect };
export type Design = {
  width: number; height: number; displays?: Display[]; inputs?: Display[]; buttons?: Display[];
  labels?: { text: string; bbox: Rect }[];
};

export function objects(screen: Design) {
  const items: { kind: "labels" | "displays" | "inputs" | "buttons"; text: string; rect: Rect }[] = [];
  for (const kind of ["labels", "displays", "inputs", "buttons"] as const) {
    for (const item of screen[kind] ?? []) {
      const rect = "bbox" in item ? item.bbox : item.rect;
      if (rect) items.push({ kind, text: item.text, rect });
    }
  }
  return items;
}

export function position(screen: Design, rect: Rect, edit: Partial<Rect>) {
  if (!Object.values(edit).every(Number.isFinite)) return;
  const { left, top, width, height } = { ...rect, ...edit };
  const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(max, Math.round(value)));
  rect.width = clamp(width, 1, screen.width);
  rect.height = clamp(height, 1, screen.height);
  rect.left = clamp(left, 0, screen.width - rect.width);
  rect.top = clamp(top, 0, screen.height - rect.height);
}

export type Document = {
  entry: { ecuname: string; group: string; address: string; protocol: Card["bus"]; projects: string[]; autoidents: Ident[] };
  definition: {
    ecuname: string;
    obd: { funcaddr: string; funcname: string; protocol: Card["bus"]; send_id?: string; recv_id?: string; kw1?: string; kw2?: string };
    requests: Request[];
    data: Record<string, Data>;
    devices: Device[];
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
  const record = (value: unknown) => !!value && typeof value === "object" && !Array.isArray(value);
  if (!record(obd) || !record(data) || !Object.values(data).every(record) ||
      !Array.isArray(requests) || !Array.isArray(doc.definition.devices) ||
      ![...requests, ...doc.definition.devices].every(item => typeof item?.name === "string") ||
      !Array.isArray(doc.entry.autoidents) || !Array.isArray(doc.entry.projects)) throw Error();
  if (doc.layout != null) {
    if (!record(doc.layout.screens) || !record(doc.layout.categories) ||
        !Object.values(doc.layout.categories).every(Array.isArray)) throw Error();
    for (const screen of Object.values(doc.layout.screens)) {
      if (!record(screen)) throw Error();
      for (const kind of ["displays", "inputs", "buttons", "labels"] as const) {
        const items = screen[kind] ?? [];
        if (!Array.isArray(items) || !items.every(record)) throw Error();
      }
    }
  }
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
  target.width = Math.max(target.width ?? 0, (x + 300) * 8);
  target.height = Math.max(target.height ?? 0, (y + 30) * 8);
  const field = { text: label, request: label, width: 1400, font: {size: 9},
    rect: { top: y * 8, left: x * 8, width: 2400, height: 240 } };
  target.displays ??= [];
  target.displays.push(field);
}
