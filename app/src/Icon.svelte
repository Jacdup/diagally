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
    // A calendar.
    logs: "M4 5h16v15H4zM4 10h16M8 3v4M16 3v4",
    // Wrench.
    tools:
      "M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z",
    // Sliders.
    settings:
      "M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1M15 4v4M9 10v4M17 16v4",
  };

  export type IconName = keyof typeof paths;
</script>

<script lang="ts">
  let { name }: { name: IconName } = $props();
</script>

<svg
  viewBox="0 0 24 24"
  width="18"
  height="18"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name]} />
</svg>
