import type { Strings } from "../strings";

export default {
  language: "Limbă", systemLanguage: "Limba sistemului",
  back: "Înapoi", settings: "Setări", cancel: "Anulează", close: "Închide", disconnect: "Deconectează",
  disconnected: "Niciun adaptor conectat", connectedTo: (name) => "Conectat la " + name,
  screens: { ecu: "Unități de control", diagnostics: "Diagnosticare", dashboards: "Tablouri de bord", logs: "Jurnale" },
  connect: { title: "Conectează adaptorul", connect: "Conectează", connection: "Conexiune", address: "Adresă", port: "Port", refresh: "Caută din nou", car: "Vehicul" },
  vehicle: { scan: "Scanează", rescan: "Scanează din nou", save: "Salvează vehiculul" },
  ecu: { live: "Date în timp real", faults: "Defecțiuni", info: "Informații", command: "Comandă" },
  live: { record: "Înregistrează", list: "Listă", layout: "Aspect" },
  diagnostics: { tabs: { obd: "Erori OBD", ecu: "Erori ECU", readiness: "Stare de pregătire", systems: "Verificări de sistem" } },
  dashboards: { filter: "Caută o valoare", addValue: "Adaugă valoare", add: "Adaugă" },
  logs: { trips: "Statistici de călătorie", now: "Acum", start: "Pornește înregistrarea", stop: "Oprește înregistrarea", date: "Data", distance: "Distanța", export: "Exportă CSV" },
  settingsPanel: {
    theme: "Temă", themes: { system: "Sistem", light: "Deschisă", dark: "Închisă" },
    units: "Unități", expert: "Mod de scriere",
  },
  utilities: { title: "Instrumente" },
  chooser: { search: "Caută" },
  editor: { title: "Editor de definiții", folder: "Deschide dosarul", create: "ECU nou" },
} satisfies Strings;
