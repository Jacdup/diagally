import type { Card } from "./api";

/** A count with thousands separators: searches run to tens of thousands. */
const count = (n: number) => n.toLocaleString();

/** Every piece of UI text, kept together for translating later. */
export const s = {
  back: "Back",
  settings: "Settings",
  dismiss: "Dismiss",
  connect: {
    title: "Connect your adapter",
    hint: "Plug the adapter into the car's diagnostic socket and switch the ignition on.",
    connection: "Connection",
    modes: { usb: "USB", bluetooth: "Bluetooth", wifi: "WiFi", demo: "Demo" },
    port: "Port",
    refresh: "Look again",
    noUsb: "No USB adapter found. Plug it in, then look again.",
    noBluetooth: "No Bluetooth adapter found. Pair it in your system's Bluetooth settings, then look again.",
    pairFirst: "Paired Bluetooth adapters show up as serial ports.",
    address: "Address",
    demo: "A simulated vehicle answers from the ECU database. Nothing is sent to a car.",
    database: "ECU database",
    databaseHint: "ddt4all's ecu.zip, or DDT2000's data archive",
    browse: "Choose…",
    connect: "Connect",
    connecting: "Connecting…",
  },
  vehicle: {
    vehicle: "Vehicle",
    all: "All vehicles (slow)",
    intro: "Choose the vehicle, then scan it for ECUs.",
    scan: "Scan",
    rescan: "Scan again",
    scanning: (done: number, total: number) =>
      total ? `Looking for ECUs: ${done} of ${total} addresses` : "Looking for ECUs…",
    found: (count: number) => (count === 1 ? "1 ECU found" : `${count} ECUs found`),
    none: "No ECU answered. Check that the ignition is on and the right vehicle is chosen.",
    findClosest: "Find closest matches",
    reading: (done: number, total: number) =>
      total ? `Reading definitions: ${count(done)} of ${count(total)}` : "Reading definitions…",
    testing: (done: number, total: number) =>
      total ? `Testing ECU commands: ${count(done)} of ${count(total)}` : "Testing ECU commands…",
    cancel: "Cancel",
    cancelling: "Cancelling…",
    noneCloser: "No definition in the database answered these ECUs better.",
    exact: "Identified",
    tested: "Matched by testing",
    chosen: "Chosen by hand",
    choose: "Choose ECU",
    closest: "Closest match",
    closestReads: ([answered, total]: [number, number]) =>
      `Closest match: ${answered} of ${total} reads`,
    unknown: "Not in the database",
    kline: "K-line",
    savedCars: "Saved cars",
    openSaved: "Open a saved car",
    save: "Save car",
    saveName: "Name for this car",
    saved: (name: string) => `Saved as "${name}".`,
    replace: (name: string) => `A car named "${name}" is already saved. Replace it?`,
  },
  ecu: { live: "Live", faults: "Faults", info: "Info" },
  live: {
    screens: "Screens",
    noScreens: "This ECU has no screens.",
    layout: "Layout",
    list: "List",
    expertOnly: "Turn on Expert mode in Settings to change values.",
    noValue: "—",
  },
  faults: {
    reading: "Reading faults…",
    none: "No faults stored.",
    count: (count: number) => (count === 1 ? "1 fault" : `${count} faults`),
    refresh: "Read again",
    clear: "Clear faults",
    confirmClear: "Clear every fault stored in this ECU? Faults that are still present will come back.",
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
    titleFor: (card: Card) => `Choose a definition for ${card.group || "the ECU"} at ${card.address}`,
    hint: "The vehicle's ECUs in the database. Open one to read it.",
    hintEvery: "Every ECU in the database, the vehicle's first. Open one to read it.",
    every: "All vehicles",
    hintFor: "Likeliest first. Open one to see whether its values read.",
    reports: (identity: string) => `This ECU reports ${identity}.`,
    search: "Search by name, group or address",
    loading: "Reading the database…",
    none: "No definition matches.",
    fitted: "This vehicle",
    more: (count: number) => `${count} more: type to narrow the list.`,
  },
  settingsPanel: {
    expert: "Expert mode",
    expertHint: "Allows writing values, running routines and resetting ECUs.",
    confirmExpert:
      "Expert mode lets you change how ECUs work. A wrong value can disable parts of the vehicle. Turn it on?",
    logs: "Adapter sessions are logged in",
    about: "diagally is free software under GPL-3.0, built on ddt4all.",
    close: "Close",
  },
};

/** How a card's definition was found, as its tag and Info show it. */
export const matchText = (card: Card) =>
  card.reads && card.matched === "closest" ? s.vehicle.closestReads(card.reads) : s.vehicle[card.matched];
