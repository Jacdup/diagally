// The commands of src-tauri/src/main.rs, and the shapes they return.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Settings = { adapter: string; database: string; vehicle: string };
export type Port = { name: string; kind: "usb" | "bluetooth" | "other"; description: string };
export type Ident = {
  diagnostic_version: string;
  supplier_code: string;
  soft_version: string;
  version: string;
};
/** A definition in the database, to choose an ECU from. */
export type Definition = {
  href: string;
  name: string;
  group: string;
  address: string;
  bus: Card["bus"];
  /** Fitted to the vehicle chosen for scanning. */
  fitted: boolean;
  ident: Ident | null;
};
export type Card = {
  address: string;
  /** Some addresses answer on both buses. */
  bus: "CAN" | "KWP2000";
  name: string;
  group: string;
  /** "tested": the ECU answers every read of a definition found by testing. */
  /** "chosen": picked by the user from the database's definitions. */
  matched: "exact" | "tested" | "chosen" | "closest" | "unknown";
  /** For a definition found by testing: reads answered, and its reads. */
  reads: [number, number] | null;
  ident: Ident;
};
export type Connected = { adapter: string; vehicles: [string, string][]; vehicle: string };
export type Rect = { left: number; top: number; width: number; height: number };
export type Font = { name: string; size: number; bold: boolean; italic: boolean };
export type Label = { text: string; alignment: string; rect: Rect; font: Font };
export type Field = { data: string; request: string; width: number; rect: Rect; font: Font };
export type Button = {
  text: string;
  rect: Rect;
  font: Font;
  messages: string[];
  send: { request: string; delay: string }[];
};
export type Screen = {
  width: number;
  height: number;
  labels: Label[];
  displays: Field[];
  inputs: Field[];
  buttons: Button[];
};
export type Layout = { categories: Record<string, string[]>; screens: Record<string, Screen> };
export type EcuView = {
  card: Card;
  protocol: string;
  layout: Layout | null;
  units: Record<string, string>;
  choices: Record<string, string[]>;
};
/** Values of one request's outputs by data name, or why there are none. */
export type RequestValues = { values: Record<string, string | null>; problem: string | null };
export type Fault = Record<string, string>;
export type Progress = {
  done: number;
  total: number;
  unit: "addresses" | "definitions" | "commands";
  ecu: Card | null;
};

export const api = {
  settings: () => invoke<Settings>("settings"),
  logFolder: () => invoke<string>("log_folder"),
  adapters: () => invoke<Port[]>("adapters"),
  connect: (adapter: string, database: string) =>
    invoke<Connected>("connect", { adapter, database }),
  disconnect: () => invoke<void>("disconnect"),
  scan: (vehicle: string) => invoke<Card[]>("scan", { vehicle }),
  onScanProgress: (handle: (progress: Progress) => void): Promise<UnlistenFn> =>
    listen<Progress>("scan-progress", (event) => handle(event.payload)),
  /** Reports progress like a scan. Cancelled, it returns what it found so far. */
  findClosest: () => invoke<Card[]>("find_closest"),
  /** Names of the saved cars. */
  cars: () => invoke<string[]>("cars"),
  /** Saves the last scan's ECUs as `name`; returns the saved cars' names. */
  saveCar: (name: string) => invoke<string[]>("save_car", { name }),
  loadCar: (name: string) => invoke<{ vehicle: string; cards: Card[] }>("load_car", { name }),
  cancelSearch: () => invoke<void>("cancel_search"),
  openEcu: (card: Card) => invoke<EcuView>("open_ecu", { address: card.address, bus: card.bus }),
  /**
   * The definitions a scanned ECU could be, likeliest first; else the vehicle's,
   * or with `every` the whole database's, the vehicle's first.
   */
  definitions: (card: Card | null, every = false) =>
    invoke<Definition[]>("definitions", { address: card?.address ?? null, bus: card?.bus ?? null, every }),
  /** Opens a definition on its ECU; returns it and the cards, with the ECU's own. */
  chooseDefinition: (href: string) => invoke<{ ecu: EcuView; cards: Card[] }>("choose_definition", { href }),
  openScreen: (screen: string) => invoke<void>("open_screen", { screen }),
  readScreen: (screen: string) =>
    invoke<Record<string, RequestValues>>("read_screen", { screen }),
  pressButton: (screen: string, button: number, inputs: Record<string, string>) =>
    invoke<Record<string, RequestValues>>("press_button", { screen, button, inputs }),
  readFaults: () => invoke<Fault[]>("read_faults"),
  clearFaults: () => invoke<void>("clear_faults"),
  testerPresent: () => invoke<void>("tester_present"),
  setExpert: (on: boolean) => invoke<void>("set_expert", { on }),
};
