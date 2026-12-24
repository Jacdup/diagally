// All icons share a 64-unit view box. Artwork lives in IconSprite.svelte.
export const iconNames = [
  "diagnostics", "ecu", "dashboards", "logs", "settings",
  "obd", "readiness", "systems", "export", "vehicle", "tools", "editor",
  "live", "faults", "info", "command", "list", "layout",
  "usb", "bluetooth", "wifi", "ethernet", "demo", "auto", "fast", "slow",
  "monitor", "sun", "moon", "ruler", "digital",
  "battery", "temperature", "fuel", "engine", "air", "signal", "back", "close",
] as const;

export type IconName = (typeof iconNames)[number];
