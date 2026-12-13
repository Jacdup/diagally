<script lang="ts">
  /** One value against its range: an arc that fills from `min` to `max`, and the figure. */
  let {
    label,
    value,
    unit,
    min,
    max,
  }: { label: string; value: number | null; unit: string; min: number; max: number } = $props();

  // 270°, from bottom left round to bottom right, about the centre (60, 60).
  const arc = "M26.06 93.94A48 48 0 1 1 93.94 93.94";
  const fraction = $derived(value === null ? 0 : Math.min(1, Math.max(0, (value - min) / (max - min))));
  const figure = $derived(
    value === null ? "—" : value.toLocaleString(undefined, { maximumFractionDigits: Math.abs(value) < 100 ? 1 : 0 }),
  );
</script>

<div
  class="gauge"
  role="meter"
  aria-label={label}
  aria-valuemin={min}
  aria-valuemax={max}
  aria-valuenow={value ?? undefined}
  aria-valuetext={value === null ? undefined : `${figure} ${unit}`}
>
  <div class="dial">
    <svg viewBox="0 6 120 94" aria-hidden="true">
      <path class="track" d={arc} />
      {#if fraction > 0}
        <path class="fill" d={arc} pathLength="100" stroke-dasharray="{fraction * 100} 100" />
      {/if}
    </svg>
    <span class="reading">
      <strong>{figure}</strong>
      <span class="muted small">{unit}</span>
    </span>
  </div>
  <span class="label">{label}</span>
</div>
