<script lang="ts">
  import { getContext, onMount } from "svelte";
  import { api, type Card, type VehicleInformation } from "./api";
  import { collect, identifyForReport, reportVin } from "./diagnosticReport";
  import DiagnosticReport from "./DiagnosticReport.svelte";
  import { FaultScans } from "./faults";
  import Icon from "./Icon.svelte";
  import { operations, operating } from "./operations";
  import { summarize, type Snapshot } from "./overview";
  import { historyKey, recordScan } from "./scanHistory";
  import { saveOverviewScans, saveScan } from "./scanStorage";
  import ScanHistory from "./ScanHistory.svelte";
  import ScanProgress from "./ScanProgress.svelte";
  import { s } from "./strings";
  import { carLabel, identify, type VehicleProfile } from "./vehicleProfiles";

  let { adapter, cards, inventory, hasDatabase, profile = $bindable(), ondiagnostics }: {
    profile: VehicleProfile | undefined;
    adapter: string;
    cards: Card[];
    inventory: number;
    hasDatabase: boolean;
    ondiagnostics: (tab: "obd" | "ecu" | "readiness") => void;
  } = $props();

  const scans = getContext<FaultScans>(FaultScans);
  const labels = $derived(s.overview);
  let data = $state.raw<Snapshot>({ ecus: [] });
  let info = $state.raw<VehicleInformation>();
  let voltage = $state<number | null>();
  let supply = $state<number>();
  let exporting = $state(false);
  let history = $state.raw<VehicleProfile>();
  let saveFailedFor = $state<string>();
  let saving = $state(false);
  let progress = $state("");
  let unit = $state<{ done: number; total: number }>();
  let controller: AbortController | undefined;
  let cancelled = $state(false);
  let revision = 0;
  const battery = $derived(voltage ?? supply);
  const result = $derived(summarize(data, info));
  const vin = $derived(info && reportVin(info));
  const demo = $derived(adapter === "Simulator");
  const vehicle = $derived(historyKey(profile, demo));

  onMount(() => {
    void refresh();
    return () => { revision++; controller?.abort(); };
  });

  async function refresh(current = ++revision, signal?: AbortSignal) {
    info = undefined;
    voltage = supply = undefined;
    const snapshot = await scans.snapshot(cards);
    signal?.throwIfAborted();
    if (current !== revision) return;
    data = snapshot;
    const reading = await api.batteryVoltage().catch(() => null);
    signal?.throwIfAborted();
    if (current !== revision) return;
    voltage = reading;
    // Only use a vehicle reading after discovery. A control unit's supply
    // can differ from the voltage at the adapter.
    if (reading == null && snapshot.obd) {
      const sample = await api.obdRead([0x42]).catch(() => undefined);
      signal?.throwIfAborted();
      if (current !== revision) return;
      supply = sample?.values[0x42];
    }
    if (signal) progress = s.diagnosticReport.readingIdentification;
    const scan = !signal && scans.recentScan(cards);
    const identity = scan ? scan.identification : await identifyForReport(api.vehicleInformation);
    signal?.throwIfAborted();
    if (current !== revision) return;
    info = identity;
    profile = identify(vin ?? { value: null, conflicts: [] }, demo, localStorage, profile);
  }

  async function scan() {
    const current = ++revision;
    controller = new AbortController();
    const { signal } = controller;
    cancelled = false;
    saveFailedFor = undefined;
    scans.reset();
    data = { ecus: [] };
    info = undefined;
    voltage = supply = undefined;
    progress = s.faults.reading;
    try {
      const reading = await collect({
        obdFaults: () => scans.scanObd(api.obdFaults),
        obdReadiness: () => scans.scanReadiness(api.obdReadiness),
        readEcuFaults: (card) => scans.ecu(card, () => api.readEcuFaults(card), true),
      }, cards, (card, index, total) => {
        unit = { done: index - 1, total };
        progress = labels.checkUnit(card.name, index, total);
      }, signal);
      if (current !== revision) return;
      unit = undefined;
      progress = labels.supplyCheck;
      await refresh(current, signal);
      progress = "";
      if (current !== revision) return;
      if (result.status !== "failed") scans.completedScan(reading, info);
      const key = vehicle;
      if (!$saveOverviewScans || !key) return;
      try {
        saving = true;
        await saveScan(recordScan(key, reading, result.status, info));
      } catch {
        saveFailedFor = key;
      }
    } catch (error) {
      if (current !== revision) return;
      if (!signal.aborted) throw error;
      scans.reset();
      data = await scans.snapshot(cards);
      voltage = supply = undefined;
    } finally {
      unit = undefined;
      saving = false;
      progress = "";
    }
  }
</script>

