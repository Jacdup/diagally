import type { Strings } from "../strings";

export default {
  language: "Idioma", systemLanguage: "Idioma do sistema",
  back: "Voltar", settings: "Definições", cancel: "Cancelar", close: "Fechar", disconnect: "Desligar",
  disconnected: "Nenhum adaptador conectado", connectedTo: (name) => "Conectado a " + name,
  screens: { ecu: "Centralinas", diagnostics: "Diagnóstico", dashboards: "Painéis", logs: "Registos" },
  connect: { title: "Ligar o adaptador", connect: "Ligar", connection: "Ligação", address: "Endereço", port: "Porta", refresh: "Procurar novamente", car: "Veículo" },
  vehicle: { scan: "Analisar", rescan: "Analisar novamente", save: "Guardar veículo" },
  ecu: { live: "Dados em tempo real", faults: "Avarias", info: "Informação", command: "Comando" },
  live: { record: "Gravar", list: "Lista", layout: "Disposição" },
  diagnostics: { tabs: { obd: "Avarias OBD", ecu: "Avarias das centralinas", readiness: "Estado dos monitores", systems: "Testes do sistema" } },
  dashboards: { filter: "Procurar um valor", addValue: "Adicionar valor", add: "Adicionar" },
  logs: { trips: "Estatísticas de viagem", now: "Agora", start: "Iniciar gravação", stop: "Parar gravação", date: "Data", distance: "Distância", export: "Exportar CSV" },
  settingsPanel: {
    theme: "Tema", themes: { system: "Sistema", light: "Claro", dark: "Escuro" },
    units: "Unidades", expert: "Modo de escrita",
  },
  utilities: { title: "Ferramentas" },
  chooser: { search: "Procurar" },
  editor: { title: "Editor de definições", folder: "Abrir pasta", create: "Nova centralina" },
} satisfies Strings;
