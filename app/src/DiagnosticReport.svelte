<script lang="ts">
  import { getContext, onMount } from "svelte";
  import { api, type Card, type InspectionCounters, type System, type VehicleInformation } from "./api";
  import { collect, documentHtml, generalReport, identifyForReport, reportUnits, reportVersion, reportVin, reportVins, type Diagnostics } from "./diagnosticReport";
  import { codeState, faultState, measured } from "./inspection";
  import InspectionSummary from "./InspectionSummary.svelte";
  import { FaultScans, title } from "./faults";
  import { report, say } from "./notice.svelte";
  import { meanings, type CodeInfo } from "./obdCodes";
  import { operations, operating } from "./operations";
  import { faultCoverage } from "./overview";
  import ScanProgress from "./ScanProgress.svelte";
  import { s } from "./strings";
  import "./report.css";
  import css from "./report.css?inline";
  import logo from "../public/diagally-logo.svg?raw";

  // The saved HTML and print preview share the same self-contained header.
  const brand = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(logo);

  let { cards, inventory, demo, inspection, onclose }: {
    demo: boolean;
    cards: Card[]; inventory: number; inspection?: System; onclose: () => void;
  } = $props();
  const scans = getContext<FaultScans>(FaultScans);
  const labels = $derived(s.diagnosticReport);
  const heading = $derived((demo ? s.connect.modes.demo + " · " : "") + (inspection?.name ?? labels.title));
  const controller = new AbortController();
  const { signal } = controller;
  let cancelled = $state(false);
  const history = $derived(s.inspection);
  let counters = $state.raw<InspectionCounters>();
  let stamp = $state("");
  const version = reportVersion(import.meta.env.DIAGALLY_BUILD);
  let scanned = $state("");
  const kinds = ["stored", "pending", "permanent"] as const;
  let article = $state<HTMLElement>();
  let status = $state(s.faults.reading);
  let unit = $state<{ done: number; total: number }>();
  let data = $state.raw<Diagnostics>();
  const noIdentification: VehicleInformation = { obd: [], uds: [], gateway_vin: null };
  let identification = $state.raw<VehicleInformation>(noIdentification);
  const vin = $derived(reportVin(identification, data?.ecus));
  let sourceInventory = $state<number>();
  const stale = $derived(sourceInventory !== undefined && sourceInventory !== inventory);
  $effect(() => {
    if (stale) controller.abort();
  });
  let info = $state.raw<Record<string, CodeInfo>>({});

  function progress(card: Card, index: number, total: number) {
    unit = { done: index - 1, total };
    status = s.overview.checkUnit(card.name, index, total);
  }

  function identifying() {
    unit = undefined;
    status = labels.readingIdentification;
  }

  // An inspection requests additional measurements that a fault scan cannot supply.
  async function inspect(system: System) {
    const participants = cards.some((card) => card.matched !== "unknown")
      ? await api.systemEcus(system).catch(() => []) : [];
    if (stale) return;
    const participant = (card: Card) => participants.find((unit) =>
      unit.coverage_address === card.address && unit.bus === card.bus);
    const units = cards.map((card, index) => ({
      ...card, name: participant(card)?.name || labels.unnamedUnit(index + 1),
    }));
    const result = await collect({
      obdFaults: () => scans.scanObd(api.obdFaults),
      obdReadiness: () => scans.scanReadiness(api.obdReadiness),
      readEcuFaults: async (card) => {
        const ecu = participant(card);
        if (!ecu || stale) throw new Error(labels.unavailable);
        return api.readSystemEcu(system, ecu, null);
      },
    }, units, progress, signal);
    unit = undefined;
    if (stale) return;
    status = history.trip;
    counters = await api.inspectionCounters().catch(() => undefined);
    signal.throwIfAborted();
    if (stale) return;
    identifying();
    const identification = await identifyForReport(api.vehicleInformation);
    return { data: result, identification, time: new Date() };
  }

  onMount(() => {
    operations.run(async () => {
      sourceInventory = inventory;
      const scan = inspection ? await inspect(inspection)
        : await generalReport(scans, api, cards, progress, identifying, signal);
      if (!scan || stale) return;
      signal.throwIfAborted();
      const result = scan.data;
      identification = scan.identification ?? noIdentification;
      scanned = scan.time.toLocaleString();
      if (result.obd?.codes.some((code) => code.uds_status === null)) {
        try {
          info = await meanings();
        } catch {
          // Fault codes remain useful without descriptions.
        }
      }
      signal.throwIfAborted();
      stamp = new Date().toLocaleString();
      data = result;
    }).catch(() => {
      if (cancelled && !stale) scans.reset();
      status = signal.aborted ? s.vehicle.cancelled : labels.unavailable;
    });
    return () => controller.abort();
  });

  async function save() {
    if (!article) return;
    const html = documentHtml(heading, document.documentElement.lang, css, article.outerHTML);
    if (await api.saveDiagnostics(html)) say(labels.saved);
  }
