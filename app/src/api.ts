import { operations } from "./operations";
// The commands of src-tauri/src/main.rs, and the shapes they return.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Profile = {
  kind: keyof typeof import("./connection").presets;
  ethernet: boolean; tls: boolean; manual: boolean;
  speed: number; rts_cts: boolean; dsr_dtr: boolean;
  second: boolean; timeout_ms: number; prompt_ms: number; host_frames: boolean;
};
export type GatewayStatus = { node: number | null; sockets: [number, number] | null; power: number | null; max_bytes: number | null };
export type Activity = { exchanges: [string, string][] } & Record<"frames" | "buffer_full" | "unknown" | "no_data" | "timeouts" | "receive" | "can", number>;
export type Settings = { adapter: string; database: string; profiles: Record<string, Profile> };
export type Port = { name: string; kind: "usb" | "bluetooth" | "other"; description: string };
/** A car found on Ethernet: `address` is what `connect` takes. */
export type EthernetCar = { address: string; vin: string };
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
  /** Alternate logical address of a physical unit already counted. */
  alias: boolean;
  address: string;
  /** Some addresses answer on both CAN and K-line. "DoIP": on the car's Ethernet. */
  bus: "CAN" | "KWP2000" | "ISO8" | "DoIP";
  name: string;
  group: string;
  /** "tested": the ECU answers every read of a definition found by testing. */
  /** "chosen": picked by the user from the database's definitions. */
  matched: "exact" | "tested" | "chosen" | "closest" | "unknown";
  /** For a definition found by testing: reads answered, and its reads. */
  reads: [number, number] | null;
  ident: Ident;
  identification_rescan_required: boolean;
};
/** A database's vehicles as (project code, name). */
export type SavedCar = { name: string; make: string; model: string; scanned: boolean };
export type Vehicles = { vehicles: [string, string][] };
export type Rect = { left: number; top: number; width: number; height: number };
export type Font = { name: string; size: number; bold: boolean; italic: boolean };
type Paint = { color: string; font_color: string };
export type Label = Paint & { text: string; alignment: string; rect: Rect; font: Font };
export type Field = Paint & { data: string; request: string; width: number; rect: Rect; font: Font };
export type Button = {
  text: string;
  rect: Rect;
  font: Font;
  messages: string[];
  send: { request: string; delay: string }[];
};
export type Screen = {
  color: string;
  width: number;
  height: number;
  labels: Label[];
  displays: Field[];
  inputs: Field[];
  buttons: Button[];
};
export type Layout = { categories: Record<string, string[]>; screens: Record<string, Screen> };
export type EcuView = {
  second_line: boolean | null;
  descriptions: Record<string, string>;
  generation: number;
  card: Card;
  protocol: string;
  layout: Layout | null;
  units: Record<string, string>;
  choices: Record<string, string[]>;
};
/** Values of one request's outputs by data name, or why there are none. */
export type RequestValues = { values: Record<string, string | null>; problem: string | null };
export type Fault = Record<string, string>;
export type FaultList = { faults: Fault[]; complete: boolean };
export type EcuReading = FaultList & {
  history_key: string | null;
  confirmation: string | null;
};
export type Progress = {
  done: number;
  total: number;
  unit: "addresses" | "definitions" | "commands";
  ecu: Card | null;
};
/**
 * A system checked across ECUs, such as air conditioning (see docs/systems.md).
 * The app hands it back as received, so only what the UI shows is typed here.
 */
