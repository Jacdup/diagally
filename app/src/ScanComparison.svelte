<script lang="ts">
  import { faultState } from "./inspection";
  import { compare, coverageState, type SavedFault, type SavedScan, type ScanUnit } from "./scanHistory";
  import { s } from "./strings";

  let { scans, archived = false }: { scans: SavedScan[]; archived?: boolean } = $props();
  const labels = $derived(s.scanHistory);
  let later = $derived(scans.length - 1);
  let earlier = $derived(later - 1);
  const units = $derived(compare(scans[earlier], scans[later]));

  function stamp(index: number) {
    const scan = scans[index];
    const entry = labels.entry(index + 1, new Date(scan.time).toLocaleString());
    return scan.status === "partial" ? entry : entry + " · " + s.overview.statuses[scan.status];
  }

  function status(fault: SavedFault) {
    const values: string[] = fault.kinds?.map(kind => s.obd.kinds[kind]) ?? [];
    if (fault.fields) {
      const state = faultState(fault.fields);
      const raw = Object.entries(fault.fields).find(([key]) => /status/i.test(key))?.[1];
      if (state) values.push(s.inspection[state]);
      else if (raw) values.push(raw);
    }
    if (fault.failed) values.push(s.inspection.active);
    if (fault.status != null) values.push(s.obd.status + " " + fault.status.toString(16).toUpperCase().padStart(2, "0"));
    return values.join(", ") || s.inspection.unknown;
  }

  function readiness(name: string, value?: boolean) {
    if (value == null) return s.overview.unavailable;
    if (name === "lamp") return value ? s.diagnosticReport.lampOn : s.diagnosticReport.lampOff;
    return value ? s.obd.ready : s.obd.notReady;
  }

  const checkNames = $derived({
    stored: s.obd.services[3], pending: s.obd.services[7], permanent: s.obd.services[10],
    manufacturer: labels.manufacturer, enhanced: labels.enhanced, individual: labels.individual,
  });

  function coverage(unit: ScanUnit) {
    return Object.entries(unit.coverage).map(([check, result]) => {
      const text = result === "Skipped" ? labels.skipped : s.obd.availability[result];
      return checkNames[check as keyof typeof checkNames] + " · " + text;
    });
  }
</script>

{#snippet details(unit?: ScanUnit)}
  {#if unit}
    {#if unit.match}<strong>{unit.match === "unknown" ? s.overview.unidentified : s.vehicle[unit.match]}</strong>{/if}
    {#each coverage(unit) as line}<div>{line}</div>{/each}
    {#if unit.lamp !== undefined}
      <div>{s.diagnosticReport.faultLamp} · {readiness("lamp", unit.lamp ?? undefined)}</div>
    {/if}
    {#each unit.monitors ?? [] as monitor}
      <div>{s.obd.monitors[monitor.name] ?? monitor.name} · {readiness(monitor.name, monitor.ready)}</div>
    {/each}
  {:else}
    {s.overview.unavailable}
  {/if}
{/snippet}

{#if scans.length > 1}
  <div class="pair">
    <label class="field">{labels.earlier}
      <select bind:value={earlier}>
        {#each scans as _, i}
          {#if i < later}<option value={i}>{stamp(i)}</option>{/if}
        {/each}
      </select>
    </label>
    <label class="field">{labels.later}
      <select bind:value={later}>
        {#each scans as _, i}
          {#if i > 0}<option value={i}>{stamp(i)}</option>{/if}
        {/each}
      </select>
    </label>
  </div>
  <p class="muted">{labels.guide}</p>
{:else}
  <strong>{stamp(0)}</strong>
  {#if !archived}<p class="muted">{labels.first}</p>{/if}
{/if}

{#each units as unit, index}
  {@const changes = unit.readiness.filter(row => row.before !== row.after)}
  {@const coverage = coverageState(unit.after)}
  <section>
    <div class="toolbar">
      <h2>{unit.name || s.diagnosticReport.unnamedUnit(index + 1)}</h2>
      {#if unit.missing}<span class="tag warn">{labels.missing}</span>{/if}
    </div>
    <ul class="fault-rows">
      {#each unit.faults as row}
        <li class="row-plain">
          {#if row.change}
            <span class="tag" class:ok={row.change === "resolved"} class:warn={row.change === "indeterminate"}
              class:fail={row.change === "new" || row.change === "recurring"}>{labels[row.change]}</span>
          {/if}
          <strong>{row.code || labels.unknownCode}</strong>
          {#if row.before}<span>{status(row.before)}</span>{/if}
          {#if row.after && (!row.before || status(row.before) !== status(row.after))}
            {#if row.before}<span>→</span>{/if}
            <span>{status(row.after)}</span>
          {/if}
        </li>
      {:else}
        {#if coverage !== "partial"}
          <li class="row-plain">{coverage === "complete"
            ? s.diagnosticReport.noCodes : s.diagnosticReport.faultsUnavailable}</li>
        {/if}
      {/each}
    </ul>
    {#if earlier >= 0 && changes.length}
      <h3>{labels.changes}</h3>
      {#each changes as row}
        <div class="row-plain">
          <strong>{row.name === "lamp" ? s.diagnosticReport.faultLamp : s.obd.monitors[row.name] ?? row.name}</strong>
          <span>{readiness(row.name, row.before)} → {readiness(row.name, row.after)}</span>
        </div>
      {/each}
    {/if}
    <details>
      <summary>{labels.coverage}</summary>
      <div class="pair">
        {#if earlier >= 0}
          <div><h3>{labels.earlier}</h3>{@render details(unit.before)}</div>
        {/if}
        <div>{#if earlier >= 0}<h3>{labels.later}</h3>{/if}{@render details(unit.after)}</div>
      </div>
    </details>
  </section>
{:else}
  <p>{s.diagnosticReport.unavailable}</p>
{/each}

<style>
  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 19rem), 1fr));
    gap: 0 1rem;
  }
  section {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    margin: 1rem 0;
    padding: 1rem;
    overflow-wrap: anywhere;
  }
  h2 { font-size: 1.15rem; }
  h3 { font-size: 1rem; margin: .75rem 0 .25rem; }
  summary { cursor: pointer; color: var(--accent); }
  .row-plain { padding-left: 0; }
</style>
