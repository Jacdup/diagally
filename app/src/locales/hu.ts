import type { Strings } from "../strings";

export default {
  language: "Nyelv", systemLanguage: "Rendszer nyelve",
  back: "Vissza", settings: "Beállítások", cancel: "Mégse", close: "Bezárás", disconnect: "Leválasztás",
  disconnected: "Nincs csatlakoztatott adapter", connectedTo: (name) => "Csatlakoztatva: " + name,
  screens: { ecu: "Vezérlők", diagnostics: "Diagnosztika", dashboards: "Műszerfalak", logs: "Naplók" },
  connect: { title: "Adapter csatlakoztatása", connect: "Csatlakozás", connection: "Kapcsolat", address: "Cím", port: "Port", refresh: "Új keresés", car: "Jármű" },
  vehicle: { scan: "Vizsgálat", rescan: "Új vizsgálat", save: "Jármű mentése" },
  ecu: { live: "Élő adatok", faults: "Hibák", info: "Információ", command: "Parancs" },
  live: { record: "Rögzítés", list: "Lista", layout: "Elrendezés" },
  diagnostics: { tabs: { obd: "OBD-hibák", ecu: "Vezérlőhibák", readiness: "Készenlét", systems: "Rendszertesztek" } },
  dashboards: { filter: "Érték keresése", addValue: "Érték hozzáadása", add: "Hozzáadás" },
  logs: { trips: "Útstatisztika", now: "Most", start: "Rögzítés indítása", stop: "Rögzítés leállítása", date: "Dátum", distance: "Távolság", export: "CSV exportálása" },
  settingsPanel: {
    theme: "Téma", themes: { system: "Rendszer", light: "Világos", dark: "Sötét" },
    units: "Mértékegységek", expert: "Írási mód",
  },
  utilities: { title: "Eszközök" },
  chooser: { search: "Keresés" },
  editor: { title: "Definíciószerkesztő", folder: "Mappa megnyitása", create: "Új vezérlő" },
} satisfies Strings;
