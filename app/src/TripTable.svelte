<script lang="ts">
  import { s } from "./strings";
  import { recordedIds, totals, visibleDays, type TripColumn, type TripRow } from "./trips";
  import { summary } from "./units";

  let { car, rows, hidden, toggle, date, stats, display, graph, remove }: {
    car: string;
    rows: TripRow[];
    hidden: ReadonlySet<TripColumn>;
    toggle: (column: TripColumn) => void;
    date: (day: string) => string;
    stats: (row: TripRow) => string[];
    display: (id: number, raw: number, unit: string) => string;
    graph: (row: TripRow, id: number, unit: string) => void;
    remove: (row: TripRow, car: string) => void;
  } = $props();

  const labels = $derived(s.logs);
  const columns = $derived([...totals, ...recordedIds(rows)]);
  const visible = $derived(columns.filter(column => !hidden.has(column)));
  let filter = $state("");
  let sort = $state<TripColumn | "date">("date");
  let descending = $state(true);
  const active = $derived(sort !== "date" && !visible.includes(sort) ? "date" : sort);
  const reversed = $derived(active === sort ? descending : true);
  const days = $derived(visibleDays(rows, filter, date, value, reversed));

  function name(column: TripColumn | "date") {
    return typeof column === "number" ? s.dashboards.pids[column] ?? s.dashboards.unavailable : labels[column];
  }

  function value({ day, date }: TripRow) {
    switch (active) {
      case "date": return date;
      case "runtime": return day.engine_s;
      case "distance": return day.distance_tenths_km;
      case "average": return summary(day, "metric").average?.[0];
      default: return day.readings?.[active]?.last;
    }
  }

  function order(column: TripColumn | "date") {
    descending = active === column ? !reversed : column === "date";
    sort = column;
  }
</script>

<div class="tools">
  <input type="search" bind:value={filter} placeholder={labels.filter} aria-label={labels.filter} />
  <details>
    <summary>{labels.columns}</summary>
    <div class="options">
      {#each columns as column (column)}
        <label class="check">
          <input type="checkbox" checked={!hidden.has(column)} onchange={() => toggle(column)} />
          {name(column)}
        </label>
      {/each}
    </div>
  </details>
</div>

{#if days.length}
  <!-- The scroll region needs focus for keyboard access to wide histories. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="table-wrap" role="region" aria-label={car} tabindex="0">
    <table class="days" aria-label={car}>
      <thead>
        <tr>
          {#each ["date" as const, ...visible] as column (column)}
            <th scope="col" aria-sort={active === column ? reversed ? "descending" : "ascending" : undefined}>
              <button onclick={() => order(column)}>
                {name(column)}{#if active === column}<span aria-hidden="true">{reversed ? " ↓" : " ↑"}</span>{/if}
              </button>
            </th>
          {/each}
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each days as row (row.key)}
          {@const values = stats(row)}
          <tr>
            <th scope="row">
              {date(row.date)}
              {#if row.day.unsaved}<div class="problem small">{labels.unsaved}</div>{/if}
            </th>
            {#each visible as column (column)}
              <td>
                {#if typeof column === "number"}
                  {@const reading = row.day.readings?.[column]}
                  {#if reading}
                    <button class="reading" title={labels.graph(name(column))}
                      onclick={() => graph(row, column, reading.unit)}>{display(column, reading.last, reading.unit)}</button>
                  {:else}
                    <span class="muted" title={s.overview.unavailable}>—</span>
                  {/if}
                {:else}
                  {values[totals.indexOf(column)]}
                {/if}
              </td>
            {/each}
            <td><button class="danger" onclick={() => remove(row, car)}>{labels.remove}</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{:else}
  <p class="muted" role="status">{labels.noDates}</p>
{/if}

<style>
  .tools, .options { display: flex; flex-wrap: wrap; gap: .6rem 1rem; align-items: baseline; }
  .tools { margin-block: .75rem; }
  input[type="search"] { width: min(100%, 14rem); }
  details[open] { flex-basis: 100%; }
  summary { color: var(--accent); cursor: pointer; }
  .options { padding-block: .75rem; }
  thead th:not(:first-child, :last-child) { white-space: normal; min-width: 7rem; }
  thead button { color: inherit; background: transparent; border: none; text-align: inherit; padding: .4rem; }
  th[aria-sort] button { color: var(--accent); }
  th .problem { white-space: normal; max-width: 18rem; }
</style>