export type System = {
  name: string;
  inspection: boolean;
  instructions: string;
  ecus: { role: string; name: string }[];
  checks: { title: string; precondition: boolean; independent: boolean }[];
};
export type Systems = {
  systems: System[];
  /** Where the user's own systems go, one JSON file each. */
  folder: string;
  /** Those files that couldn't be used, and why. */
  problems: string[];
};
/** One of the car's ECUs taking part in a system. */
export type Taking = { generation: number;
  address: string;
  coverage_address: string;
  bus: Card["bus"];
  name: string;
  /** Its role's name; without one, it is read only for its VIN and faults. */
  role: string | null;
};
export type InspectionCounters = {
  odometer_km: number | null;
  odometers: Record<string, number>;
  engine_hours: { ecu: string; value: number } | null;
  warmups: number | null;
  voltage: number | null;
  regen_km: number | null;
  regen_minutes: number | null;
  traction_health: number | null;
  cell_spread_mv: number | null;
  since_programming_km: number | null;
  frames: {
    ecu: string;
    code: string;
    speed_kmh: number | null;
    coolant_c: number | null;
    rpm: number | null;
    load_percent: number | null;
  }[];
  ignition_cycles: { ecu: string; value: number } | null;
  distance_since_clear_km: number | null;
  trips_since_clear: number | null;
};
export type Measurement = {
  kind: keyof typeof import("./strings").s.inspection.measurements;
  cylinder: number | null;
  value: number;
  unit: string;
};
export type Inspection = {
  can_id: string | null;
  average_km: number | null;
  odometer_km: number | null;
  starts: number | null;
  total_starts: boolean;
  total_hours: boolean;
  negative_events: Partial<Record<"deployed" | "crash" | "pretensioner", string[]>>;
  deployed: boolean | null;
  crash: boolean | null;
  pretensioner: boolean | null;
  engine_hours: number | null;
  warmups: number | null;
  distance_since_clear_km: number | null;
  manufactured: string | null;
  programmed: string | null;
  condition: Measurement[];
  fault_history: Record<string, Measurement>[];
};
/** What was read from one ECU for a system; handed back for the next read. */
export type Reading = {
  ecu: string;
  faults: Fault[] | null;
  vin: string | null;
  inspection: Inspection | null;
  approximate: boolean;
  role: string | null;
  values: Record<string, string | null>;
  problems: string[];
};
export type Outcome = {
  state: "ok" | "fail" | "unavailable" | "waiting" | "not-reached";
  /** The values tested, e.g. "OH_ACCompRequest = Requested". */
  values: string[];
  ecus: string[];
};
export type Finding = { severity: number; ecu: string; text: string; action: string; kind: string };
export type Verdict = {
  level: "fault" | "ok" | "waiting" | "unknown";
  headline: string;
  explanation: string;
  action: string;
};
/** A system check's result: one outcome per check, in the system's order. */
export type Report = { checks: Outcome[]; verdict: Verdict; findings: Finding[]; notes: string[] };

/** A CAN message list in the database. */
export type MessageList = { href: string; name: string };
/** A frame of a message list: its CAN ID, and the values it carries. */
export type MessageFrame = { name: string; id: string; values: { name: string; unit: string }[] };

/** A plugin as the Utilities tab lists it. */
export type Plugin = { id: string; name: string; group: string };
export type PluginAction = {
  id: string;
  label: string;
  /** Writes to the ECU. */
  danger: boolean;
  enabled: boolean;
  /** Asked before running it. */
  confirm: string | null;
};
export type PluginField = {
  id: string;
  label: string;
  /** "text" is read only; a toggle's value is "true" or "false". */
  kind: "text" | "input" | "toggle";
  value: string;
  max: number | null;
  /** The action to run when the value changes. */
  on_change: string | null;
  /** A button beside the field. */
  action: PluginAction | null;
};
/** A plugin's window, as the plugin describes it. */
export type PluginView = {
  warning: string | null;
  hint: string | null;
  fields: PluginField[];
  actions: PluginAction[];
  status: { text: string; level: "ok" | "warning" | "bad" } | null;
  /** An action to repeat while the window is open, and the pause between, in ms. */
  poll: [string, number] | null;
};

/** A line of a running macro's output, or `clear` for its `cls`. */
export type MacroOutput = { clear: boolean; text: string };

/** An OBD value a gauge can show, in metric units: `min` to `max` is the gauge's range. */
export type Manufacturer = "Suzuki";
export type ManufacturerSelection = { manufacturer: Manufacturer; generation: number };

