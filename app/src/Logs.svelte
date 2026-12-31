<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { api, type Day, type ObdPid, type Trip } from "./api";
  import { confirm, report, say } from "./notice.svelte";
  import { operating, operations } from "./operations";
  import { s } from "./strings";
  import Dashboards from "./Dashboards.svelte";
  import Icon from "./Icon.svelte";
  import TripGraph from "./TripGraph.svelte";
  import { readingText, type Sample } from "./dashboards";
  import { tableIds, recordedIds, byCar, tripCsv, type TripRow } from "./trips";
  import { convert, summary, type Units } from "./units";

  let { units, read, connected, trip, starting, onselection, toggleRecording }: {
    units: Units;
    read: typeof api.obdRead;
    connected: boolean;
    trip?: Trip;
    starting: boolean;
    onselection: (pids: number[]) => void;
    toggleRecording: () => Promise<void>;
  } = $props();

  let graph = $state<{ id: number; unit: string; dayKey?: string; title: string }>();
  const labels = $derived(s.logs);
  const columns = $derived([labels.distance, labels.runtime, labels.average]);
  let days = $state.raw<Record<string, Day>>();
  const groups = $derived(byCar(days ?? {}));
  const expanded = new SvelteSet<string>();
  let failed = $state(false);
  let request = 0;

  async function refresh() {
    const id = ++request;
    try {
      const result = await api.history();
      if (id === request) {
        days = result;
        for (const source of expanded) {
          if (!groups.has(source)) expanded.delete(source);
        }
        failed = false;
      }
    } catch {
      if (id === request) failed = true;
    }
  }

  $effect(() => {
    void refresh();
    if (trip) {
      const timer = setInterval(refresh, 5000);
      return () => clearInterval(timer);
    }
  });

  const carName = (source: string) => !source ? labels.legacy
    : source === "demo" ? labels.demo
    : source.startsWith("vin:") ? s.utilities.vin + " " + source.slice(4)
    : labels.connection + " " + source;
  const figure = (measure: [number, string] | null, digits = 1) =>
    measure ? measure[0].toLocaleString(undefined, { maximumFractionDigits: digits }) + " " + measure[1] : "\u2014";
  const date = (day: string) => new Date(day + "T12:00").toLocaleDateString(undefined,
    { weekday: "short", day: "numeric", month: "short", year: "numeric" });

  function stats(row: TripRow) {
    const sum = summary(row.day, units);
    const time = row.day.engine_s;
    return [figure(sum.distance), time == null ? figure(null) : labels.duration(time), figure(sum.average)];
  }

  async function remove(row: TripRow, car: string) {
    if (!(await confirm(labels.confirmDelete(date(row.date), car), labels.remove))) return;
    try {
      await api.deleteDay(row.key);
      await refresh();
    } catch {
      report(labels.saveFailed);
    }
  }

  function display(id: number, raw: number | undefined, metric: string) {
    if (raw === undefined) return figure(null);
    const [value, unit] = convert(raw, metric, units);
    return (readingText(id, value, s.dashboards.states) + " " + unit).trim();
  }

  function measurements(ids: number[]) {
    return ids.flatMap((id) => {
      const fields = s.dashboards.states[id] ? ["last"] as const : ["min", "max", "last"] as const;
      return fields.map((field) => ({
        title: s.dashboards.pids[id] + " (" + labels[field] + ")",
        value(day: Day) {
          const sample = day.readings?.[id];
          if (!sample) return "\u2014";
          return display(id, sample[field], sample.unit);
        },
      }));
    });
  }

  async function save(source: string) {
    try {
      const rows = byCar(await api.history()).get(source);
      if (!rows) return;
      const extra = measurements(recordedIds(rows));
      const csv = tripCsv([labels.car, labels.date, ...columns, ...extra.map((m) => m.title)],
        carName(source), rows, (row) => [...stats(row), ...extra.map((m) => m.value(row.day))]);
      if (await api.saveTrips(csv)) say(labels.saved);
    } catch {
      report(labels.saveFailed);
    }
  }
</script>

