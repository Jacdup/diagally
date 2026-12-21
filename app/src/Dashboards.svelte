<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api, type Manufacturer, type ManufacturerSelection, type ObdPid } from "./api";
  import Segmented from "./Segmented.svelte";
  import { operating } from "./operations";
  import { readingText, defaultGauges, availableGauges, savedGauges, savedStyle, trendSeconds, type Sample } from "./dashboards";
  import { interrupted, sample, visibleSample, type Live } from "./live";
  import { s } from "./strings";
  import { convert, type Units } from "./units";
  import Gauge from "./Gauge.svelte";
  import Icon from "./Icon.svelte";

  let { units, read, mode = "gauges", locked = false }: {
    units: Units;
    read: typeof api.obdRead;
    mode?: "gauges" | "live" | "logValues";
    locked?: boolean;
  } = $props();

  // Each screen has its own saved selection.
  const key = untrack(() => mode);
  let search = $state("");

  /** The values the engine supports; null until it has said. */
  let pids = $state.raw<ObdPid[] | null>(null);
  /** Why the engine couldn't be found. */
  let failed = $state("");
  /** The gauges chosen, in order; kept for other cars where this one lacks some. */
  let chosen = $state.raw(savedGauges(localStorage.getItem(key), key === "logValues" ? [] : defaultGauges));
  let style = $state(savedStyle(localStorage.getItem("dashboardStyle")));
  let samples = $state.raw<Sample[]>([]);
  $effect(() => localStorage.setItem("dashboardStyle", style));

  let live = $state.raw<Live>({ reading: null, last: null, error: "" });
  let now = $state(Date.now());
  const visible = $derived(visibleSample(live, now));
  /** The value picked to add a gauge for. */
  let adding = $state("");
  /** While the screen is shown. */
  let shown = true;

  $effect(() => localStorage.setItem(key, JSON.stringify(chosen)));

  const gauges = $derived(availableGauges(chosen, pids ?? []));
  const addable = $derived(pids?.filter((pid) => !chosen.includes(pid.id)
    && name(pid.id).toLocaleLowerCase().includes(search.trim().toLocaleLowerCase()))
    .sort((a,b) => name(a.id).localeCompare(name(b.id))) ?? []);

  // The first value left to add is the one picked, until another is.
  $effect(() => {
    if (!addable.some((pid) => String(pid.id) === adding)) adding = String(addable[0]?.id ?? "");
  });
  function name(id: number) { return s.dashboards.pids[id] ?? s.dashboards.unavailable; }
  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  /** A gauge's value and range in the user's units. */
  function inUnits(pid: ObdPid) {
    const [min, unit] = convert(pid.min, pid.unit, units);
    const [max] = convert(pid.max, pid.unit, units);
    const read = visible.reading?.values[pid.id];
    return { unit, min, max, value: read === undefined ? null : convert(read, pid.unit, units)[0] };
  }

  let manufacturers = $state.raw<Manufacturer[]>([]);
  let manufacturer = $state<Manufacturer | "">("");
  let manufacturerGeneration = 0;

  async function discover(selection?: ManufacturerSelection) {
    const supported = await api.obdPids(selection);
    pids = supported.pids;
    manufacturers = supported.manufacturers;
    manufacturerGeneration = supported.generation;
    if (manufacturer && !manufacturers.includes(manufacturer)) manufacturer = "";
    return supported.generation;
  }

  function useManufacturer() {
    if (manufacturer) start({ manufacturer, generation: manufacturerGeneration });
  }

  const hasPids = $derived(Boolean(pids?.length));

  /** Discover once, then poll while the dashboard is open. */
  async function start(selection?: ManufacturerSelection) {
    pids = null;
    failed = "";
    let generation: number;
    try {
      generation = await discover(selection);
    } catch {
      failed = s.dashboards.paused;
      return;
    }
    while (shown && hasPids) {
      if ($operating || !gauges.length) { await pause(250); continue; }
      try {
        const reading = await read(gauges.map((pid) => pid.id));
        if (!shown) break;
        if (generation !== reading.generation) {
          if (mode === "gauges") samples = [];
          live = interrupted(live, s.dashboards.finding);
          generation = await discover();
          continue;
        }
        const time = Date.now();
        samples = [
          ...samples.filter((point) => point.time >= time - trendSeconds * 1000),
          { time, values: reading.values },
        ];
        live = sample(reading, time);
      } catch {
        if (!shown) break;
        samples = [];
        live = interrupted(live, s.dashboards.paused);
        await pause(1000);
        if (!shown) break;
        // A replacement may reject every PID selected on the previous car.
        try {
          generation = await discover();
        } catch {
          live = interrupted(live, s.dashboards.none);
        }
      }
      await pause(250);
    }
  }

  function add() {
    if (adding) chosen = [...chosen, Number(adding)];
    search = "";
  }

  onMount(() => {
    start();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => {
      shown = false;
      clearInterval(timer);
    };
  });
</script>

