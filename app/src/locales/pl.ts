import type { Strings } from "../strings";

export default {
  language: "Język", systemLanguage: "Język systemu",
  back: "Wstecz", settings: "Ustawienia", cancel: "Anuluj", close: "Zamknij", disconnect: "Rozłącz",
  disconnected: "Brak połączonego adaptera", connectedTo: (name) => "Połączono z " + name,
  screens: { ecu: "Sterowniki", diagnostics: "Diagnostyka", dashboards: "Wskaźniki", logs: "Dzienniki" },
  connect: { title: "Podłącz adapter", connect: "Połącz", connection: "Połączenie", address: "Adres", port: "Port", refresh: "Szukaj ponownie", car: "Pojazd" },
  vehicle: { scan: "Skanuj", rescan: "Skanuj ponownie", save: "Zapisz pojazd" },
  ecu: { live: "Dane bieżące", faults: "Usterki", info: "Informacje", command: "Polecenie" },
  live: { record: "Rejestruj", list: "Lista", layout: "Układ" },
  diagnostics: { tabs: { obd: "Usterki OBD", ecu: "Usterki sterowników", readiness: "Gotowość", systems: "Testy systemów" } },
  dashboards: { filter: "Znajdź wartość", addValue: "Dodaj wartość", add: "Dodaj" },
  logs: { trips: "Statystyki podróży", now: "Teraz", start: "Rozpocznij zapis", stop: "Zatrzymaj zapis", date: "Data", distance: "Odległość", export: "Eksportuj CSV" },
  settingsPanel: {
    theme: "Motyw", themes: { system: "Systemowy", light: "Jasny", dark: "Ciemny" },
    units: "Jednostki", expert: "Tryb zapisu",
  },
  utilities: { title: "Narzędzia" },
  chooser: { search: "Szukaj" },
  editor: { title: "Edytor definicji", folder: "Otwórz folder", create: "Nowy sterownik" },
} satisfies Strings;
