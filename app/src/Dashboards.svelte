<script lang="ts">
  import { onMount } from "svelte";
  import { api, type ObdPid } from "./api";
  import { savedGauges } from "./dashboards";
  import { interrupted, sample, visibleSample, type Live } from "./live";
  import { s } from "./strings";
  import { convert, type Units } from "./units";
  import Gauge from "./Gauge.svelte";
  import Icon from "./Icon.svelte";

  let { units }: { units: Units } = $props();

  /** The values the engine supports; null until it has said. */
  let pids = $state.raw<ObdPid[] | null>(null);
  /** Why the engine couldn't be found. */
  let failed = $state("");
  /** The gauges chosen, in order; kept for other cars where this one lacks some. */
  let chosen = $state.raw(savedGauges(localStorage.getItem("gauges")));
  let live = $state.raw<Live>({ reading: null, last: null, error: "" });
  let now = $state(Date.now());
  const visible = $derived(visibleSample(live, now));
  /** The value picked to add a gauge for. */
  let adding = $state("");
  /** While the screen is shown. */
  let shown = true;

  $effect(() => localStorage.setItem("gauges", JSON.stringify(chosen)));

  const gauges = $derived(chosen.flatMap((id) => pids?.filter((pid) => pid.id === id) ?? []));
  const addable = $derived(pids?.filter((pid) => !chosen.includes(pid.id)) ?? []);

  // The first value left to add is the one picked, until another is.
  $effect(() => {
    if (!addable.some((pid) => String(pid.id) === adding)) adding = String(addable[0]?.id ?? "");
  });
  const name = (id: number) => (s.dashboards.pids as Record<number, string | undefined>)[id] ?? `PID ${id}`;
  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  /** A gauge's value and range in the user's units. */
  function inUnits(pid: ObdPid) {
    const [min, unit] = convert(pid.min, pid.unit, units);
    const [max] = convert(pid.max, pid.unit, units);
    const read = visible.reading?.values[pid.id];
    return { unit, min, max, value: read === undefined ? null : convert(read, pid.unit, units)[0] };
  }

  /** Finds the engine's values, then reads the gauges' over and over while shown. */
  async function start() {
    failed = "";
    let generation: number;
    try {
      const supported = await api.obdPids();
      pids = supported.pids;
      generation = supported.generation;
    } catch (error) {
      failed = String(error);
      return;
    }
    while (shown && pids.length) {
      try {
        const reading = await api.obdRead(gauges.map((pid) => pid.id));
        if (!shown) break;
        if (generation !== reading.generation) {
          live = interrupted(live, s.dashboards.finding);
          const supported = await api.obdPids();
          pids = supported.pids;
          generation = supported.generation;
          continue;
        }
        live = sample(reading, Date.now());
      } catch (error) {
        if (!shown) break;
        live = interrupted(live, error);
        await pause(1000);
        if (!shown) break;
        // A replacement may reject every PID selected on the previous car.
        try {
          const supported = await api.obdPids();
          pids = supported.pids;
          generation = supported.generation;
        } catch (discoveryError) {
          live = interrupted(live, discoveryError);
        }
      }
      await pause(250);
    }
  }

  function add() {
    if (adding) chosen = [...chosen, Number(adding)];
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
  <h2>{s.screens.dashboards}</h2>
  {#if failed}
    <p class="problem">{failed}</p>
    <button onclick={start}>{s.connect.refresh}</button>
  {:else if !pids}
    <p class="muted">{s.dashboards.finding}</p>
  {:else if !pids.length}
    <p class="muted">{s.dashboards.none}</p>
  {:else}
    <div class="toolbar">
      <label class="field inline">
        <span>{s.dashboards.value}</span>
        <select bind:value={adding} disabled={!addable.length}>
          {#each addable as pid (pid.id)}
            <option value={String(pid.id)}>{name(pid.id)}</option>
          {/each}
        </select>
      </label>
      <button onclick={add} disabled={!addable.length}>{s.dashboards.add}</button>
      {#if visible.reading}
        {@const reading = visible.reading}
        <span class={reading.problem ? "problem small" : "muted small"}>
          {reading.problem ? s.dashboards.notRecorded(reading.problem) : reading.demo ? s.logs.demo : s.dashboards.recording}
        </span>
        {#if reading.missing.length}
          <span class="problem small">{s.dashboards.missing(reading.missing.map(name).join(", "))}</span>
        {/if}
      {/if}
    </div>
    {#if live.error || (live.last !== null && !visible.reading)}
      <p class="problem" role="status">
        {s.dashboards.paused} {live.error}
        {#if live.last !== null}{s.dashboards.age(Math.max(0, Math.floor((now - live.last) / 1000)))}{/if}
      </p>
    {/if}
    <div class="gauges">
      {#each gauges as pid (pid.id)}
        <div class="gauge-card">
          <Gauge label={name(pid.id)} {...inUnits(pid)} />
          <button
            class="icon"
            aria-label={s.dashboards.remove(name(pid.id))}
            title={s.dashboards.remove(name(pid.id))}
            onclick={() => (chosen = chosen.filter((id) => id !== pid.id))}
          >
            <Icon name="close" />
          </button>
        </div>
      {/each}
    </div>
  {/if}
</section>
