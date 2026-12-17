<script lang="ts">
  import { api } from "./api";
  import { s } from "./strings";
  import { summary, type Units } from "./units";

  let { units }: { units: Units } = $props();

  /** The days recorded, latest first. */
  const days = api.history().then((all) => Object.entries(all).sort(([a], [b]) => b.localeCompare(a)));

  const figure = (measure: [number, string] | null, digits = 1) =>
    measure ? `${measure[0].toLocaleString(undefined, { maximumFractionDigits: digits })} ${measure[1]}` : "—";
  // Noon, so that no time zone moves it to another day.
  const date = (day: string) =>
    new Date(`${day}T12:00`).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric" });
</script>

<section class="panel">
  <h2>{s.screens.logs}</h2>
  <p class="muted">{s.logs.intro}</p>
  {#await days then days}
    {#if days.length}
      <div class="table-wrap">
        <table class="days">
          <thead>
            <tr>
              <th scope="col">{s.logs.date}</th>
              <th scope="col">{s.logs.distance}</th>
              <th scope="col">{s.logs.driving}</th>
              <th scope="col">{s.logs.average}</th>
              <th scope="col">{s.logs.fuel}</th>
              <th scope="col">{s.logs.economy}</th>
              <th scope="col">{s.logs.top}</th>
            </tr>
          </thead>
          <tbody>
            {#each days as [day, driven] (day)}
              {@const [when, connection] = day.split("|")}
              {@const sum = summary(driven, units, !connection)}
              <tr>
                <th scope="row">
                  {date(when)}
                  <div class="small muted">
                    {#if !connection}{s.logs.legacy}
                    {:else if connection === "demo"}{s.logs.demo}
                    {:else}{s.logs.connection} {connection}{/if}
                  </div>
                  {#if connection && !sum.complete}<div class="small">{s.logs.partial}</div>{/if}
                </th>
                <td>{figure(sum.distance)}</td>
                <td>{sum.distance ? s.logs.duration(driven.driving_s) : figure(null)}</td>
                <td>{figure(sum.average, 0)}</td>
                <td>{figure(sum.fuel)}
                  {#if connection && sum.fuel}<div class="small">{driven.estimated_s ? s.logs.estimate : s.logs.measured}</div>{/if}</td>
                <td>{figure(sum.economy)}</td>
                <td>{figure(sum.top, 0)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <p>{s.logs.none}</p>
    {/if}
  {:catch error}
    <p class="problem">{String(error)}</p>
  {/await}
</section>