{#if vehicle && history === profile}
  <ScanHistory {vehicle} name={carLabel(profile?.choice)} onback={() => history = undefined} />
{:else if exporting}
  <DiagnosticReport {cards} {inventory} {demo} onclose={() => { saveFailedFor = undefined; cancelled = false; exporting = false; void refresh(); }} />
{:else}
  <section class="panel">
    <div class="toolbar">
      <h1>{s.screens.overview}</h1>
      <span class="grow"></span>
      <button class="primary" disabled={$operating} onclick={() => operations.run(scan)}>
        <Icon name="diagnostics" />{data.attempted ? s.vehicle.rescan : s.vehicle.scan}
      </button>
      <button disabled={$operating} onclick={() => { revision++; exporting = true; }}><Icon name="export" />{labels.save}</button>
      {#if vehicle}
        <button disabled={$operating} onclick={() => history = profile}>{s.scanHistory.title}</button>
      {/if}
    </div>
    {#if progress}
      <ScanProgress label={progress} done={unit?.done} total={unit?.total}
        stopping={cancelled} cancel={() => { cancelled = true; controller?.abort(); }} />
    {:else if saving}
      <p role="status">{labels.saving}</p>
    {:else if cancelled}
      <p role="status">{s.vehicle.cancelled}</p>
    {:else}
      <div class="status" role="status">
        {#if result.status !== "partial"}
          <span class="tag" class:fail={result.status === "failed"}
            class:ok={result.status === "complete"}>{labels.statuses[result.status]}</span>
        {/if}
        {#if result.status === "failed"}{labels.retry}{/if}
        {#if vehicle && !$saveOverviewScans}
          <span class="small muted">{s.scanHistory.paused}</span>
        {:else if profile?.unconfirmed && $saveOverviewScans}
          <span class="small muted">{s.scanHistory.confirm}</span>
        {:else if vehicle && saveFailedFor === vehicle}
          <span class="small problem">{s.scanHistory.failed}</span>
        {/if}
      </div>
    {/if}
    <div class="results">
      <button disabled={$operating} onclick={() => ondiagnostics("obd")}>
        <Icon name="faults" />{labels.standard}
        <strong class:missing={result.standard == null} class:negative={!!result.standard} class:positive={result.standard === 0}>
          {result.standard == null ? labels.unavailable : s.faults.count(result.standard)}
        </strong>
        {#if data.time}<small>{data.time.toLocaleString()}</small>{/if}
      </button>
      <button disabled={$operating} onclick={() => ondiagnostics("readiness")}>
        <Icon name="readiness" />{s.diagnostics.tabs.readiness}
        <strong class:missing={!result.monitors.total}
          class:positive={!!result.monitors.total && result.monitors.ready === result.monitors.total}
          class:problem={result.monitors.ready < result.monitors.total}>
          {result.monitors.total ? labels.monitors(result.monitors.ready, result.monitors.total) : labels.unavailable}
        </strong>
        {#if data.readinessTime}<small>{data.readinessTime.toLocaleString()}</small>{/if}
      </button>
    </div>

    <dl class="identity">
      <div><dt>{labels.vehicle}</dt><dd class:problem={!!vin?.conflicts.length} class:missing={!vin?.value && !vin?.conflicts.length}>
        {vin?.conflicts.length ? labels.conflicting : vin?.provisional
          ? s.diagnosticReport.provisionalVin(vin.provisional) : vin?.value ?? labels.unknown}
      </dd></div>
      <div><dt>{labels.adapter}</dt><dd>{demo ? s.connect.modes.demo : s.connectedTo(adapter)}</dd></div>
      <div><dt>{voltage == null && supply != null ? labels.supply : labels.battery}</dt>
        <dd class:missing={battery == null}>
          {#if battery != null}
            {labels.volts(battery)} <span class="muted small">{labels.voltUnit}</span>
          {:else}
            {labels.unavailable}
          {/if}
        </dd>
      </div>
      <div><dt>{labels.last}</dt><dd class:missing={!data.time}>{data.time?.toLocaleString() ?? (data.attempted ? labels.unavailable : labels.statuses.unscanned)}</dd></div>
    </dl>

    <div class="toolbar">
      <h2>{labels.units}</h2>
      {#if result.total}
        <span class="muted">{labels.identified} <strong>{result.identified}</strong></span>
        <span class="muted" class:problem={!!result.unidentified}>{labels.unidentified} <strong>{result.unidentified}</strong></span>
      {/if}
      <span class="grow"></span>
      <button disabled={$operating} onclick={() => ondiagnostics("ecu")}>{cards.length ? s.diagnostics.tabs.ecu : labels.more}</button>
    </div>
    {#if !hasDatabase && !cards.length}<p class="muted small">{s.database.need}</p>{/if}
    <ul class="fault-rows">
      {#each result.units as row}
        <li>
          <span>{row.card.name}</span>
          {#if row.card.matched !== "exact"}<span class="tag warn">{labels.unidentified}</span>{/if}
          <span class="grow"></span>
          {#if row.time}<small>{row.time.toLocaleString()}</small>{/if}
          <strong class:problem={row.complete === false} class:missing={row.complete !== false && row.faults == null}
            class:negative={row.complete !== false && !!row.faults} class:positive={row.faults === 0}>{row.complete === false ? s.ecuFaults.incomplete
            : row.faults == null ? labels.unavailable : s.faults.count(row.faults)}</strong>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .identity, .results {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
    gap: 1rem;
    margin: 1.25rem 0;
  }
  .identity {
    padding: 1.25rem;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  dt { font-size: .9rem; color: var(--muted); }
  dd { margin: .35rem 0 0; font-weight: 600; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .results button {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    justify-items: start;
    text-align: start;
    padding: 1rem 1.25rem;
    white-space: normal;
    border-color: var(--border);
    row-gap: .2rem;
  }
  .results button::after {
    content: "";
    grid-area: 1 / 3 / 4;
    width: .55rem;
    height: .55rem;
    border: solid var(--muted);
    border-width: 2px 2px 0 0;
    transform: rotate(45deg);
  }
  .results strong { grid-column: 2; font-size: 1.5rem; font-variant-numeric: tabular-nums; }
  .results .missing { font-size: 1.1rem; }
  @media (max-width: 520px) {
    .results { gap: .6rem; margin-block: .8rem; }
    .results button { padding: .65rem .9rem; }
    .identity { padding: .9rem; gap: .75rem; }
  }
  small { grid-column: 2; color: var(--muted); }
  .status, li { display: flex; align-items: center; flex-wrap: wrap; gap: .75rem; }
  .status:empty { display: none; }
  li { padding: .75rem 0; }
</style>
