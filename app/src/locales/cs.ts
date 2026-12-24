import type { Strings } from "../strings";

export default {
  language: "Jazyk", systemLanguage: "Podle systému",
  back: "Zpět", settings: "Nastavení", cancel: "Zrušit", close: "Zavřít", disconnect: "Odpojit",
  disconnected: "Adaptér není připojen", connectedTo: (name) => "Připojeno k " + name,
  screens: { ecu: "Řídicí jednotky", diagnostics: "Diagnostika", dashboards: "Přístroje", logs: "Záznamy" },
  connect: { title: "Připojte adaptér", connect: "Připojit", connection: "Připojení", address: "Adresa", port: "Port", refresh: "Hledat znovu", car: "Vozidlo" },
  vehicle: { scan: "Skenovat", rescan: "Skenovat znovu", save: "Uložit vozidlo" },
  ecu: { live: "Živá data", faults: "Závady", info: "Informace", command: "Příkaz" },
  live: { record: "Nahrávat", list: "Seznam", layout: "Rozložení" },
  diagnostics: { tabs: { obd: "Závady OBD", ecu: "Závady jednotek", readiness: "Připravenost", systems: "Kontroly systémů" } },
  dashboards: { filter: "Najít hodnotu", addValue: "Přidat hodnotu", add: "Přidat" },
  logs: { trips: "Statistiky jízd", now: "Nyní", start: "Spustit záznam", stop: "Zastavit záznam", date: "Datum", distance: "Vzdálenost", export: "Exportovat CSV" },
  settingsPanel: {
    theme: "Motiv", themes: { system: "Systém", light: "Světlý", dark: "Tmavý" },
    units: "Jednotky", expert: "Režim zápisu",
  },
  utilities: { title: "Nástroje" },
  chooser: { search: "Hledat" },
  editor: { title: "Editor definic", folder: "Otevřít složku", create: "Nová jednotka" },
} satisfies Strings;
