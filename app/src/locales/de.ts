import type { Strings } from "../strings";

export default {
  language: "Sprache", systemLanguage: "Systemstandard",
  back: "Zurück", settings: "Einstellungen", cancel: "Abbrechen", close: "Schließen", disconnect: "Trennen",
  disconnected: "Kein Adapter verbunden", connectedTo: (name) => "Verbunden mit " + name,
  screens: { ecu: "Steuergeräte", diagnostics: "Diagnose", dashboards: "Anzeigen", logs: "Protokolle" },
  connect: { title: "Adapter verbinden", connect: "Verbinden", connection: "Verbindung", address: "Adresse", port: "Anschluss", refresh: "Erneut suchen", car: "Fahrzeug" },
  vehicle: { scan: "Scannen", rescan: "Erneut scannen", save: "Fahrzeug speichern" },
  ecu: { live: "Live-Daten", faults: "Fehler", info: "Info", command: "Befehl" },
  live: { record: "Aufzeichnen", list: "Liste", layout: "Layout" },
  diagnostics: { tabs: { obd: "OBD-Fehler", ecu: "Steuergerätefehler", readiness: "Prüfbereitschaft", systems: "Systemprüfungen" } },
  dashboards: { filter: "Wert suchen", addValue: "Wert hinzufügen", add: "Hinzufügen" },
  logs: { trips: "Fahrstatistik", now: "Jetzt", start: "Aufzeichnung starten", stop: "Aufzeichnung stoppen", date: "Datum", distance: "Strecke", export: "CSV exportieren" },
  settingsPanel: {
    theme: "Design", themes: { system: "System", light: "Hell", dark: "Dunkel" },
    units: "Einheiten", expert: "Schreibmodus",
  },
  utilities: { title: "Werkzeuge" },
  chooser: { search: "Suchen" },
  editor: { title: "Definitionseditor", folder: "Ordner öffnen", create: "Neues Steuergerät" },
} satisfies Strings;