<section class="panel">
  <div class="toolbar">
    <h2>{labels.trips}</h2>
    <span class="grow"></span>
    <button class:primary={!trip} class:danger={!!trip} disabled={!connected || $operating}
      onclick={() => operations.run(toggleRecording).catch(report)}>
      {starting ? labels.starting : trip ? labels.stop : labels.start}
    </button>
    {#if !connected}
      <span class="muted">{labels.connect}</span>
    {:else if trip}
      <span>{trip.demo ? labels.demo : trip.vin ?? labels.unknown}</span>
    {/if}
  </div>
  {#if connected}
    <Dashboards {read} {units} {onselection} logTable={table} />
  {:else}
    {@render table([], [], {}, () => {})}
  {/if}
</section>

{#snippet table(selected: ObdPid[], samples: Sample[], current: Record<number, number>, toggle: (id: number) => void)}
  {@const ids = tableIds(selected, groups, expanded)}
  {#if failed}<p class="problem">{labels.loadFailed}</p>{/if}
  {#if connected || groups.size}
    <!-- Let keyboard users scroll the columns with the arrow keys. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="table-wrap" role="region" aria-label={labels.trips} tabindex="0">
      <table class="days" aria-label={labels.trips}>
        {#if connected || expanded.size}
          <thead>
            <tr>
              <th scope="col">{labels.date}</th>
              {#each ids as id (id)}
                {@const name = s.dashboards.pids[id]}
                <th scope="col">
                  {name}
                  {#if selected.some((pid) => pid.id === id)}
                    <button class="icon" disabled={$operating} aria-label={s.dashboards.remove(name)}
                      title={s.dashboards.remove(name)} onclick={() => toggle(id)}><Icon name="close" /></button>
                  {/if}
                </th>
              {/each}
              {#each columns as name}<th scope="col">{name}</th>{/each}
              <th></th>
            </tr>
          </thead>
        {/if}
        {#if connected}
          <tbody class="now">
            <tr>
              <th scope="row">{labels.now}</th>
              {#each ids as id (id)}
                {@const pid = selected.find((p) => p.id === id)}
                <td>
                  {#if pid}
                    <button class="reading" title={labels.graph(s.dashboards.pids[id])}
                      onclick={() => graph = { id, unit: pid.unit, title: labels.preview }}>
                      {display(id, current[id], pid.unit)}
                    </button>
                  {:else}
                    {figure(null)}
                  {/if}
                </td>
              {/each}
              <td colspan={columns.length + 1}>{#if !selected.length}<span class="muted small">{labels.addHint}</span>{/if}</td>
            </tr>
          </tbody>
        {/if}
        {#each groups as [source, rows] (source)}
          {@const car = carName(source)}
          {@const open = expanded.has(source)}
          <tbody>
            <tr>
              <th scope="rowgroup" colspan={columns.length + ids.length + 2}>
                <div class="car">
                  <button class="toggle" aria-expanded={open}
                    onclick={() => open ? expanded.delete(source) : expanded.add(source)}>
                    <Icon name="back" />{car}
                  </button>
                  {#if !open && rows.some((row) => row.day.unsaved)}
                    <span class="problem small">{labels.unsaved}</span>
                  {/if}
                  <button onclick={() => save(source)}>{labels.export}</button>
                </div>
              </th>
            </tr>
            {#if open}
              {#each rows as row (row.key)}
                <tr>
                  <th scope="row">
                    {date(row.date)}
                    {#if row.day.unsaved}<div class="problem small">{labels.unsaved}</div>{/if}
                  </th>
                  {#each ids as id (id)}
                    {@const reading = row.day.readings?.[id]}
                    <td>
                      {#if reading}
                        <button class="reading" title={labels.graph(s.dashboards.pids[id])}
                          onclick={() => graph = { id, unit: reading.unit, dayKey: row.key, title: car + " \u00b7 " + date(row.date) }}>
                          {display(id, reading.last, reading.unit)}
                        </button>
                      {:else}
                        {figure(null)}
                      {/if}
                    </td>
                  {/each}
                  {#each stats(row) as value}<td>{value}</td>{/each}
                  <td><button class="danger" onclick={() => remove(row, car)}>{labels.remove}</button></td>
                </tr>
              {/each}
            {/if}
          </tbody>
        {/each}
      </table>
    </div>
  {/if}
  {#if days && !groups.size}<p class="muted">{labels.none}</p>{/if}
  {#if graph}
    <TripGraph {...graph} {samples} {units} recording={!!trip} onclose={() => (graph = undefined)} />
  {/if}
{/snippet}

<style>
  .days .now td:last-child { white-space: normal; text-align: left; }
  .now { background: var(--selected); }
  .car { display: flex; flex-wrap: wrap; gap: 0.75rem; align-items: center; }
  .toggle { font-weight: 600; border-color: transparent; background: transparent; padding-inline: 0.25rem; }
  .toggle :global(svg) { color: var(--accent); transform: rotate(180deg); }
  .toggle[aria-expanded="true"] :global(svg) { transform: rotate(-90deg); }
  .days .icon { vertical-align: middle; }
  .days th .problem { white-space: normal; max-width: 18rem; }
  .days .reading {
    color: var(--accent);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    background: transparent;
    border-color: transparent;
    text-decoration: underline;
    text-decoration-style: dotted;
    text-underline-offset: 4px;
  }
  .days .reading:hover { background: var(--selected); }
  .days thead th:not(:first-child) { white-space: normal; min-width: 7rem; }
  .days thead th:last-child { min-width: 0; }
</style>
