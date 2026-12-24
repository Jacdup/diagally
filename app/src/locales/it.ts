import type { Strings } from "../strings";

export default {
  language: "Lingua", systemLanguage: "Lingua del sistema",
  back: "Indietro", settings: "Impostazioni", cancel: "Annulla", close: "Chiudi", disconnect: "Disconnetti",
  disconnected: "Nessun adattatore collegato", connectedTo: (name) => "Connesso a " + name,
  screens: { ecu: "Centraline", diagnostics: "Diagnostica", dashboards: "Cruscotti", logs: "Registri" },
  connect: { title: "Collega l’adattatore", connect: "Connetti", connection: "Connessione", address: "Indirizzo", port: "Porta", refresh: "Cerca di nuovo", car: "Veicolo" },
  vehicle: { scan: "Scansiona", rescan: "Ripeti scansione", save: "Salva veicolo" },
  ecu: { live: "Dati in tempo reale", faults: "Guasti", info: "Informazioni", command: "Comando" },
  live: { record: "Registra", list: "Elenco", layout: "Layout" },
  diagnostics: { tabs: { obd: "Guasti OBD", ecu: "Guasti centraline", readiness: "Stato dei monitor", systems: "Controlli di sistema" } },
  dashboards: { filter: "Cerca un valore", addValue: "Aggiungi valore", add: "Aggiungi" },
  logs: { trips: "Statistiche di viaggio", now: "Ora", start: "Avvia registrazione", stop: "Interrompi registrazione", date: "Data", distance: "Distanza", export: "Esporta CSV" },
  settingsPanel: {
    theme: "Tema", themes: { system: "Sistema", light: "Chiaro", dark: "Scuro" },
    units: "Unità", expert: "Modalità di scrittura",
  },
  utilities: { title: "Strumenti" },
  chooser: { search: "Cerca" },
  editor: { title: "Editor delle definizioni", folder: "Apri cartella", create: "Nuova centralina" },
} satisfies Strings;
