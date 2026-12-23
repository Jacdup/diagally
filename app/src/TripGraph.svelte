<script lang="ts">
  import { api, type TripPoint } from "./api";
  import { readingText, type Sample } from "./dashboards";
  import Dialog from "./Dialog.svelte";
  import { livePoints, moveCursor, nearest, plot } from "./series";
  import { s } from "./strings";
  import { convert, type Units } from "./units";

  let { id, unit, units, title, dayKey, samples, recording, onclose }: {
    id: number;
    unit: string;
    units: Units;
    title: string;
    dayKey?: string;
    samples: Sample[];
    recording: boolean;
    onclose: () => void;
  } = $props();

  let saved = $state.raw<TripPoint[]>();
  let failed = $state(false);
  let cursor = $state<number>();
  const points = $derived(dayKey ? saved : livePoints(samples, id));
  const chart = $derived(points?.length ? plot(points, !!s.dashboards.states[id]) : null);
  const index = $derived(points?.length ? cursor === undefined ? points.length - 1 : nearest(points, cursor) : 0);
  const point = $derived(points?.[index]);
  const time = (ms: number) => new Date(ms).toLocaleTimeString();
  function format(raw: number) {
    const [value, label] = convert(raw, unit, units);
    return (readingText(id, value, s.dashboards.states) + " " + label).trim();
  }

  $effect(() => {
    const key = dayKey;
    if (!key) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const repeat = recording;
    async function load(key: string) {
      try {
        const data = await api.tripSamples(key, id);
        if (active) { saved = data; failed = false; }
      } catch {
        if (active) failed = true;
      }
      if (active && repeat) timer = setTimeout(() => load(key), 5000);
    }
    void load(key);
    return () => { active = false; clearTimeout(timer); };
  });

  function inspect(event: PointerEvent) {
    if (!chart) return;
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    cursor = chart.first + (chart.last - chart.first) * (event.clientX - rect.left) / rect.width;
  }

  function navigate(event: KeyboardEvent) {
    if (!points) return;
    const next = moveCursor(points, index, event.key);
    if (next === undefined) return;
    event.preventDefault();
    cursor = next;
  }
</script>

<Dialog wide title={s.dashboards.pids[id]} {onclose}>
  <p class="muted">{title}</p>
  {#if failed}
    <p class="problem">{s.logs.loadFailed}</p>
  {:else if !points}
    <p>{s.logs.loading}</p>
  {:else if chart && point}
    <div class="readout">
      <strong>{format(point[1])}</strong>
      <span>{time(point[0])}</span>
    </div>
    <div class="chart">
      {#if !s.dashboards.states[id]}
        <div class="axis">
          <span>{format(chart.high)}</span>
          {#if chart.high !== chart.low}
            <span>{format((chart.high + chart.low) / 2)}</span>
            <span>{format(chart.low)}</span>
          {/if}
        </div>
      {/if}
      <div class="plot" role="slider" tabindex="0" aria-label={s.logs.time}
        aria-valuemin="0" aria-valuemax={points.length - 1} aria-valuenow={index}
        aria-valuetext={time(point[0]) + " " + format(point[1])}
        onkeydown={navigate} onpointermove={inspect} onpointerdown={inspect}>
        <svg viewBox="0 0 600 200" preserveAspectRatio="none" aria-hidden="true">
          <path class="grid" d="M0 6H600 M0 53H600 M0 100H600 M0 147H600 M0 194H600" />
          <path class="line" d={chart.path} />
          <path class="cursor" d={`M${chart.x(point[0])} 0v200`} />
        </svg>
        <span class="dot" style:left={chart.x(point[0]) / 6 + "%"} style:top={chart.y(point[1]) / 2 + "%"}></span>
      </div>
    </div>
    <div class="scale"><span>{time(chart.first)}</span><span>{time(chart.last)}</span></div>
    {#if points.length > 1}
      <p class="muted small">{s.logs.inspect}</p>
    {/if}
    {#if !s.dashboards.states[id]}
      <div class="summary">
        <span>{s.logs.min} <b>{format(chart.low)}</b></span>
        <span>{s.logs.max} <b>{format(chart.high)}</b></span>
        <span>{s.logs.last} <b>{format(points[points.length - 1][1])}</b></span>
      </div>
    {/if}
  {:else}
    <p>{s.logs.emptyGraph}</p>
  {/if}
</Dialog>

<style>
  .readout, .scale, .summary {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    font-variant-numeric: tabular-nums;
  }
  strong { font-size: 1.55rem; color: var(--accent); }
  .chart { display: flex; align-items: stretch; gap: 0.75rem; }
  .axis { display: flex; flex-direction: column; justify-content: space-between; text-align: right; font-size: 0.8rem; color: var(--muted); }
  .axis span:only-child { margin-block: auto; }
  .plot { flex: 1; min-width: 0; position: relative; cursor: crosshair; touch-action: pan-y; }
  svg { display: block; width: 100%; height: clamp(110px, 26vh, 220px); overflow: visible; }
  path { fill: none; vector-effect: non-scaling-stroke; }
  .grid { stroke: var(--border); }
  .line { stroke: var(--accent); stroke-linecap: round; stroke-linejoin: round; stroke-width: 2.5; }
  .cursor { stroke: var(--muted); stroke-dasharray: 4 3; }
  .dot {
    position: absolute;
    transform: translate(-50%, -50%);
    width: 11px;
    height: 11px;
    border: 2px solid var(--surface);
    border-radius: 50%;
    background: var(--accent);
  }
  .scale { color: var(--muted); font-size: 0.88rem; margin-top: -0.6rem; }
  .plot:focus-visible { outline: 2px solid var(--accent); outline-offset: 4px; }
</style>