<section class="panel">
  {#if mode === "gauges"}
    <div class="toolbar">
      <h2>{s.screens.dashboards}</h2>
      <span class="grow"></span>
      <Segmented label={s.dashboards.style} options={s.dashboards.styles} bind:value={style} />
    </div>
  {:else if mode === "logValues"}
    <p class="muted">{locked ? s.logs.locked : s.logs.choose}</p>
  {/if}
  {#if failed}
    <p class="problem">{failed}</p>
    <button onclick={() => start()}>{s.connect.refresh}</button>
  {:else if !pids}
    <p class="muted">{s.dashboards.finding}</p>
  {:else if !pids.length}
    {#if manufacturers.length}
      <div class="toolbar">
        <label class="field inline">
          <span>{s.dashboards.manufacturer}</span>
          <select bind:value={manufacturer}>
            <option value="" disabled>{s.dashboards.chooseManufacturer}</option>
            {#each manufacturers as option (option)}
              <option value={option}>{s.dashboards.manufacturers[option]}</option>
            {/each}
          </select>
        </label>
        <button class="primary" disabled={!manufacturer} onclick={useManufacturer}>{s.dashboards.loadGauges}</button>
      </div>
    {:else}
      <p class="muted">{s.dashboards.none}</p>
    {/if}
  {:else}
    <div class="toolbar">
      {#if !locked}
        <input type="search" bind:value={search} placeholder={s.dashboards.filter} aria-label={s.dashboards.filter} />
        <label class="field inline">
          <span>{s.dashboards.value}</span>
          <select bind:value={adding} disabled={!addable.length}>
            {#each addable as pid (pid.id)}
              <option value={String(pid.id)}>{name(pid.id)}</option>
            {/each}
          </select>
        </label>
        <button class="primary" onclick={add} disabled={!addable.length || $operating}>{s.dashboards.add}</button>
      {/if}
      {#if visible.reading}
        {@const reading = visible.reading}
        {#if reading.missing.length}
          <span class="problem small">{s.dashboards.missing(reading.missing.map(name).join(", "))}</span>
        {/if}
      {/if}
    </div>
    {#if live.error || (live.last !== null && !visible.reading)}
      <p class="problem" role="status">
        {live.error || s.dashboards.paused}
        {#if live.last !== null}{s.dashboards.age(Math.max(0, Math.floor((now - live.last) / 1000)))}{/if}
      </p>
    {/if}
    {#if mode !== "gauges"}
      <table>
        <tbody>
          {#each gauges as pid (pid.id)}
            {@const measure = inUnits(pid)}
            <tr>
              <th scope="row">{name(pid.id)}</th>
              <td>{measure.value === null ? s.dashboards.unavailable : readingText(pid.id, measure.value, s.dashboards.states)} {measure.unit}</td>
              {#if !locked}
                <td><button class="icon" disabled={$operating} aria-label={s.dashboards.remove(name(pid.id))}
                  onclick={() => (chosen = chosen.filter((id) => id !== pid.id))}><Icon name="close" /></button></td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
      {#if !gauges.length && mode === "live"}<p class="muted">{s.dashboards.emptyLive}</p>{/if}
    {:else}
      <div class="gauges" class:digital={style === "digital"}>
        {#each gauges as pid (pid.id)}
          {@const dial = style === "instruments" && (pid.id === 12 || pid.id === 13)}
          <div class="instrument" class:dial>
            <Gauge label={name(pid.id)} id={pid.id} {dial} {samples} digital={style === "digital"} {...inUnits(pid)} />
            <button
              class="icon"
              aria-label={s.dashboards.remove(name(pid.id))}
              title={s.dashboards.remove(name(pid.id))}
              onclick={() => (chosen = chosen.filter((id) => id !== pid.id))}
            >
              <Icon name="close" />
            </button>
          </div>
        {:else}
          <p class="muted">{s.dashboards.empty}</p>
        {/each}
      </div>
    {/if}
  {/if}
</section>

<style>
  select { min-width: 0; max-width: min(54vw, 34rem); }
  td { font-variant-numeric: tabular-nums; }
  .gauges {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    container-type: inline-size;
  }

  .instrument {
    position: relative;
    flex: 1 1 calc(25% - 9px);
    min-width: min(100%, 184px);
    border-radius: 16px;
    overflow: hidden;
    background: linear-gradient(150deg, #1c2a3c, #101926 75%);
    box-shadow: inset 0 0 0 1px #ffffff12, 0 3px 8px #08172718;
    color: #f6faff;
  }

  .digital .instrument {
    flex-basis: calc(33.333% - 8px);
    min-width: min(100%, 230px);
  }

  .instrument.dial {
    flex-basis: calc(50% - 6px);
    min-width: min(100%, 275px);
    order: -1;
  }

  @container (max-width: 775px) {
    .instrument:not(.dial) {
      flex-basis: calc(50% - 6px);
    }
  }

  .instrument .icon {
    position: absolute;
    top: 6px;
    right: 6px;
    color: #a4b5ca;
    display: grid;
    place-items: center;
  }

  .instrument .icon:hover:not(:disabled) {
    background: #ffffff18;
    color: white;
  }
</style>
