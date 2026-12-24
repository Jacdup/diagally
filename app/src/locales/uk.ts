import type { Strings } from "../strings";

export default {
  language: "Мова", systemLanguage: "Мова системи",
  back: "Назад", settings: "Налаштування", cancel: "Скасувати", close: "Закрити", disconnect: "Від’єднатися",
  disconnected: "Адаптер не підключено", connectedTo: (name) => "Підключено до " + name,
  screens: { ecu: "Блоки керування", diagnostics: "Діагностика", dashboards: "Прилади", logs: "Журнали" },
  connect: { title: "Під’єднайте адаптер", connect: "Під’єднатися", connection: "З’єднання", address: "Адреса", port: "Порт", refresh: "Повторити пошук", car: "Автомобіль" },
  vehicle: { scan: "Сканувати", rescan: "Сканувати знову", save: "Зберегти автомобіль" },
  ecu: { live: "Поточні дані", faults: "Несправності", info: "Інформація", command: "Команда" },
  live: { record: "Записати", list: "Список", layout: "Макет" },
  diagnostics: { tabs: { obd: "Помилки OBD", ecu: "Помилки ЕБУ", readiness: "Готовність", systems: "Перевірка систем" } },
  dashboards: { filter: "Знайти параметр", addValue: "Додати параметр", add: "Додати" },
  logs: { trips: "Статистика поїздок", now: "Зараз", start: "Почати запис", stop: "Зупинити запис", date: "Дата", distance: "Відстань", export: "Експорт у CSV" },
  settingsPanel: {
    theme: "Тема", themes: { system: "Системна", light: "Світла", dark: "Темна" },
    units: "Одиниці вимірювання", expert: "Режим запису",
  },
  utilities: { title: "Інструменти" },
  chooser: { search: "Пошук" },
  editor: { title: "Редактор описів", folder: "Відкрити папку", create: "Новий ЕБУ" },
} satisfies Strings;
