import type { Strings } from "../strings";

export default {
  language: "Idioma", systemLanguage: "Idioma del sistema",
  back: "Atrás", settings: "Ajustes", cancel: "Cancelar", close: "Cerrar", disconnect: "Desconectar",
  disconnected: "Sin adaptador conectado", connectedTo: (name) => "Conectado a " + name,
  screens: { ecu: "Centralitas", diagnostics: "Diagnóstico", dashboards: "Paneles", logs: "Registros" },
  connect: { title: "Conectar el adaptador", connect: "Conectar", connection: "Conexión", address: "Dirección", port: "Puerto", refresh: "Volver a buscar", car: "Vehículo" },
  vehicle: { scan: "Escanear", rescan: "Volver a escanear", save: "Guardar vehículo" },
  ecu: { live: "Datos en vivo", faults: "Fallos", info: "Información", command: "Comando" },
  live: { record: "Grabar", list: "Lista", layout: "Diseño" },
  diagnostics: { tabs: { obd: "Fallos OBD", ecu: "Fallos de centralitas", readiness: "Preparación", systems: "Pruebas del sistema" } },
  dashboards: { filter: "Buscar un valor", addValue: "Añadir valor", add: "Añadir" },
  logs: { trips: "Estadísticas de viaje", now: "Ahora", start: "Iniciar grabación", stop: "Detener grabación", date: "Fecha", distance: "Distancia", export: "Exportar CSV" },
  settingsPanel: {
    theme: "Tema", themes: { system: "Sistema", light: "Claro", dark: "Oscuro" },
    units: "Unidades", expert: "Modo de escritura",
  },
  utilities: { title: "Herramientas" },
  chooser: { search: "Buscar" },
  editor: { title: "Editor de definiciones", folder: "Abrir carpeta", create: "Nueva centralita" },
} satisfies Strings;
