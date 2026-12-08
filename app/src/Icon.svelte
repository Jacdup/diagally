<script lang="ts">
  let { name }: { name: "back" | "settings" | "close" | "refresh" | "tools" } = $props();

  const paths = {
    back: "M15 18l-6-6 6-6",
    close: "M18 6L6 18M6 6l12 12",
    refresh: "M20 12a8 8 0 1 1-2.34-5.66M20 4v5h-5",
    // Wrench.
    tools:
      "M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z",
    // Sliders.
    settings:
      "M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1M15 4v4M9 10v4M17 16v4",
  };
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
