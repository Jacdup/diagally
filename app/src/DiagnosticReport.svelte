<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Card, type VehicleInformation } from "./api";
  import { collect, documentHtml, reportVin, type Diagnostics } from "./diagnosticReport";
  import { title } from "./faults";
  import { report, say } from "./notice.svelte";
  import { meanings, type CodeInfo } from "./obdCodes";
  import { operations, operating } from "./operations";
  import { s, language } from "./strings";
  import "./report.css";
  import css from "./report.css?inline";

  let { cards, adapter, ethernetVin, inventory, onclose }: {
    cards: Card[]; adapter: string; ethernetVin: string; inventory: number; onclose: () => void;
  } = $props();
  const labels = s.diagnosticReport;
  const stamp = new Date().toLocaleString();
  const kinds = ["stored", "pending", "permanent"] as const;
  const hex = (n: number) => n.toString(16).toUpperCase().padStart(2, "0");
  let article = $state<HTMLElement>();
  let status = $state(s.obd.reading);
  let data = $state.raw<Diagnostics>();
  let identification = $state.raw<VehicleInformation>({ obd: [], uds: [] });
  let identificationProblem = $state("");
  const vin = $derived(reportVin(identification, ethernetVin));
  const vinSources = {
    obd: labels.obdIdentification,
    uds: labels.udsIdentification,
    doip: labels.doipIdentification,
  };
  let sourceInventory = $state<number>();
  const stale = $derived(sourceInventory !== undefined && sourceInventory !== inventory);
  let info = $state.raw<Record<string, CodeInfo>>({});

  onMount(() => {
    operations.run(async () => {
      sourceInventory = inventory;
      const result = await collect(api, cards, (card) => status = s.diagnostics.reading(card.name));
      if (stale) return;
      status = labels.readingIdentification;
      try {
        identification = await api.vehicleInformation();
      } catch (error) {
        identificationProblem = String(error);
      }
      if (result.obd?.codes.some((code) => code.uds_status === null)) {
        try {
          info = await meanings();
        } catch (error) {
          report(error);
        }
      }
      data = result;
    }).catch(report);
  });

  async function save() {
    if (!article) return;
    const html = documentHtml(labels.title, language, css, article.outerHTML);
    if (await api.saveDiagnostics(html)) say(labels.saved);
  }
</script>

<div class="toolbar">
  <button disabled={$operating} onclick={onclose}>{s.back}</button>
  <span class="grow"></span>
  <button disabled={!data || stale || $operating} onclick={() => window.print()}>{labels.print}</button>
  <button class="primary" disabled={!data || stale || $operating} onclick={() => operations.run(save).catch(report)}>{labels.save}</button>
</div>