export type ObdPid = { id: number; unit: string; min: number; max: number };
export type TripPoint = [time: number, value: number, start: boolean];
export type Trip = { pids?: number[]; generation: number; vin: string | null; demo?: boolean; start?: boolean };
/** Values by PID and any problem saving a trip sample. */
export type ObdReading = { missing: number[]; demo: boolean; generation: number; values: Record<number, number>; problem: string | null };
/** Changes in the vehicle's counters across recordings on one day. */
export type Day = {
  unsaved?: boolean;
  readings?: Record<number, { unit: string; min: number; max: number; last: number }>;
  distance_tenths_km: number | null;
  engine_s: number | null;
};

/** A fault code an emissions ECU reports, as written, e.g. "P0420". */
export type ObdCode = {
  uds_status: number | null;
  test_failed: boolean | null;
  code: string;
  /** The ECU, by the ID it is asked on: "7E0" is the engine. */
  ecu: string;
  stored: boolean;
  /** Seen once: the next drive may confirm it. */
  pending: boolean;
  /** Kept until its test passes, whatever clears the others. */
  permanent: boolean;
};
export type ClearResult = {
  ecu: string;
  outcome: "Cleared" | "Refused" | "Unknown" | "NotAttempted";
  reason: string | null;
};
export type ObdFaults = {
  second_line: boolean;
  readiness: Readiness[];
  codes: ObdCode[];
  kwp_codes: { ecu: string; code: string; status: number }[];
  targets: string[];
  confirmation: string;
  services: {
    ecu: string;
    service: number;
    status: "Available" | "Unsupported" | "Silent" | "Malformed" | "Failed";
  }[];
};
export type Readiness = {
  second_line: boolean;
  protocols: ("Obd" | "Uds" | "Kwp2000")[];
  ecu: string;
  lamp: boolean | null;
  monitors: { name: string; ready: boolean }[];
};

export type VehicleInformation = {
  /** The preview deadline expired before the worker finished checking the vehicle. */
  provisional?: true;
  gateway_vin: string | null;
  obd: {
    ecu: string;
    vin: string | null;
    ecu_name: string | null;
    calibration_ids: string[];
    calibration_verification_numbers: string[];
  }[];
  uds: {
    ecu: string;
    bus: "CAN" | "DoIP";
    vin: string | null;
    software_version: string | null;
    supplier_software_number: string | null;
    supplier_software_version: string | null;
    supplier: string | null;
    hardware_number: string | null;
    uds_version: string | null;
  }[];
};

/** Today's date in the user's time zone, as the history files days: YYYY-MM-DD. */
const today = () => new Date().toLocaleDateString("sv");

type InventoryChange =
  | { kind: "DatabaseOpened" | "ProjectChanged" | "CarLoaded" }
  | { kind: "VehicleChanged" }
  | { kind: "CommunicationLost" }
  | { kind: "Reconnected"; identity: string }
  | { kind: "Disconnected" };

