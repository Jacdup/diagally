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
  import { saveScan } from "./scanStorage";
  import ScanHistory from "./ScanHistory.svelte";
  import ScanProgress from "./ScanProgress.svelte";
  import { s } from "./strings";
  import { identify, type VehicleProfile } from "./vehicleProfiles";

  let { adapter, cards, inventory, profile = $bindable(), ondiagnostics, onlive }: {
    profile: VehicleProfile | undefined;
    adapter: string;
    cards: Card[];
    inventory: number;
    ondiagnostics: (tab: "obd" | "ecu" | "readiness") => void;
    onlive: () => void;
  } = $props();

  const scans = getContext<FaultScans>(FaultScans);
  const labels = $derived(s.overview);
  let data = $state.raw<Snapshot>({ ecus: [] });
  let info = $state.raw<VehicleInformation>();
  let voltage = $state<number | null>();
  let supply = $state<number>();
  let exporting = $state(false);
  let history = $state(false);
  let saved = $state<"failed" | "saved" | "unidentified">();
  let progress = $state("");
  let controller: AbortController | undefined;
  let cancelled = $state(false);
  let revision = 0;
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
    const identity = await identifyForReport(api.vehicleInformation);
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
    saved = undefined;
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
      }, cards, card => progress = s.diagnostics.reading(card.name), signal);
      if (current !== revision) return;
      progress = s.diagnosticReport.readingIdentification;
      await refresh(current, signal);
      progress = "";
      if (current !== revision || !profile) return;
      if (!vehicle) {
        saved = "unidentified";
        return;
      }
      try {
        await saveScan(recordScan(vehicle, reading, result.status, info));
        saved = "saved";
      } catch {
        saved = "failed";
      }
    } catch (error) {
      if (current !== revision) return;
      if (!signal.aborted) throw error;
      scans.reset();
      data = await scans.snapshot(cards);
      voltage = supply = undefined;
    } finally {
      progress = "";
    }
  }
</script>

{#if history}
  <ScanHistory {vehicle} connected onback={() => history = false} />
{:else if exporting}
  <DiagnosticReport {cards} {inventory} {demo} onclose={() => { saved = undefined; cancelled = false; exporting = false; void refresh(); }} />
{:else}
  <section class="panel">
    <div class="toolbar">
      <h1>{s.screens.overview}</h1>
      {#if demo}<span class="tag warn">{s.connect.modes.demo}</span>{/if}
      <span class="grow"></span>
      <button class="primary" disabled={$operating} onclick={() => operations.run(scan)}>
        <Icon name="diagnostics" />{data.attempted ? s.vehicle.rescan : s.vehicle.scan}
      </button>
      <button disabled={$operating} onclick={() => ondiagnostics("obd")}><Icon name="faults" />{labels.view}</button>
      <button disabled={$operating} onclick={onlive}><Icon name="live" />{labels.live}</button>
      <button disabled={$operating} onclick={() => { revision++; exporting = true; }}><Icon name="export" />{labels.save}</button>
      <button disabled={$operating} onclick={() => history = true}>{s.scanHistory.title}</button>
    </div>
    {#if progress}
      <ScanProgress label={progress} stopping={cancelled} cancel={() => { cancelled = true; controller?.abort(); }} />
    {:else if cancelled}
      <p role="status">{s.vehicle.cancelled}</p>
    {:else}
      <div class="status" role="status">
        <span class="tag" class:fail={result.status === "failed"} class:warn={result.status === "partial"}
          class:ok={result.status === "complete"}>{labels.statuses[result.status]}</span>
        {#if result.status === "unscanned"}{labels.start}
        {:else if result.status === "failed"}{labels.retry}
        {:else if result.status === "partial"}{labels.partial}{/if}
      </div>
    {/if}
    <dl class="identity">
      <div><dt>{labels.vehicle}</dt><dd>{vin?.conflicts.length ? labels.conflicting : vin?.value ?? labels.unknown}</dd></div>
      <div><dt>{labels.adapter}</dt><dd>{demo ? s.connect.modes.demo : s.connectedTo(adapter)}</dd></div>
      <div><dt>{voltage == null && supply != null ? labels.supply : labels.battery}</dt>
        <dd>{voltage != null ? labels.volts(voltage) : supply != null ? labels.volts(supply) : labels.unavailable}</dd>
      </div>
      <div><dt>{labels.last}</dt><dd>{data.time?.toLocaleString() ?? (data.attempted ? labels.unavailable : labels.statuses.unscanned)}</dd></div>
    </dl>

    {#if saved}<p class="small" class:problem={saved === "failed"} role="status">{s.scanHistory[saved]}</p>{/if}
    <div class="results">
      <button disabled={$operating} onclick={() => ondiagnostics("obd")}>
        <Icon name="faults" />{labels.standard}
        <strong>{result.standard == null ? labels.unavailable : s.faults.count(result.standard)}</strong>
        {#if data.time}<small>{data.time.toLocaleString()}</small>{/if}
      </button>
      <button disabled={$operating} onclick={() => ondiagnostics("readiness")}>
        <Icon name="readiness" />{s.diagnostics.tabs.readiness}
        <strong>{result.monitors.total ? labels.monitors(result.monitors.ready, result.monitors.total) : labels.unavailable}</strong>
        {#if data.readinessTime}<small>{data.readinessTime.toLocaleString()}</small>{/if}
      </button>
    </div>

    <div class="toolbar">
      <h2>{labels.units}</h2>
      {#if result.total}
        <span>{labels.identified} {result.identified}</span>
        <span>{labels.unidentified} {result.unidentified}</span>
      {/if}
      <span class="grow"></span>
      <button disabled={$operating} onclick={() => ondiagnostics("ecu")}>{cards.length ? s.diagnostics.tabs.ecu : labels.more}</button>
    </div>
    {#if !cards.length}<p class="muted small">{s.database.need}</p>{/if}
    <ul class="fault-rows">
      {#each result.units as row}
        <li>
          <span>{row.card.name}</span>
          {#if row.card.matched !== "exact"}<span class="tag warn">{labels.unidentified}</span>{/if}
          <span class="grow"></span>
          {#if row.time}<small>{row.time.toLocaleString()}</small>{/if}
          <strong>{row.complete === false ? s.ecuFaults.incomplete
            : row.faults == null ? labels.unavailable : s.faults.count(row.faults)}</strong>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  h1 { margin: 0; }
  .identity, .results {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 210px), 1fr));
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
  dd { margin: .35rem 0 0; font-weight: 600; overflow-wrap: anywhere; }
  .results button {
    display: grid;
    grid-template-columns: auto 1fr;
    justify-items: start;
    text-align: start;
    padding: 1rem 1.25rem;
    white-space: normal;
  }
  .results strong { grid-column: 2; font-size: 1.35rem; }
  small { grid-column: 2; color: var(--muted); }
  .status, li { display: flex; align-items: center; flex-wrap: wrap; gap: .75rem; }
  li { padding: .75rem 0; }
</style>
