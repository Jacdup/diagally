<script lang="ts">
  import { api, type Day, type Trip } from "./api";
  import { confirm, report, say } from "./notice.svelte";
  import { operating, operations } from "./operations";
  import { s } from "./strings";
  import Dashboards from "./Dashboards.svelte";
  import { readingText } from "./dashboards";
  import { recordedIds, byCar, tripCsv, type TripRow } from "./trips";
  import { convert, summary, type Units } from "./units";

  let { units, read, connected, trip, starting, toggleRecording }: {
    units: Units;
    read: typeof api.obdRead;
    connected: boolean;
    trip?: Trip;
    starting: boolean;
    toggleRecording: () => Promise<void>;
  } = $props();

  let choosing = $state(false);
  const labels = s.logs;
  const columns = [labels.distance, labels.runtime, labels.average];
  let days = $state.raw<Record<string, Day>>();
  let failed = $state(false);
  let request = 0;

  async function refresh() {
    const id = ++request;
    try {
      const result = await api.history();
      if (id === request) {
        days = result;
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

  function measurements(ids: number[]) {
    return ids.flatMap((id) => {
      const fields = s.dashboards.states[id] ? ["last"] as const : ["min", "max", "last"] as const;
      return fields.map((field) => ({
        title: s.dashboards.pids[id] + " (" + labels[field] + ")",
        value(day: Day) {
          const sample = day.readings?.[id];
          if (!sample) return "\u2014";
          const [value, unit] = convert(sample[field], sample.unit, units);
          return (readingText(id, value, s.dashboards.states) + " " + unit).trim();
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

<nav class="tabs" aria-label={s.screens.logs}>
  <button aria-current={!choosing} disabled={$operating} onclick={() => choosing = false}>{labels.trips}</button>
  <button aria-current={choosing} disabled={!connected || $operating} onclick={() => choosing = true}>{labels.values}</button>
</nav>
<section class="panel">
  <div class="toolbar">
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
  {#if choosing && connected}
    <Dashboards {read} {units} mode="logValues" locked={!!trip} />
  {:else}
    <p class="muted small">{labels.basis}</p>
    {#if failed}
      <p class="problem">{labels.loadFailed}</p>
    {:else if days}
      {#each byCar(days) as [source, rows] (source)}
        {@const car = carName(source)}
        {@const extra = measurements(recordedIds(rows))}
        <div class="toolbar">
          <h2>{car}</h2>
          <span class="grow"></span>
          <button onclick={() => save(source)}>{labels.export}</button>
        </div>
        <div class="table-wrap">
          <table class="days" aria-label={car}>
            <thead>
              <tr>
                <th scope="col">{labels.date}</th>
                {#each columns as name}<th scope="col">{name}</th>{/each}
                {#each extra as metric}<th scope="col">{metric.title}</th>{/each}
                <th></th>
              </tr>
            </thead>
            <tbody>
              {#each rows as row (row.key)}
                <tr>
                  <th scope="row">
                    {date(row.date)}
                  </th>
                  {#each stats(row) as value}<td>{value}</td>{/each}
                  {#each extra as metric}<td>{metric.value(row.day)}</td>{/each}
                  <td><button class="danger" onclick={() => remove(row, car)}>{labels.remove}</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <p>{labels.none}</p>
      {/each}
    {/if}
  {/if}
</section>