</script>

{#snippet fields(rows: [string, string | null | undefined, string?][])}
  <table class="report-table">
    <tbody>
      {#each rows as [key, value, tone]}
        {#if value != null}
          <tr><th scope="row">{key}</th><td class={tone}>{value}</td></tr>
        {/if}
      {/each}
    </tbody>
  </table>
{/snippet}

<div class="toolbar">
  <button disabled={$operating} onclick={onclose}>{s.back}</button>
  <span class="grow"></span>
  <button disabled={!data || stale || $operating} onclick={() => window.print()}>{labels.print}</button>
  <button class="primary" disabled={!data || stale || $operating} onclick={() => operations.run(save).catch(() => report(labels.saveFailed))}>{labels.save}</button>
</div>

{#if stale}
  <p role="status">{labels.connectionChanged}</p>
{:else if !data && $operating}
  <ScanProgress label={status} done={unit?.done} total={unit?.total}
    stopping={cancelled} cancel={() => { cancelled = true; controller.abort(); }} />
{:else if !data}
  <p role="status">{status}</p>
{:else}
  {@const obd = data.obd}
  {@const units = reportUnits(identification, data, labels.unnamedUnit)}
  {@const coverage = faultCoverage(obd, data.readiness)}
  <article class="diagnostic-report" bind:this={article}>
    <header class="report-heading">
      <img src={brand} alt={s.brand} width="175" height="48" />
      <div>
        <h1>{heading}</h1>
        <small>{version ? labels.build(version) : labels.versionUnavailable}</small>
      </div>
    </header>
    {@render fields([
      [s.utilities.vin, vin.conflicts.length ? labels.vinConflict : vin.provisional
        ? labels.provisionalVin(vin.provisional) : vin.value ?? labels.vinUnavailable,
        vin.conflicts.length ? "alert" : vin.value ? "" : "unavailable"],
      [labels.scanned, scanned],
      [labels.date, stamp],
    ])}
    {#if inspection}
      <InspectionSummary {data} {counters} unitName={units.name}
        vinCount={identification.provisional ? undefined : reportVins(identification, data.ecus).length}
        conflict={!!vin.conflicts.length} />
    {/if}
    {#if vin.conflicts.length}
      <h2>{labels.reportedVins}</h2>
      {@render fields(vin.conflicts.map(({ ecu, bus, vin }): [string, string] => [
        ecu !== null ? units.name(ecu, bus) : labels.gateway, vin,
      ]))}
    {/if}

    <h2>{labels.identification}</h2>
    {#each units.identification as { name, obd, uds }}
      <h3>{name}</h3>
      {@render fields([
        [labels.calibrationIds, obd?.calibration_ids.join(", ") || null],
        [labels.calibrationVerificationNumbers, obd?.calibration_verification_numbers.join(", ") || null],
        [labels.softwareVersion, uds?.software_version],
        [labels.supplierSoftwareNumber, uds?.supplier_software_number],
        [labels.supplierSoftwareVersion, uds?.supplier_software_version],
        [s.info.supplier, uds?.supplier],
        [labels.hardwareNumber, uds?.hardware_number],
        [labels.diagnosticVersion, uds?.uds_version],
      ])}
    {:else}
      <p>{labels.identityUnavailable}</p>
    {/each}

    <h2>{inspection ? history.otherFaults : s.diagnostics.tabs.obd}</h2>
    {#if obd}
      {#if obd.codes.length || obd.kwp_codes.length}
        <table class="report-table report-faults">
          <thead>
            <tr>
              <th scope="col">{labels.controlUnit}</th>
              <th scope="col">{labels.faultCode}</th>
              <th scope="col">{s.obd.status}</th>
            </tr>
          </thead>
          <tbody>
            {#each obd.codes as code}
              {@const state = inspection && codeState(code)}
              <tr>
                <td>{units.name(code.ecu)}</td>
                <td>
                  <strong class={code.stored || code.permanent || code.test_failed ? "alert" : "review"}>{code.code}</strong>
                  {#if code.uds_status === null && info[code.code]?.title}
                    <div>{info[code.code].title}</div>
                  {/if}
                </td>
                <td>
                  {#if state}<div>{history[state]}</div>{/if}
                  {#if code.uds_status === null || inspection}
                    {kinds.filter((kind) => code[kind]).map((kind) => s.obd.kinds[kind]).join(", ")}
                  {/if}
                </td>
              </tr>
            {/each}
            {#each obd.kwp_codes as code}
              <tr><td>{units.name(code.ecu)}</td><td><strong>{code.code}</strong></td><td></td></tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <p class={coverage.standard === 0 ? "match" : "unavailable"}>{coverage.standard === 0 ? labels.noCodes : labels.unavailable}</p>
      {/if}
      {#if coverage.missing.length}
        <h3>{labels.missingChecks}</h3>
        <table class="report-table">
          <thead>
            <tr><th scope="col">{labels.controlUnit}</th><th scope="col">{labels.check}</th><th scope="col">{s.obd.status}</th></tr>
          </thead>
          <tbody>
            {#each coverage.missing as item}
              <tr>
                <td>{units.name(item.ecu)}</td>
                <td>{s.obd.services[item.service]}</td>
                <td class="review">{s.obd.availability[item.status]}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {:else}
      <p class="unavailable">{labels.unavailable}</p>
    {/if}

    {#if inspection && counters?.frames.length}
      <h2>{history.atFault}</h2>
      {#each counters.frames as frame}
        <h3>{units.name(frame.ecu)} · {frame.code}</h3>
        {@render fields([
          [history.measurements.rpm, frame.rpm == null ? null : measured(frame.rpm, "rpm")],
          [history.measurements.speed, frame.speed_kmh == null ? null : measured(frame.speed_kmh, "km/h")],
          [history.measurements.coolant, frame.coolant_c == null ? null : measured(frame.coolant_c, "°C")],
          [history.measurements.load, frame.load_percent == null ? null : measured(frame.load_percent, "%")],
        ])}
      {/each}
    {/if}

    <h2>{s.diagnostics.tabs.readiness}</h2>
    {#each data.readiness ?? [] as row}
      <h3>{units.name(row.ecu)}</h3>
      {@render fields([
        [labels.faultLamp, row.lamp === null ? labels.lampUnavailable : row.lamp ? labels.lampOn : labels.lampOff,
          row.lamp === null ? "unavailable" : row.lamp ? "alert" : "match"],
        ...row.monitors.map(({ name, ready }): [string, string, string] => [
          s.obd.monitors[name] ?? name, ready ? s.obd.ready : s.obd.notReady, ready ? "match" : "review",
        ]),
      ])}
      {#if !row.monitors.length}
        <p>{row.lamp === null ? labels.unavailable : s.obd.noMonitors}</p>
      {/if}
    {:else}
      <p class="unavailable">{labels.unavailable}</p>
    {/each}

    <h2>{inspection ? history.unitFaults : s.diagnostics.tabs.ecu}</h2>
    {#each data.ecus as row}
      <h3>{row.card.name}</h3>
      {#if row.reading?.approximate}
        <p>{history.approximate}</p>
        {#if row.reading.vin}
          {@render fields([[history.unverifiedVin, row.reading.vin]])}
        {/if}
      {/if}
      {#if row.card.identification_rescan_required}<p>{labels.rescanForIdentification}</p>{/if}
      {#if row.faults}
        {#if row.complete === false}<p class="review">{s.ecuFaults.incomplete}</p>{/if}
        {#each row.faults as fault, index}
          {#if Object.keys(fault).length}
            {#if title(fault)}<h4>{title(fault)}</h4>{/if}
            {#if inspection && !row.reading?.approximate}
              {@const state = faultState(fault)}
              {#if state}<p>{history[state]}</p>{/if}
            {/if}
            {@const details = row.reading?.inspection?.fault_history[index]}
            {@render fields(Object.entries(fault).map(([name, text]): [string, string] => {
              const item = details?.[name];
              return item ? [history.measurements[item.kind], measured(item.value, item.unit)] : [name, text];
            }))}
          {/if}
        {:else}
          {#if row.complete !== false}<p class="match">{s.ecuFaults.none}</p>{/if}
        {/each}
      {:else}
        <p class="unavailable">{labels.faultsUnavailable}</p>
      {/if}
    {:else}
      <p>{s.ecuFaults.scanFirst}</p>
    {/each}
  </article>
{/if}

<style>
  @media print {
    :global(html:has(.diagnostic-report)),
    :global(body:has(.diagnostic-report)) {
      background: white;
    }
    :global(#app:has(.diagnostic-report)),
    :global(.body:has(.diagnostic-report)),
    :global(main:has(.diagnostic-report)) {
      display: block;
      height: auto;
      overflow: visible;
      margin: 0;
      padding: 0;
    }
    :global(#app:has(.diagnostic-report) > :not(.body)),
    :global(.body:has(.diagnostic-report) > :not(main)),
    .toolbar {
      display: none;
    }
  }
</style>
