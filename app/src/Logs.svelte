<script lang="ts">
  import { api, type Day, type Trip } from "./api";
  import { confirm, report, say } from "./notice.svelte";
  import { operating, operations } from "./operations";
  import { s } from "./strings";
  import { byCar, tripCsv, type TripRow } from "./trips";
  import { summary, type Units } from "./units";

  let { units, connected, trip, starting, toggleRecording }: {
    units: Units;
    connected: boolean;
    trip?: Trip;
    starting: boolean;
    toggleRecording: () => Promise<void>;
  } = $props();

  const labels = s.logs;
  const columns = [labels.distance, labels.driving, labels.average, labels.fuel, labels.economy, labels.top];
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

  function stats(row: TripRow, source: string) {
    const sum = summary(row.day, units, !source);
    const notes = [];
    if (source && !sum.complete) notes.push(labels.partial);
    if (source && sum.fuel) notes.push(row.day.estimated_s ? labels.estimate : labels.measured);
    return {
      values: [figure(sum.distance), sum.distance ? labels.duration(row.day.driving_s) : figure(null),
        figure(sum.average, 0), figure(sum.fuel), figure(sum.economy), figure(sum.top, 0)],
      notes: notes.join(" / "),
    };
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

  async function save(source: string) {
    try {
      const rows = byCar(await api.history()).get(source);
      if (!rows) return;
      const csv = tripCsv([labels.car, labels.date, ...columns, labels.notes], carName(source), rows, (row) => {
        const { values, notes } = stats(row, source);
        return [...values, notes];
      });
      if (await api.saveTrips(csv)) say(labels.saved);
    } catch {
      report(labels.saveFailed);
    }
  }
</script>

<nav class="tabs" aria-label={s.screens.logs}>
  <button aria-current="true">{labels.trips}</button>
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
  {#if failed}
    <p class="problem">{labels.loadFailed}</p>
  {:else if days}
    {#each byCar(days) as [source, rows] (source)}
      {@const car = carName(source)}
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
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each rows as row (row.key)}
              {@const { values, notes } = stats(row, source)}
              <tr>
                <th scope="row">
                  {date(row.date)}
                  {#if notes}<div class="small muted">{notes}</div>{/if}
                </th>
                {#each values as value}<td>{value}</td>{/each}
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
</section>
