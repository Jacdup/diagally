<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import TripTable from "./TripTable.svelte";
  import { api, type Day, type ObdPid, type Trip } from "./api";
  import { confirm, report, say } from "./notice.svelte";
  import { operating, operations } from "./operations";
  import { s } from "./strings";
  import Dashboards from "./Dashboards.svelte";
  import Icon from "./Icon.svelte";
  import TripGraph from "./TripGraph.svelte";
  import { readingText, type Sample } from "./dashboards";
  import { hiddenColumns, totals, type TripColumn, recordedIds, byCar, tripCsv, type TripRow } from "./trips";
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
  const columns = $derived(totals.map(key => labels[key]));
  let days = $state.raw<Record<string, Day>>();
  const groups = $derived(byCar(days ?? {}));
  const expanded = new SvelteSet<string>();
  const hidden = new SvelteSet(hiddenColumns(localStorage.getItem("hiddenTripColumns")));
  let stopping = $state(false);
  async function record() {
    stopping = !!trip;
    try {
      await toggleRecording();
    } finally {
      stopping = false;
    }
  }

  function toggleColumn(column: TripColumn) {
    if (hidden.has(column)) hidden.delete(column);
    else hidden.add(column);
    try {
      localStorage.setItem("hiddenTripColumns", JSON.stringify([...hidden]));
    } catch {
      report(labels.columnError);
    }
  }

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
    <h1>{s.screens.logs}</h1>
    <span class="grow"></span>
    <button class:primary={!trip} class:danger={!!trip} disabled={!connected || $operating}
      onclick={() => operations.run(record).catch(report)}>
      {stopping ? labels.stopping : starting ? labels.starting : trip ? labels.stop : labels.start}
    </button>
    {#if !connected}
      <span class="muted">{labels.connect}</span>
    {:else if trip}
      <span>{trip.demo ? labels.demo : trip.vin ?? labels.unknown}</span>
    {/if}
  </div>
  {#if starting || stopping}
    <progress aria-label={starting ? labels.starting : labels.stopping}></progress>
  {/if}
  {#if connected}
    <Dashboards {read} {units} {onselection} logTable={table} />
  {:else}
    {@render table([], [], {}, () => {})}
  {/if}
</section>

{#snippet table(selected: ObdPid[], samples: Sample[], current: Record<number, number>, toggle: (id: number) => void)}
  {#if connected && selected.length}
    <table class="days now" aria-label={labels.now}>
      <thead>
        <tr><th scope="col">{labels.reading}</th><th scope="col">{labels.now}</th><th></th></tr>
      </thead>
      <tbody>
        {#each selected as pid (pid.id)}
          {@const name = s.dashboards.pids[pid.id]}
          <tr>
            <th scope="row">{name}</th>
            <td>
              <button class="reading" class:missing={current[pid.id] == null} title={labels.graph(name)}
                onclick={() => graph = { id: pid.id, unit: pid.unit, title: labels.preview }}>
                {display(pid.id, current[pid.id], pid.unit)}
              </button>
            </td>
            <td>
              <button class="icon" disabled={$operating} aria-label={s.dashboards.remove(name)}
                title={s.dashboards.remove(name)} onclick={() => toggle(pid.id)}><Icon name="close" /></button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else if connected}
    <p class="muted">{labels.addHint}</p>
  {/if}
  {#if connected || groups.size}<h2>{labels.trips}</h2>{/if}
  {#if failed}
    <p class="problem" role="alert">{labels.loadFailed}</p>
    <button onclick={refresh}>{s.connect.refresh}</button>
  {:else if !days}
    <p class="muted" role="status">{labels.waiting}</p>
  {:else if !groups.size && connected}
    <p class="muted">{trip ? labels.waitingForTrip : labels.none}</p>
  {/if}
  {#each groups as [source, rows] (source)}
    {@const car = carName(source)}
    {@const open = expanded.has(source)}
    <section class="history">
      <div class="car">
        <button class="toggle" aria-expanded={open}
          onclick={() => open ? expanded.delete(source) : expanded.add(source)}>
          <Icon name="back" />{car}
        </button>
        {#if rows.some((row) => row.day.unsaved)}
          <span class="problem small">{labels.unsaved}</span>
        {/if}
        <button onclick={() => save(source)}>{labels.export}</button>
      </div>
      {#if open}
        <TripTable {car} {rows} {hidden} {date} {stats} {display} {remove} toggle={toggleColumn}
          graph={(row, id, unit) => graph = { id, unit, dayKey: row.key, title: car + " · " + date(row.date) }} />
      {/if}
    </section>
  {/each}
  {#if graph}
    <TripGraph {...graph} {samples} {units} recording={!!trip} onclose={() => (graph = undefined)} />
  {/if}
{/snippet}

<style>
  h2 { margin-top: 1.75rem; }
  .days.now :is(th, td) { white-space: normal; overflow-wrap: anywhere; padding: .4rem .6rem; }
  .now td:last-child { width: 3rem; }
  .now th[scope="row"] { font-weight: 500; }
  .history { padding-block: .65rem; border-bottom: 1px solid var(--border); }
  .car { display: flex; flex-wrap: wrap; gap: 0.75rem; align-items: center; justify-content: space-between; }
  .toggle {
    font-weight: 600;
    border-color: transparent;
    background: transparent;
    padding-inline: 0.25rem;
    white-space: normal;
    overflow-wrap: anywhere;
    text-align: start;
  }
  .toggle :global(svg) { color: var(--accent); transform: rotate(180deg); flex: none; }
  .toggle[aria-expanded="true"] :global(svg) { transform: rotate(-90deg); }
</style>