{#if stale}
  <p role="status">{labels.connectionChanged}</p>
{:else if !data}
  <p role="status">{status}</p>
{:else}
  {@const obd = data.obd}
  <article class="diagnostic-report" bind:this={article}>
    <h1>{labels.title}</h1>
    <p>diagally · {stamp}</p>
    {#if adapter}<p>{s.connect.connection} · {adapter}</p>{/if}

    <h2>{labels.identification}</h2>
    <p><strong>{s.utilities.vin}</strong> · {vin?.value ?? labels.vinUnavailable}
      {#if vin}({vinSources[vin.source]}{vin.ecu ? ` · ${s.obd.ecu(vin.ecu)}` : ""}){/if}
    </p>
    {#each identification.obd as row (row.ecu)}
      {#if row.ecu_name || row.calibration_ids.length || row.calibration_verification_numbers.length}
        <h3>{s.obd.ecu(row.ecu)} · {labels.obdIdentification}</h3>
        {#if row.ecu_name}<p>{s.info.name} · {row.ecu_name}</p>{/if}
        {#if row.calibration_ids.length}<p>{labels.calibrationIds} · {row.calibration_ids.join(", ")}</p>{/if}
        {#if row.calibration_verification_numbers.length}
          <p>{labels.calibrationVerificationNumbers} · {row.calibration_verification_numbers.join(", ")}</p>
        {/if}
      {/if}
    {/each}
    {#each identification.uds as row (row.bus + row.ecu)}
      <h3>{s.obd.ecu(row.ecu)} · {row.bus} · {labels.udsIdentification}</h3>
      {#each [
        [labels.softwareVersion, row.software_version],
        [labels.supplierSoftwareNumber, row.supplier_software_number],
        [labels.supplierSoftwareVersion, row.supplier_software_version],
        [s.info.supplier, row.supplier],
        [labels.hardwareNumber, row.hardware_number],
        [labels.udsVersion, row.uds_version ?? labels.fieldUnavailable],
        [labels.odxFile, row.odx_file],
      ] as [label, value]}
        {#if value}<p>{label} · {value}</p>{/if}
      {/each}
    {/each}
    {#if !identification.obd.length && !identification.uds.length}
      <p>{identificationProblem || labels.identityUnavailable}</p>
    {/if}

    <h2>{s.diagnostics.tabs.obd}</h2>
    {#if obd}
      <p>{s.obd.scope}</p>
      {#each obd.codes as code}
        <p>
          {s.obd.ecu(code.ecu)} · <strong>{code.code}</strong>
          {#if code.uds_status === null}
            {kinds.filter((kind) => code[kind]).map((kind) => s.obd.kinds[kind]).join(" / ")}
            {info[code.code]?.title ?? ""}
          {:else}
            {s.obd.protocols.Uds} · {s.obd.status} {hex(code.uds_status)}
          {/if}
        </p>
      {/each}
      {#if !obd.codes.some((c) => c.uds_status === null) && obd.services.some((r) => [3, 7, 10].includes(r.service) && r.status === "Available")}
        <p>{s.obd.none}</p>
      {/if}
      {#if obd.services.some((r) => r.service === 0x19 && r.status === "Available")}
        <p>{s.obd.enhancedScope}</p>
        {#if !obd.codes.some((c) => c.uds_status !== null)}
          <p>{s.obd.protocols.Uds} · {s.obd.kwpNone}</p>
        {/if}
      {/if}
      {#each obd.services.filter((r) => r.service === 0x18 && r.status === "Available") as service}
        <h3>{s.obd.ecu(service.ecu)} · {s.obd.kwp}</h3>
        {#each obd.kwp_codes.filter((c) => c.ecu === service.ecu) as code}
          <p><strong>{code.code}</strong> · {s.obd.status} {hex(code.status)}</p>
        {:else}
          <p>{s.obd.kwpNone}</p>
        {/each}
      {/each}
      <h3>{s.obd.coverage}</h3>
      {#each obd.services as row}
        <p>{s.obd.ecu(row.ecu)} / {hex(row.service)} · {s.obd.availability[row.status]}</p>
      {:else}
        <p>{labels.unavailable}</p>
      {/each}
    {:else}
      <p>{data.obdProblem || labels.unavailable}</p>
    {/if}

    <h2>{s.diagnostics.tabs.readiness}</h2>
    {#each data.readiness ?? [] as row}
      <h3>{s.obd.ecu(row.ecu)} · {row.protocols.map((p) => s.obd.protocols[p]).join(" / ")} ·
        {row.lamp === null ? s.obd.unavailable : row.lamp ? s.obd.lampOn : s.obd.lampOff}</h3>
      {#each row.monitors as monitor}
        <p>{s.obd.monitors[monitor.name] ?? monitor.name} · <strong>{monitor.ready ? s.obd.ready : s.obd.notReady}</strong></p>
      {:else}
        <p>{row.lamp === null ? labels.unavailable : s.obd.noMonitors}</p>
      {/each}
    {:else}
      <p>{data.readinessProblem || labels.unavailable}</p>
    {/each}

    <h2>{s.diagnostics.tabs.ecu}</h2>
    {#each data.ecus as row}
      <h3>{row.card.name} · {row.card.group} · {row.card.bus} {row.card.address}</h3>
      {#if row.faults}
        {#each row.faults as fault}
          <section>
            <strong>{title(fault)}</strong>
            {#each Object.entries(fault) as [field, value]}
              <p>{field} · {value}</p>
            {/each}
          </section>
        {:else}
          <p>{s.ecuFaults.none}</p>
        {/each}
      {:else}
        <p>{row.card.matched === "unknown" ? labels.unknown : row.problem || labels.unavailable}</p>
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
