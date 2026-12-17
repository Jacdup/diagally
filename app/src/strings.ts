import type { Card } from "./api";
import { merge, pick, type Translation } from "./i18n";

/** A count with thousands separators: searches run to tens of thousands. */
const count = (n: number) => n.toLocaleString();

/** Every piece of UI text, in English: the text translations start from. */
const en = {
  back: "Back",
  settings: "Settings",
  dismiss: "Dismiss",
  cancel: "Cancel",
  proceed: "Continue",
  close: "Close",
  disconnect: "Disconnect",
  connectedTo: (adapter: string) => `Connected to ${adapter}`,
  connect: {
    canRate: "CAN speed",
    rates: { auto: "Automatic", fast: "500 kbit/s", slow: "250 kbit/s" },
    title: "Connect your adapter",
    hint: "Plug in the adapter and switch the ignition on.",
    connection: "Connection",
    modes: { usb: "USB", bluetooth: "Bluetooth", wifi: "Wi-Fi", ethernet: "Ethernet", demo: "Demo" },
    port: "Port",
    refresh: "Look again",
    noUsb: "No USB adapter found.",
    noBluetooth: "No paired Bluetooth adapter found.",
    address: "Address",
    car: "Car",
    lookingForCar: "Looking for a car…",
    noCar: "No car found. Connect the Ethernet cable and switch the ignition on.",
    demo: "A simulated car. No adapter needed.",
    database: "ECU database",
    databaseHint: "ecu.zip or DDT2000 data",
    needDatabase: "Choose a database to connect.",
    ddt2000Folder: "DDT2000 data folder (ecus/eculist.xml)",
    browse: "Choose…",
    connect: "Connect",
    connecting: "Connecting…",
  },
  vehicle: {
    vehicle: "Vehicle",
    all: "All vehicles (slow)",
    intro: "Choose a vehicle and scan.",
    scan: "Scan",
    rescan: "Scan again",
    scanning: (done: number, total: number) =>
      total ? `Scanning: ${done} of ${total}` : "Scanning…",
    found: (count: number) => (count === 1 ? "1 ECU found" : `${count} ECUs found`),
    none: "No ECU answered. Is the ignition on?",
    findClosest: "Find closest matches",
    reading: (done: number, total: number) =>
      total ? `Preparing: ${count(done)} of ${count(total)}` : "Preparing…",
    testing: (done: number, total: number) =>
      total ? `Testing: ${count(done)} of ${count(total)}` : "Testing…",
    cancelling: "Cancelling…",
    noneCloser: "No better match found.",
    exact: "Identified",
    tested: "Matched by testing",
    chosen: "Manually selected",
    choose: "Choose ECU manually",
    closest: "Closest match",
    closestReads: ([answered, total]: [number, number]) =>
      `Closest match: ${answered} of ${total} reads`,
    unknown: "Unknown: choose definition",
    /** How ECUs not on CAN are reached. */
    buses: { KWP2000: "K-line", DoIP: "Ethernet" },
    openSaved: "Open saved car",
    opening: "Opening…",
    save: "Save car",
    saveName: "Car name",
    saved: (name: string) => `Saved "${name}".`,
    replace: "Replace",
    confirmReplace: (name: string) => `Replace "${name}"?`,
  },
  ecu: { live: "Live", faults: "Faults", info: "Info", command: "Command" },
  command: {
    request: "Request",
    placeholder: "e.g. 22 21 6E",
    send: "Send",
    invalid: "Use hex, e.g. 22 21 6E.",
    confirmTitle: "Send a command",
    confirm: (request: string, ecu: string) =>
      `Send ${request} to ${ecu}? It may change the ECU.`,
  },
  live: {
    screens: "Screens",
    search: "Search screens and values",
    noneFound: "Nothing found.",
    noScreens: "This ECU has no screens.",
    view: "View",
    layout: "Layout",
    list: "List",
    expertOnly: "To change values, turn on Expert mode in Settings.",
    noValue: "—",
    record: "Record",
    stopRecording: (readings: number) => `Stop recording · ${readings}`,
    saveRecording: "Save recording",
    recorded: (readings: number, path: string) =>
      `Saved ${readings === 1 ? "1 reading" : `${readings} readings`} to ${path}.`,
  },
  faults: {
    reading: "Reading faults…",
    none: "No faults stored.",
    failed: "Faults could not be read.",
    count: (count: number) => (count === 1 ? "1 fault" : `${count} faults`),
    refresh: "Read again",
    clear: "Clear faults",
    confirmClear: "Clear all faults? Faults still present will return.",
  },
  info: {
    meaning: "Meaning",
    name: "Name",
    group: "Function",
    address: "Address",
    protocol: "Protocol",
    match: "Definition",
    diagnosticVersion: "Diagnostic version",
    supplier: "Supplier",
    software: "Software",
    version: "Version",
  },
  chooser: {
    title: "Choose an ECU",
    titleFor: (card: Card) => `${card.group || "ECU"} at ${card.address}`,
    every: "All vehicles",
    reports: (identity: string) => `Reports ${identity}`,
    search: "Search",
    loading: "Loading…",
    none: "No definition matches.",
    fitted: "This vehicle",
    more: (count: number) => `${count} more. Refine the search.`,
  },
  diagnostics: {
    title: "Diagnostics",
    intro: "Check a system across ECUs. Read only.",
    scanFirst: "Scan the car first.",
    checkpoints: (count: number) => (count === 1 ? "1 checkpoint" : `${count} checkpoints`),
    more: "Your systems:",
    loading: "Loading…",
    noEcus: "None of its ECUs found. Scan first.",
    notFound: "not found",
    start: "Start check",
    stop: "Stop",
    reading: (ecu: string) => `Reading ${ecu}…`,
    checkpointsTitle: "Checkpoints",
    condition: "test condition",
    states: {
      ok: "OK",
      fail: "Failed",
      unavailable: "Not on this car",
      waiting: "Waiting",
      "not-reached": "Not reached",
    },
    whatToDo: "What to do:",
    findings: "Other problems found",
    values: "Values",
    valueCount: (count: number) => (count === 1 ? "1 value" : `${count} values`),
    noAnswer: "no answer",
  },
  utilities: {
    title: "Utilities",
    crc: "CRC calculator",
    vin: "VIN",
    crcIs: "CRC",
    macros: "Command macros",
    macroFiles: "Macros",
    open: "Choose macro…",
    noMacro: "No macro chosen",
    run: "Run",
    stop: "Stop",
    key: "Key",
    sendKey: "Send key",
    finished: "Done.",
    sniffer: "CAN sniffer",
    messageList: "Message list",
    frame: "Frame",
    start: "Start",
  },
  settingsPanel: {
    expert: "Expert mode",
    turnOn: "Turn on",
    expertHint: "Write values, run routines and send commands.",
    confirmExpert: "A wrong value can disable parts of the car. Turn on Expert mode?",
    logs: "Logs:",
    about: "diagally · GPL-3.0",
  },
};

/** A translation, in src/locales/<language tag>.ts: see docs/translating.md. */
export type Strings = Translation<typeof en>;

const translations = Object.fromEntries(
  Object.entries(import.meta.glob<Strings>("./locales/*.ts", { eager: true, import: "default" })).map(
    ([path, strings]) => [path.slice("./locales/".length, -".ts".length), strings],
  ),
);

/** The user's language, as the system ranks them, if there is a translation; else English. */
export const language = pick(navigator.languages, ["en", ...Object.keys(translations)]) ?? "en";

/** Every piece of UI text, in `language`: English where its translation has none. */
export const s = merge(en, translations[language]);

/** How a card's definition was found, as its tag and Info show it. */
export const matchText = (card: Card) =>
  card.reads && card.matched === "closest" ? s.vehicle.closestReads(card.reads) : s.vehicle[card.matched];
