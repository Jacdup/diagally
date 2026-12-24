import type { Strings } from "../strings";

export default {
  language: "Dil", systemLanguage: "Sistem dili",
  back: "Geri", settings: "Ayarlar", cancel: "İptal", close: "Kapat", disconnect: "Bağlantıyı kes",
  disconnected: "Adaptör bağlı değil", connectedTo: (name) => "Bağlı adaptör: " + name,
  screens: { ecu: "Kontrol üniteleri", diagnostics: "Arıza tespiti", dashboards: "Göstergeler", logs: "Kayıtlar" },
  connect: { title: "Adaptörü bağlayın", connect: "Bağlan", connection: "Bağlantı", address: "Adres", port: "Bağlantı noktası", refresh: "Yeniden ara", car: "Araç" },
  vehicle: { scan: "Tara", rescan: "Yeniden tara", save: "Aracı kaydet" },
  ecu: { live: "Canlı veriler", faults: "Arızalar", info: "Bilgi", command: "Komut" },
  live: { record: "Kaydet", list: "Liste", layout: "Düzen" },
  diagnostics: { tabs: { obd: "OBD arızaları", ecu: "ECU arızaları", readiness: "Hazırlık durumu", systems: "Sistem kontrolleri" } },
  dashboards: { filter: "Değer ara", addValue: "Değer ekle", add: "Ekle" },
  logs: { trips: "Yolculuk istatistikleri", now: "Şimdi", start: "Kaydı başlat", stop: "Kaydı durdur", date: "Tarih", distance: "Mesafe", export: "CSV olarak dışa aktar" },
  settingsPanel: {
    theme: "Tema", themes: { system: "Sistem", light: "Açık", dark: "Koyu" },
    units: "Birimler", expert: "Yazma modu",
  },
  utilities: { title: "Araçlar" },
  chooser: { search: "Ara" },
  editor: { title: "Tanım düzenleyici", folder: "Klasör aç", create: "Yeni ECU" },
} satisfies Strings;