export const api = {
  /** The CRC some ECUs keep beside the VIN, low byte first. */
  vinCrc: (vin: string) => invoke<string>("vin_crc", { vin }),
  /** Runs a DDT2000 command macro; its output comes as `onMacroOutput`. */
  macroCatalog: (folder: string) => invoke<{ files: string[]; names: string[] }>("macro_catalog", { folder }),
  runMacro: (path: string, name?: string, trace = false) => invoke<void>("run_macro", { path, name, trace }),
  macroKey: (key: string) => invoke<void>("macro_key", { key }),
  stopMacro: () => invoke<void>("stop_macro"),
  onMacroOutput: (handle: (output: MacroOutput) => void): Promise<UnlistenFn> =>
    listen<MacroOutput>("macro-output", (event) => handle(event.payload)),
  /** The database's CAN message lists, the vehicle's first. */
  messageLists: () => invoke<MessageList[]>("message_lists"),
  messageFrames: (href: string) => invoke<MessageFrame[]>("message_frames", { href }),
  /** Listens for a frame until `stopSniffing`; its values come as `onSnifferValues`. */
  sniff: (href: string, frame: string) => invoke<void>("sniff", { href, frame }),
  stopSniffing: () => invoke<void>("stop_sniffing"),
  onSnifferValues: (handle: (values: Record<string, string>) => void): Promise<UnlistenFn> =>
    listen<Record<string, string>>("sniffer-values", (event) => handle(event.payload)),
  plugins: () => invoke<Plugin[]>("plugin_list"),
  /** Opens plugin `id` on its ECU; the view of its window. */
  pluginOpen: (id: string) => invoke<PluginView>("plugin_open", { id }),
  pluginAct: (id: string, action: string, fields: Record<string, string>) =>
    invoke<PluginView>("plugin_act", { id, action, fields }),
  pluginClose: (id: string) => invoke<void>("plugin_close", { id }),
  settings: () => invoke<Settings>("settings"),
  logFolder: () => invoke<string>("log_folder"),
  adapters: () => invoke<Port[]>("adapters"),
  carsOnEthernet: () => invoke<EthernetCar[]>("cars_on_ethernet"),
  /** Opens the adapter, on a CAN bus at `canRate` kbit/s or at the speed it finds; its identity. */
  connect: (adapter: string, canRate: number | null, profile?: Profile) =>
    operations.run(() => invoke<string>("connect", { adapter, canRate, profile })),
  gatewayStatus: (address: string, timeoutMs: number) => invoke<GatewayStatus>("gateway_status", { address, timeoutMs }),
  adapterActivity: () => invoke<Activity | null>("adapter_activity"),
  batteryVoltage: () => invoke<number | null>("battery_voltage"),
  writeTemplates: () => invoke<Record<string,string[]>>("write_templates"),
  previewWrite: (name: string, inputs: Record<string,string>) => invoke<string>("preview_write", { name, inputs }),
  adapterQuery: (line: string) => invoke<string>("adapter_query", { line }),
  /** Opens the ECU database ECU Edit needs, forgetting the last scan. */
  openDatabase: (database: string) => invoke<Vehicles>("open_database", { database }),
  document: (href: string) => invoke<import("./authoring").Document>("document", { href }),
  identify: (address: string, bus: Card["bus"], ident: Ident) =>
    invoke<[string, boolean] | null>("identify", { address, bus, ident }),
  addresses: (id: string, project: string) => invoke<string[]>("reverse_address", { id, project }),
  exportDefinition: (doc: import("./authoring").Document) => invoke<boolean>("export_definition", { doc }),
  buildDatabase: () => invoke<boolean>("build_database"),
  disconnect: () => invoke<void>("disconnect"),
  forgetVehicle: (vehicle: string) => invoke<void>("forget_vehicle", { vehicle }),
  /** Cancellation discards partial discovery and returns null. */
  scan: (vehicle: string, request: number) => invoke<Card[] | null>("scan", { vehicle, request }),
  onInventoryInvalidated: (handle: (change: InventoryChange) => void) =>
    listen<InventoryChange>("inventory-invalidated", ({ payload }) => handle(payload)),
  onFaultsInvalidated: (handle: () => void) => listen("faults-invalidated", handle),
  onScanProgress: (handle: (progress: Progress & { request: number }) => void): Promise<UnlistenFn> =>
    listen<Progress & { request: number }>("scan-progress", ({ payload }) => handle(payload)),
  /** Reports progress like a scan. Cancelled, it returns what it found so far. */
  findClosest: (request: number) => invoke<Card[]>("find_closest", { request }),
  cars: () => invoke<SavedCar[]>("cars"),
  saveCar: (details: Omit<SavedCar, "scanned">, previous?: string) =>
    invoke<void>("save_car", { details, previous }),
  loadCar: (name: string) => invoke<{ vehicle: string; cards: Card[] }>("load_car", { name }),
  cancelSearch: () => invoke<void>("cancel_search"),
  openEcu: (card: Card) => operations.run(() => invoke<EcuView>("open_ecu", { address: card.address, bus: card.bus })),
  /**
   * The definitions a scanned ECU could be, likeliest first; else the vehicle's,
   * or with `every` the whole database's, the vehicle's first.
   */
  definitions: (card: Card | null, every = false) =>
    invoke<Definition[]>("definitions", { address: card?.address ?? null, bus: card?.bus ?? null, every }),
  /** Opens a definition on its ECU; returns it and the cards, with the ECU's own. */
  chooseDefinition: (href: string) => operations.run(() => invoke<{ ecu: EcuView; cards: Card[] }>("choose_definition", { href })),
  switchCanLine: (generation: number, second: boolean) =>
    operations.run(() => invoke<void>("switch_can_line", { generation, second })),
  openScreen: (screen: string) => operations.run(() => invoke<void>("open_screen", { screen })),
  /** The picture a screen's label shows, as a data URL. Rejects if the database has none. */
  picture: async (name: string) => {
    const gif = new Blob([await invoke<ArrayBuffer>("picture", { name })], { type: "image/gif" });
    return new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as string);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(gif);
    });
  },
  /** Records each reading of `screen` to the CSV file at `path`. */
  startRecording: (screen: string, path: string) => invoke<void>("start_recording", { screen, path }),
  /** Ends the recording; returns its number of readings. */
  stopRecording: () => invoke<number>("stop_recording"),
  readScreen: (screen: string) =>
    invoke<Record<string, RequestValues>>("read_screen", { screen }),
  pressButton: (screen: string, button: number, inputs: Record<string, string>) =>
    operations.run(() => invoke<Record<string, RequestValues>>("press_button", { screen, button, inputs })),
  readFaults: () => invoke<FaultList>("read_faults"),
  clearFaults: () => operations.run(() => invoke<void>("clear_faults")),
  /** Sends a request typed in hex to the open ECU; its reply, in hex. */
  sendCommand: (command: string) => operations.run(() => invoke<string>("send_command", { command })),
  testerPresent: () => invoke<void>("tester_present"),
  setExpert: (on: boolean, labels: typeof import("./strings").s.backup) =>
    operations.run(() => invoke<void>("set_expert", { on, labels })),
  systems: () => invoke<Systems>("list_systems"),
  /** The scanned ECUs taking part in `system`: those with a role first. */
  systemEcus: (system: System) => invoke<Taking[]>("system_ecus", { system }),
  /**
   * Reads `ecu` for `system`: everything the check needs without a `previous`
   * reading, then only the checks' values.
   */
  readSystemEcu: (system: System, ecu: Taking, previous: Reading | null) =>
    invoke<Reading>("read_system_ecu", { system, generation: ecu.generation, address: ecu.address, bus: ecu.bus, previous }),
  evaluateSystem: (system: System, readings: Reading[]) =>
    invoke<Report>("evaluate_system", { system, readings }),
  /** The OBD values the car supports, finding where its engine answers the first time. */
  obdPids: (selection?: ManufacturerSelection) =>
    invoke<{ generation: number; pids: ObdPid[]; manufacturers: Manufacturer[] }>("obd_pids", { selection }),
  /** Only an active trip adds readings to the history. */
  obdRead: (pids: number[], trip?: Trip) => invoke<ObdReading>("obd_read", { pids, day: today(), trip }),
  tripSamples: (key: string, id: number) => invoke<TripPoint[]>("trip_samples", { key, id }),
  flushTrips: () => invoke<void>("flush_trips"),
  deleteDay: (key: string) => invoke<void>("delete_day", { key }),
  saveTrips: (csv: string) => invoke<boolean>("save_trips", { csv }),
  /** Local date and car, separated by a pipe. */
  history: () => invoke<Record<string, Day>>("history"),
  saveDiagnostics: (html: string) => invoke<boolean>("save_diagnostics", { html }),
  vehicleInformation: (update?: (info: VehicleInformation | null) => void) =>
    invoke<VehicleInformation>("vehicle_information", { progress: update && new Channel<VehicleInformation | null>(update) }),
  inspectionCounters: () => invoke<InspectionCounters>("inspection_counters"),
  obdReadiness: () => invoke<Readiness[]>("obd_readiness"),
  obdFaults: () => invoke<ObdFaults>("obd_faults"),
  /** Clear only the unit from this connection's confirmed fault reading. */
  clearEcuFaults: ({ address, bus }: Card, confirmation: string) =>
    invoke<void>("clear_ecu_faults", { address, bus, confirmation }),
  readEcuFaults: ({ address, bus }: Card) => invoke<EcuReading>("read_ecu_faults", { address, bus }),
  /** Write Mode only. */
  clearObdFaults: (confirmation: string) => invoke<ClearResult[]>("clear_obd_faults", { confirmation }),
};
