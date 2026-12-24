import type { Strings } from "../strings";

export default {
  language: "Taal", systemLanguage: "Systeemtaal",
  back: "Terug", settings: "Instellingen", cancel: "Annuleren", close: "Sluiten", disconnect: "Verbinding verbreken",
  disconnected: "Geen adapter aangesloten", connectedTo: (name) => "Verbonden met " + name,
  screens: { ecu: "Regeleenheden", diagnostics: "Diagnose", dashboards: "Dashboards", logs: "Logboeken" },
  connect: { title: "Adapter aansluiten", connect: "Verbinden", connection: "Verbinding", address: "Adres", port: "Poort", refresh: "Opnieuw zoeken", car: "Voertuig" },
  vehicle: { scan: "Scannen", rescan: "Opnieuw scannen", save: "Voertuig opslaan" },
  ecu: { live: "Livegegevens", faults: "Storingen", info: "Informatie", command: "Opdracht" },
  live: { record: "Opnemen", list: "Lijst", layout: "Indeling" },
  diagnostics: { tabs: { obd: "OBD-storingen", ecu: "ECU-storingen", readiness: "Testgereedheid", systems: "Systeemcontroles" } },
  dashboards: { filter: "Waarde zoeken", addValue: "Waarde toevoegen", add: "Toevoegen" },
  logs: { trips: "Ritstatistieken", now: "Nu", start: "Opname starten", stop: "Opname stoppen", date: "Datum", distance: "Afstand", export: "CSV exporteren" },
  settingsPanel: {
    theme: "Thema", themes: { system: "Systeem", light: "Licht", dark: "Donker" },
    units: "Eenheden", expert: "Schrijfmodus",
  },
  utilities: { title: "Hulpmiddelen" },
  chooser: { search: "Zoeken" },
  editor: { title: "Definitie-editor", folder: "Map openen", create: "Nieuwe ECU" },
} satisfies Strings;
