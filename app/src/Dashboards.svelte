<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { api, type Manufacturer, type ManufacturerSelection, type ObdPid } from "./api";
  import SearchDropdown from "./SearchDropdown.svelte";
  import Segmented from "./Segmented.svelte";
  import { operating } from "./operations";
  import { defaultGauges, availableGauges, savedGauges, savedStyle, suggestedReadings, trendSeconds, type Sample } from "./dashboards";
  import { chooseGauges, dashboardProfile, gaugeKey, type VehicleProfile } from "./vehicleProfiles";
  import { report } from "./notice.svelte";
  import { identifyForReport, reportVin } from "./diagnosticReport";
  import { interrupted, sample, visibleSample, type Live } from "./live";
  import { s } from "./strings";
  import { convert, type Units } from "./units";
  import Gauge from "./Gauge.svelte";
  import Icon from "./Icon.svelte";

  let { units, read, logTable, onselection, profile = $bindable(), demo }: {
    profile?: VehicleProfile;
    demo?: boolean;
    units: Units;
    read: typeof api.obdRead;
    logTable?: Snippet<[ObdPid[], Sample[], Record<number, number>, (id: number) => void]>;
    onselection?: (pids: number[]) => void;
  } = $props();

  let search = $state("");

  /** The values the engine supports; null until it has said. */
  let pids = $state.raw<ObdPid[] | null>(null);
  /** Why the engine couldn't be found. */
  let failed = $state("");
  // The old shared gauges are a read-only starting point for new profiles.
  const defaults = savedGauges(localStorage.getItem("gauges"), defaultGauges);
  let chosen = $derived.by(() => {
    if (logTable) return savedGauges(localStorage.getItem("logValues"), []);
    const key = gaugeKey(profile);
    return key ? savedGauges(localStorage.getItem(key), defaults) : profile?.gauges ?? defaults;
  });
  let style = $state(savedStyle(localStorage.getItem("dashboardStyle")));
  let samples = $state.raw<Sample[]>([]);
  $effect(() => localStorage.setItem("dashboardStyle", style));

  let live = $state.raw<Live>({ reading: null, last: null, error: "" });
  let now = $state(Date.now());
  const visible = $derived(visibleSample(live, now));
  /** While the screen is shown. */
  let shown = true;

  const gauges = $derived(availableGauges(chosen, pids ?? []));
  const suggestions = $derived(search.trim() ? [] : suggestedReadings(pids ?? [], chosen));
  const addable = $derived(pids?.filter((pid) => !chosen.includes(pid.id)
    && !suggestions.includes(pid)
    && name(pid.id).toLocaleLowerCase().includes(search.trim().toLocaleLowerCase()))
    .sort((a,b) => name(a.id).localeCompare(name(b.id))) ?? []);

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
  const make = $derived((profile?.choice ?? profile?.hint)?.make.toLowerCase());
  let manufacturer = $derived<Manufacturer | "">(manufacturers.find(option => option.toLowerCase() === make) ?? "");
  let manufacturerGeneration: number | undefined;

  async function discover(selection?: ManufacturerSelection) {
    const supported = await api.obdPids(selection);
    if (shown && !logTable) {
      if (manufacturerGeneration !== supported.generation) {
        pids = null;
        samples = [];
        live = { reading: null, last: null, error: "" };
      }
      const previous = profile;
      const current = await dashboardProfile(previous, manufacturerGeneration, supported.generation,
        !!demo, localStorage, async () => {
          const info = await identifyForReport(api.vehicleInformation);
          return info && reportVin(info);
        });
      if (!shown) return supported.generation;
      // A ribbon choice made during the first read supersedes the initial suggestion.
      if (profile === previous || manufacturerGeneration !== undefined) profile = current;
    }
    pids = supported.pids;
    manufacturers = supported.manufacturers;
    manufacturerGeneration = supported.generation;
    return supported.generation;
  }

  function useManufacturer() {
    if (manufacturer && manufacturerGeneration !== undefined) start({ manufacturer, generation: manufacturerGeneration });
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
          samples = [];
          live = interrupted(live, s.dashboards.finding);
          generation = await discover();
          continue;
        }
        const time = Date.now();
        samples = [
          ...samples.filter((point) => point.time >= time - (logTable ? 300 : trendSeconds) * 1000),
          { time, values: reading.values },
        ];
        live = sample(reading, time);
      } catch {
        if (!shown) break;
        live = interrupted(live, s.dashboards.paused);
        await pause(1000);
        if (!shown) break;
        // A replacement may reject every PID selected on the previous car.
        try {
          const next = await discover();
          if (next !== generation) samples = [];
          generation = next;
        } catch {
          live = interrupted(live, s.dashboards.none);
        }
      }
      await pause(logTable ? 1000 : 250);
    }
  }

  function toggle(id: number) {
    if ($operating) return;
    chosen = chosen.includes(id) ? chosen.filter((v) => v !== id) : [...chosen, id];
    try {
      if (logTable) localStorage.setItem("logValues", JSON.stringify(chosen));
      else if (profile) profile = chooseGauges(profile, chosen, localStorage);
    } catch {
      report(s.vehicleProfile.failed);
    }
    onselection?.(availableGauges(chosen, pids ?? []).map((pid) => pid.id));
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
  {#if !logTable}
    <div class="toolbar">
      <h1>{s.screens.dashboards}</h1>
      <span class="grow"></span>
      <Segmented label={s.dashboards.style} options={s.dashboards.styles}
        icons={{ instruments: "dashboards", digital: "digital" }}
        bind:value={style} />
    </div>
  {/if}
  {#if failed}
    <p class="problem">{failed}</p>
    <button onclick={() => start()}>{s.connect.refresh}</button>
  {:else if !pids}
    <div class="progress" role="status">
      <progress aria-label={s.dashboards.finding}></progress>{s.dashboards.finding}
    </div>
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
      <button onclick={() => start()}>{s.connect.refresh}</button>
    {/if}
  {:else}
    <div class="toolbar">
      <SearchDropdown label={s.dashboards.addValue} placeholder={s.dashboards.filter}
        bind:search disabled={$operating || !pids.some((pid) => !chosen.includes(pid.id))}>
        {#snippet children(close)}
          {#if suggestions.length}
            <p class="muted small">{s.vehicleProfile.readings}</p>
            {#each suggestions as pid (pid.id)}
              <button onclick={() => { close(); toggle(pid.id); }}>{name(pid.id)}</button>
            {/each}
            {#if addable.length}<p class="muted small">{s.vehicleProfile.other}</p>{/if}
          {/if}
          {#each addable as pid (pid.id)}
            <button onclick={() => { close(); toggle(pid.id); }}>{name(pid.id)}</button>
          {:else}
            {#if !suggestions.length}<p class="muted small" role="status">{s.live.noneFound}</p>{/if}
          {/each}
        {/snippet}
      </SearchDropdown>
      {#if visible.reading}
        {@const reading = visible.reading}
        {#if reading.missing.length}
          <span class="muted small">{s.dashboards.missing(reading.missing.map(name).join(", "))}</span>
        {/if}
      {/if}
    </div>
    {#if live.error || (live.last !== null && !visible.reading)}
      <p class="problem" role="status">
        {live.error || s.dashboards.paused}
        {#if live.last !== null}{s.dashboards.age(Math.max(0, Math.floor((now - live.last) / 1000)))}{/if}
      </p>
    {/if}
    {#if !logTable}
      <div class="gauges" class:digital={style === "digital"}>
        {#each gauges as pid (pid.id)}
          {@const dial = style === "instruments" && (pid.id === 12 || pid.id === 13)}
          <div class="instrument" class:dial>
            <Gauge label={name(pid.id)} id={pid.id} {dial} {samples} digital={style === "digital"} {...inUnits(pid)} />
            <button
              class="icon"
              aria-label={s.dashboards.remove(name(pid.id))}
              title={s.dashboards.remove(name(pid.id))}
              onclick={() => toggle(pid.id)}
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
  {#if logTable}{@render logTable(gauges, samples, visible.reading?.values ?? {}, toggle)}{/if}
</section>

<style>
  select { min-width: 0; max-width: min(54vw, 34rem); }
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
    border-radius: 12px;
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
    color: #c1d0e2;
    display: grid;
    place-items: center;
  }

  .instrument .icon:hover:not(:disabled) {
    background: #ffffff18;
    color: white;
  }
  .instrument .icon:focus-visible { outline-color: white; }
</style>
