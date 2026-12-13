<script lang="ts">
  import { onMount } from "svelte";
  import { api, type ObdPid } from "./api";
  import { savedGauges } from "./dashboards";
  import { report } from "./notice.svelte";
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
  let values = $state.raw<Record<number, number>>({});
  /** Why the last reading isn't in Logs. */
  let unrecorded = $state<string | null>(null);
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
    const read = values[pid.id];
    return { unit, min, max, value: read === undefined ? null : convert(read, pid.unit, units)[0] };
  }

  /** Finds the engine's values, then reads the gauges' over and over while shown. */
  async function start() {
    failed = "";
    try {
      pids = await api.obdPids();
    } catch (error) {
      failed = String(error);
      return;
    }
    // After an error, such as the adapter unplugged, it says so once and keeps trying.
    let failing = false;
    while (shown) {
      try {
        const reading = await api.obdRead(gauges.map((pid) => pid.id));
        if (!shown) break;
        values = reading.values;
        unrecorded = reading.problem;
        failing = false;
      } catch (error) {
        if (shown && !failing) report(error);
        failing = true;
        await pause(1000);
      }
      await pause(250);
    }
  }

  function add() {
    if (adding) chosen = [...chosen, Number(adding)];
  }

  onMount(() => {
    start();
    return () => (shown = false);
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
      <span class={unrecorded ? "problem small" : "muted small"}>
        {unrecorded ? s.dashboards.notRecorded(unrecorded) : s.dashboards.recording}
      </span>
    </div>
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
