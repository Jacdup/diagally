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
