import type { Strings } from "../strings";

export default {
  language: "Језик", systemLanguage: "Језик система",
  back: "Назад", settings: "Подешавања", cancel: "Откажи", close: "Затвори", disconnect: "Прекини везу",
  disconnected: "Адаптер није повезан", connectedTo: (name) => "Повезано са " + name,
  screens: { ecu: "Управљачке јединице", diagnostics: "Дијагностика", dashboards: "Инструменти", logs: "Дневници" },
  connect: { title: "Повежите адаптер", connect: "Повежи се", connection: "Веза", address: "Адреса", port: "Порт", refresh: "Претражи поново", car: "Возило" },
  vehicle: { scan: "Скенирај", rescan: "Скенирај поново", save: "Сачувај возило" },
  ecu: { live: "Подаци уживо", faults: "Кварови", info: "Информације", command: "Команда" },
  live: { record: "Снимај", list: "Листа", layout: "Распоред" },
  diagnostics: { tabs: { obd: "OBD грешке", ecu: "ECU грешке", readiness: "Спремност", systems: "Провере система" } },
  dashboards: { filter: "Пронађи вредност", addValue: "Додај вредност", add: "Додај" },
  logs: { trips: "Статистика вожње", now: "Сада", start: "Покрени снимање", stop: "Заустави снимање", date: "Датум", distance: "Растојање", export: "Извези CSV" },
  settingsPanel: {
    theme: "Тема", themes: { system: "Системска", light: "Светла", dark: "Тамна" },
    units: "Јединице", expert: "Режим уписа",
  },
  utilities: { title: "Алати" },
  chooser: { search: "Претрага" },
  editor: { title: "Уређивач дефиниција", folder: "Отвори фасциклу", create: "Нова јединица" },
} satisfies Strings;
