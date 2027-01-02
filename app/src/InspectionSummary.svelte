<script lang="ts">
  import type { InspectionCounters } from "./api";
  import type { Diagnostics } from "./diagnosticReport";
  import { conditionReadings, inspectionSummary, measured } from "./inspection";
  import { s } from "./strings";

  let { data, counters, vinCount, conflict, unitName }: {
    data: Diagnostics;
    counters?: InspectionCounters;
    vinCount: number | undefined;
    conflict: boolean;
    unitName: (id: string) => string;
  } = $props();
  const t = $derived(s.inspection);
  const summary = $derived(inspectionSummary(data, counters));
  const { trip, spread, states, readiness } = $derived(summary);
  const readings = $derived(conditionReadings(summary.units, counters));
  const dated = $derived(summary.units.filter((row) => row.manufactured || row.programmed));
  const statuses = ["active", "previous", "intermittent", "unknown"] as const;

  function measurement(value: number | null | undefined, unit: string) {
    return value == null ? t.unavailable : measured(value, unit);
  }
</script>

{#snippet row(label: string, value: string, tone = "")}
  <tr><th scope="row">{label}</th><td class={tone}>{value}</td></tr>
{/snippet}

{#snippet event(label: string, key: keyof typeof summary.negatives)}
  {@const negatives = summary.negatives[key]}
  {#if summary[key]}
    {@render row(label, key === "deployed" ? t.deployed : t.recorded, "alert")}
  {:else}
    {@render row(label, t.unavailable)}
  {/if}
  {#each negatives as field}
    {@render row(field, t.noEvent)}
  {/each}
{/snippet}

<h2>{t.overview}</h2>
<table class="report-table">
  <tbody>
    {#if summary.meterConflict}
      {@render row(t.mileageCheck, t.meterConflict, "review")}
    {:else if spread == null}
      {@render row(t.mileageCheck, t.mileageSingle)}
    {:else}
      {@render row(t.mileageCheck, spread ? t.difference(spread) : t.mileageMatch, spread ? "review" : "match")}
    {/if}
    {#if conflict}
      {@render row(t.vinCheck, s.diagnosticReport.vinConflict, "alert")}
    {:else if vinCount === undefined}
      {@render row(t.vinCheck, s.diagnosticReport.incompleteVinCheck, "review")}
    {:else}
      {@render row(t.vinCheck, vinCount > 1 ? t.vinMatch : t.vinSingle, vinCount > 1 ? "match" : "")}
    {/if}
    {@render event(t.crash, "crash")}
    {@render event(t.airbag, "deployed")}
    {@render event(t.pretensioner, "pretensioner")}
    {@render row(t.reset, measurement(summary.sinceClear, "km"))}
    {@render row(t.warmups, measurement(summary.warmups, ""))}
    {@render row(t.readiness, readiness.total ? t.ready(readiness.ready, readiness.total) : t.unavailable,
      readiness.ready < readiness.total ? "review" : "")}
    {@render row(t.coverage, data.ecus.length ? t.checked(summary.checked, data.ecus.length) : t.noScan)}
    {@render row(t.faults, summary.faults || !summary.incomplete ? t.records(summary.faults) : t.unavailable,
      states.active ? "alert" : "")}
    {#if summary.faults}
      {@render row(t.breakdown, statuses.filter((key) => states[key]).map((key) => `${t[key]} (${states[key]})`).join(" · "))}
    {/if}
  </tbody>
</table>

<h2>{t.heading}</h2>
<table class="report-table">
  <tbody>
    {@render row(t.mileage, measurement(summary.mileage, "km"))}
    {@render row(t.starts, measurement(summary.starts, ""))}
    {#if counters?.ignition_cycles}
      {@render row([t.cycles, unitName(counters.ignition_cycles.ecu)].join(" · "), measured(counters.ignition_cycles.value, ""))}
    {/if}
    {@render row(t.trip, trip ? `${t.distance(trip.km)} · ${t.basis[trip.basis]}` : t.unavailable)}
    {@render row(t.hours, measurement(summary.hours, "h"))}
    {@render row(t.speed, measurement(summary.speed, "km/h"))}
  </tbody>
</table>
{#if summary.odometers.length > 1}
  <h3>{t.odometers}</h3>
  <table class="report-table">
    <tbody>
      {#each summary.odometers as meter}
        {@const source = meter.standard ? t.standardMeter : t.scannedMeter}
        {@render row([meter.name || unitName(meter.ecu), source].join(" · "), measured(meter.km, "km"))}
      {/each}
    </tbody>
  </table>
{/if}

<h2>{t.condition}</h2>
{#if readings.length}
  <table class="report-table">
    <tbody>
      {#each readings as item}
        {@const parts = [t.measurements[item.kind], item.cylinder && t.cylinder(item.cylinder), item.name]}
        {@render row(parts.filter(Boolean).join(" · "), measured(item.value, item.unit))}
      {/each}
    </tbody>
  </table>
{:else}
  <p>{t.unavailable}</p>
{/if}

{#if dated.length || counters?.since_programming_km != null}
  <h2>{t.programming}</h2>
  {#if counters?.since_programming_km != null}
    <p>{t.sinceProgramming} · {t.distance(counters.since_programming_km)}</p>
  {/if}
  {#if dated.length}
    <table class="report-table">
      <thead>
        <tr><th>{s.diagnosticReport.controlUnit}</th><th>{t.manufactured}</th><th>{t.programmed}</th></tr>
      </thead>
      <tbody>
        {#each dated as unit}
          <tr><td>{unit.name}</td><td>{unit.manufactured ?? t.unavailable}</td><td>{unit.programmed ?? t.unavailable}</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
{/if}
