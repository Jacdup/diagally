<script lang="ts">
  import Icon, { type IconName } from "./Icon.svelte";
  import { readingText, dialScale, trendPath, trendSeconds, type Sample } from "./dashboards";
  import { s } from "./strings";

  let { id, label, value, unit, min, max, dial, digital, samples }: {
    id: number;
    label: string;
    value: number | null;
    unit: string;
    min: number;
    max: number;
    dial: boolean;
    digital: boolean;
    samples: Sample[];
  } = $props();

  const icons: Record<number, IconName> = {
    4: "engine", 5: "temperature", 12: "engine", 13: "dashboards", 15: "air",
    16: "air", 47: "fuel", 66: "battery", 70: "temperature", 92: "temperature",
  };
  const scale = $derived(dialScale(id, max));
  const limit = $derived(dial ? scale.max : max);
  const fraction = $derived(value === null ? 0 : Math.min(1, Math.max(0, (value - min) / (limit - min))));
  const figure = $derived(value === null ? "\u2014" : readingText(id, value, s.dashboards.states));
  const angle = (position: number) => -130 + 260 * position;
  const arc = "M-112.61 94.49 A147 147 0 1 1 112.61 94.49";
  const gradient = $props.id();
</script>

<div class="face" class:large={dial} class:absent={value === null}>
  <div class="caption">
    <Icon name={icons[id] ?? "signal"} />
    {label}
  </div>
  {#if dial}
    <svg class="cluster" viewBox="-170 -162 340 274" role="img"
      aria-label={[label, value === null ? s.dashboards.unavailable : figure + " " + unit].join(" ")}>
      <defs>
        <linearGradient id={gradient} x1="0" y1="1" x2="0" y2="0">
          <stop stop-color="var(--ink)" stop-opacity=".55" />
          <stop offset="1" stop-color="var(--ink)" />
        </linearGradient>
      </defs>
      <path d={arc} class="rim" transform="scale(1.063)" />
      <path d={arc} class="track" />
      <path d={arc} class="progress-arc" pathLength="100" stroke={"url(#" + gradient + ")"}
        stroke-dasharray="{fraction * 100} 100" />
      {#each Array(scale.steps * 5 + 1) as _, i}
        {@const major = i % 5 === 0}
        {@const rotation = angle(i / (scale.steps * 5))}
        <g transform="rotate({rotation})">
          <line y1="-136" y2={major ? -122 : -130} stroke={major ? "#e8f2ff" : "#798ba3"} stroke-width={major ? 2 : 1} />
          {#if major}
            <text class="number" transform="translate(0 -105) rotate({-rotation})">
              {i / 5 * (scale.max / scale.steps) / scale.divisor}
            </text>
          {/if}
        </g>
      {/each}
      {#if value !== null}
        <g class="pointer" style:transform={"rotate(" + angle(fraction) + "deg)"}>
          <path d="M-6 -155 L0 -127 L6 -155 Z" fill="white" />
        </g>
      {/if}
      <circle r="81" fill="#0a111c" stroke="#304157" />
      <circle r="77" fill="none" stroke="#1a293b" />
      <text class="digits" class:compact={figure.length > 4} y="4">{figure}</text>
      <text class="unit" y="34">{unit}</text>
      {#if scale.divisor > 1}
        <text class="number" y="98">{s.dashboards.thousands}</text>
      {/if}
    </svg>
  {:else}
    <div class="figure" class:long={figure.length > 8} aria-label={value === null ? s.dashboards.unavailable : undefined}>
      {figure} <span>{unit}</span>
    </div>
    {#if digital && !s.dashboards.states[id]}
      <svg class="trend" viewBox="0 0 300 48" preserveAspectRatio="none" aria-hidden="true">
        <path d="M0 4H300 M0 24H300 M0 44H300" stroke="#354456" stroke-dasharray="3 4" />
        {#if value !== null}
          <path d={trendPath(samples, id)} fill="none" stroke="var(--ink)" stroke-width="2"
            stroke-linejoin="round" vector-effect="non-scaling-stroke" />
        {/if}
      </svg>
      <span class="period">{s.dashboards.trend(trendSeconds)}</span>
    {:else if [4, 17, 47].includes(id)}
      <div class="level" aria-hidden="true"><div style:width={fraction * 100 + "%"}></div></div>
    {/if}
  {/if}
</div>

<style>
  .face {
    --ink: #68dcff;
    height: 100%;
    padding: 16px;
    font-variant-numeric: tabular-nums;
    background: radial-gradient(ellipse at top left, color-mix(in srgb, var(--ink) 8%, transparent), transparent 70%);
  }

  .caption {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-right: 30px;
    font-size: 1rem;
    font-weight: 600;
    overflow-wrap: anywhere;
    color: #e1ebf8;
  }

  .caption :global(svg) {
    flex: none;
    color: var(--ink);
  }

  /* Keep the values aligned when a neighbouring caption wraps. */
  .face:not(.large) .caption { min-height: 2.9em; align-items: flex-start; }

  .large {
    background: radial-gradient(ellipse at 50% 78%, color-mix(in srgb, var(--ink) 13%, #0b1320), transparent 72%);
  }

  .cluster {
    display: block;
    width: min(100%, 404px);
    margin: -4px auto 0;
    text-anchor: middle;
  }

  .rim, .track, .progress-arc {
    fill: none;
    stroke-width: 8;
  }

  .rim {
    stroke: #54647a;
    stroke-width: 1;
  }

  .track { stroke: #354559; }
  .number { fill: #dfebfa; font-size: 14px; font-weight: 500; dominant-baseline: central; }
  .digits { fill: #fff; font-size: 50px; font-weight: 650; letter-spacing: -2px; }
  .digits.compact { font-size: 42px; }
  .unit { fill: var(--ink); font-size: 17px; font-weight: 600; }

  .figure {
    display: flex;
    flex-wrap: wrap;
    overflow-wrap: anywhere;
    gap: 8px;
    align-items: baseline;
    margin: 10px 0;
    font-size: clamp(2rem, 4cqw, 3rem);
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -.035em;
  }

  .long { font-size: 1.25rem; overflow-wrap: anywhere; }
  .figure span { font-size: 1rem; color: var(--ink); letter-spacing: normal; }
  .absent { --ink: #b1c0d4; }
  .absent .digits, .absent .figure { color: var(--ink); fill: var(--ink); }
  .trend { display: block; width: 100%; height: 48px; }
  .period { display: block; text-align: right; color: #acbdd1; font-size: .8rem; }
  .level {
    background: #354559;
    height: 7px;
    mask-image: repeating-linear-gradient(to right, black 0 4%, transparent 4% 5%);
  }
  .level div { background: var(--ink); height: 100%; }

  @media (prefers-reduced-motion: no-preference) {
    .pointer { transition: transform 180ms linear; }
    .progress-arc { transition: stroke-dasharray 180ms linear; }
    .level div { transition: width 180ms linear; }
  }
</style>
