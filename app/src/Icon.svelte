<script lang="ts" module>
  const paths = {
    back: "M15 18l-6-6 6-6",
    close: "M18 6L6 18M6 6l12 12",
    // Pulse.
    diagnostics: "M3 12h4l3-8 4 16 3-8h4",
    // A chip.
    ecu: "M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4",
    // A dial and its needle.
    dashboards: "M3.5 17a9 9 0 1 1 17 0M12 17l4-5",
    battery: "M2 7h20v13H2zM6 7V4h3v3m6 0V4h3v3M5 13h4m6 0h4m-2-2v4",
    temperature: "M9 14V5a3 3 0 0 1 6 0v9a5 5 0 1 1-6 0M12 9v9m6-13h3m-3 4h2",
    fuel: "M3 21h12M5 21V4h9v17M5 11h9m0 2h2a2 2 0 0 1 2 2v2a2 2 0 0 0 4 0V8l-4-4m4 7h-3V7",
    engine: "M2 10v6m0-3h3m0-4h3l2-3h5l2 3h2v3l3-2v8l-3-2v3h-9l-3-3H5zM9 3h7m-4 0v3",
    air: "M2 8h11a3 3 0 1 0-3-3M2 12h17a2 2 0 1 0-2-2M4 16h9a3 3 0 1 1-3 3",
    obd: "M3 6h18l-2 12H5zM7 10h.1M12 10h.1M17 10h.1M9 14h.1M15 14h.1",
    readiness: "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M8 12l3 3 5-6",
    systems: "M9 3h6v5H9zM3 16h6v5H3zM15 16h6v5h-6zM12 8v4M6 16v-4h12v4",
    export: "M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
    vehicle: "M3 17v-5l2-2 2-6h10l2 6 2 2v5zM5 10h14M6 14h2m8 0h2M5 17v3m14-3v3",
    editor: "M4 16 16 4a2.8 2.8 0 0 1 4 4L8 20l-5 1zM14 6l4 4M13 20h8",
    live: "M3 4v16h18M6 14l4-5 4 4 6-7",
    faults: "M12 3 2 20h20zM12 10v4m0 3h.1",
    info: "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M11 11h1v5m-1 0h2M12 8h.1",
    command: "M4 6l6 6-6 6m9 0h7",
    usb: "M12 20V3m-2 2 2-2 2 2M12 16l-6-4V9m6 4 6-4V7M5 8h2v2H5zM17 5h2v2h-2zM11 19h2v2h-2z",
    bluetooth: "M6 6l12 11-6 5V2l6 5L6 18",
    wifi: "M2 8a16 16 0 0 1 20 0M5 12a11 11 0 0 1 14 0M8.5 16a6 6 0 0 1 7 0M12 20h.1",
    ethernet: "M3 5h18v12h-6v3H9v-3H3zM7 9v3m3-3v3m4-3v3m3-3v3",
    demo: "M6 4v16l14-8z",
    digital: "M3 4h18v16H3zM7 9h1v6m5-6h4v6h-4z",
    list: "M4 6h.1M4 12h.1M4 18h.1M9 6h11M9 12h11M9 18h11",
    layout: "M3 4h18v16H3zM3 10h18M10 10v10",
    auto: "M4 12a8 8 0 0 1 14-5l2 2m0-5v5h-5M20 12a8 8 0 0 1-14 5l-2-2m0 5v-5h5",
    fast: "M5 6l6 6-6 6m8-12 6 6-6 6",
    slow: "M9 6l6 6-6 6",
    ruler: "M3 8h18v8H3zM7 8v4m5-4v2m5-2v4",
    // A calendar.
    logs: "M4 5h16v15H4zM4 10h16M8 3v4M16 3v4",
    // Wrench.
    tools:
      "M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z",
    monitor: "M3 4h18v12H3zM12 16v4m-4 0h8",
    sun: "M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5",
    moon: "M20.5 14a9 9 0 1 1-10.5-10.5A8 8 0 0 0 20.5 14z",
    // Sliders.
    settings:
      "M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1M15 4v4M9 10v4M17 16v4",
  };

  export type IconName = keyof typeof paths;

  const colors: Partial<Record<IconName, string>> = {
    monitor: "accent", sun: "warn", moon: "violet",
    diagnostics: "rose", ecu: "violet", dashboards: "teal", logs: "warn", settings: "accent",
    obd: "rose", readiness: "good", systems: "teal", export: "accent",
    vehicle: "accent", tools: "warn", editor: "violet",
    live: "teal", faults: "warn", info: "accent", command: "violet",
    usb: "teal", bluetooth: "accent", wifi: "violet", ethernet: "warn", demo: "good",
    digital: "violet", list: "accent", layout: "teal", auto: "teal", fast: "accent", slow: "violet", ruler: "accent",
  };
</script>

<script lang="ts">
  let { name }: { name: IconName } = $props();
</script>

<svg
  viewBox="0 0 24 24"
  width="18"
  height="18"
  fill="none"
  color={colors[name] && `var(--${colors[name]})`}
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name]} />
</svg>
