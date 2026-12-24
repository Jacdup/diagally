import type { Strings } from "../strings";

export default {
  language: "Язык", systemLanguage: "Язык системы",
  back: "Назад", settings: "Настройки", cancel: "Отмена", close: "Закрыть", disconnect: "Отключиться",
  disconnected: "Адаптер не подключён", connectedTo: (name) => "Подключено к " + name,
  screens: { ecu: "Блоки управления", diagnostics: "Диагностика", dashboards: "Приборы", logs: "Журналы" },
  connect: { title: "Подключите адаптер", connect: "Подключиться", connection: "Подключение", address: "Адрес", port: "Порт", refresh: "Повторить поиск", car: "Автомобиль" },
  vehicle: { scan: "Сканировать", rescan: "Повторить сканирование", save: "Сохранить автомобиль" },
  ecu: { live: "Текущие данные", faults: "Ошибки", info: "Информация", command: "Команда" },
  live: { record: "Записать", list: "Список", layout: "Макет" },
  diagnostics: { tabs: { obd: "Ошибки OBD", ecu: "Ошибки ЭБУ", readiness: "Готовность", systems: "Проверка систем" } },
  dashboards: { filter: "Найти параметр", addValue: "Добавить параметр", add: "Добавить" },
  logs: { trips: "Статистика поездок", now: "Сейчас", start: "Начать запись", stop: "Остановить запись", date: "Дата", distance: "Расстояние", export: "Экспорт в CSV" },
  settingsPanel: {
    theme: "Тема", themes: { system: "Системная", light: "Светлая", dark: "Тёмная" },
    units: "Единицы измерения", expert: "Режим записи",
  },
  utilities: { title: "Инструменты" },
  chooser: { search: "Поиск" },
  editor: { title: "Редактор описаний", folder: "Открыть папку", create: "Новый ЭБУ" },
} satisfies Strings;
