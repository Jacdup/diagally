<script lang="ts">
  import { operations } from "./operations";
  import { faultCoverage } from "./overview";
  import { FaultScans } from "./faults";
  import { getContext, onDestroy, onMount } from "svelte";
  import { api, type ClearResult, type ObdFaults } from "./api";
  import { confirm, report } from "./notice.svelte";
  import { meanings, type CodeInfo } from "./obdCodes";
  import { s } from "./strings";

  const scans = getContext<FaultScans>(FaultScans);

  let { expert }: { expert: boolean } = $props();

  let faults = $state.raw<ObdFaults | null>(null);
  /** Why they couldn't be read, which mustn't pass for no faults. */
  let failed = $state("");
  let busy = $state(false);
  /** The standard codes' meanings, once loaded. */
  let meaning = $state.raw<Record<string, CodeInfo>>({});

  let results = $state.raw<ClearResult[]>([]);
  const conventional = $derived(faults?.codes.filter((c) => c.uds_status === null) ?? []);
  const enhanced = $derived(faults?.codes.filter((c) => c.uds_status !== null) ?? []);
  const hex = (n: number) => n.toString(16).toUpperCase().padStart(2, "0");
  const kinds = ["stored", "pending", "permanent"] as const;

  // A recovery can replace this panel while a scan or clear is still pending.
  let disposed = false;
  onDestroy(() => { disposed = true; });

  async function show(request: Promise<ObdFaults>) {
    busy = true;
    try {
      const snapshot = await request;
      if (disposed) return;
      faults = snapshot;
      if (faults.codes.some((c) => c.uds_status === null)) meanings().then((all) => (meaning = all), report);
      failed = "";
    } catch {
      faults = null;
      failed = s.overview.retry;
    } finally {
      busy = false;
    }
  }

  function scan() {
    return show(scans.scanObd(api.obdFaults));
  }

  async function clear() {
    if (!faults?.confirmation || !expert || busy) return;
    const preview = faults;
    busy = true;
    try {
      if (!(await confirm([s.obd.confirmClear, preview.targets.join(", ")].join(" "), s.faults.clear))) return;
      if (disposed) return;
      results = [];
      faults = null;
      scans.reset();
      results = await api.clearObdFaults(preview.confirmation);
      if (!disposed) await scan();
    } catch {
      failed = s.obd.clearFailed;
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (scans.cachedObd) void show(scans.cachedObd);
  });
</script>

<section class="panel">
  <div class="toolbar">
    {#each faults?.readiness ?? [] as row (row.ecu)}
      <span class="tag" class:fail={row.lamp === true} class:ok={row.lamp === false}>
        {s.obd.ecu(row.ecu)} {row.protocols.map((p) => s.obd.protocols[p]).join(" / ")} {row.lamp === null ? s.obd.unavailable : row.lamp ? s.obd.lampOn : s.obd.lampOff}
      </span>
    {/each}
    {#if faults}<span class="grow"></span>{/if}
    <button class:primary={!faults} onclick={scan} disabled={busy}>{faults ? s.obd.refresh : s.vehicle.scan}</button>
    {#if faults}
      <button
        class="danger"
        onclick={() => operations.run(clear).catch(report)}
        disabled={busy || !expert || !faults.confirmation}
        title={expert ? undefined : s.obd.expertToClear}
      >
        {s.faults.clear}
      </button>
    {/if}
  </div>
  {#if faults?.targets.length && !faults.confirmation}
    <p>{s.obd.unverified}</p>
  {/if}
  {#if results.length}
    <h3>{s.obd.results}</h3>
    {#each results as result}
      <p class:problem={result.outcome !== "Cleared"}>
        {s.obd.ecu(result.ecu)} {s.obd.outcomes[result.outcome]} {result.reason ?? ""}
      </p>
    {/each}
  {/if}
  {#if busy}
    <p class="muted" role="status">{s.obd.reading}</p>
  {:else if faults}
    {@const coverage = faultCoverage(faults)}
    {#each faults.services.filter((item) => item.service === 0x18 && item.status === "Available") as service (service.ecu)}
      {@const codes = faults.kwp_codes.filter((code) => code.ecu === service.ecu)}
      <h3>{s.obd.ecu(service.ecu)} {s.obd.kwp}</h3>
      {#if codes.length}
        <p class="muted small">{s.obd.kwpScope}</p>
        {#each codes as code}
          <p><strong>{code.code}</strong> {s.obd.status} {hex(code.status)}</p>
        {/each}
      {:else}
        <p>{s.obd.kwpNone}</p>
      {/if}
    {/each}
    {#if faults.services.some((item) => item.service === 25 && item.status === "Available")}
      <h3>{s.obd.enhanced}</h3>
      <p>{enhanced.length ? s.obd.enhancedScope : s.obd.kwpNone}</p>
      {#each enhanced as code}
        <p>{s.obd.ecu(code.ecu)} <strong>{code.code}</strong> {s.obd.status} {hex(code.uds_status!)}</p>
      {/each}
    {/if}
    {#if conventional.length}
      <ul class="fault-rows">
        {#each conventional as code (`${code.ecu} ${code.code}`)}
          {@const info = meaning[code.code]}
          {#snippet row()}
            <strong class="code" class:negative={code.stored || code.permanent} class:problem={!code.stored && !code.permanent}>{code.code}</strong>
            <span class="what">{info?.title ?? s.obd.ownCode}</span>
            <span class="muted small">{s.obd.ecu(code.ecu)}</span>
            {#each kinds.filter((kind) => code[kind]) as kind (kind)}
              <span class="tag {kind === 'pending' ? 'warn' : 'fail'}">{s.obd.kinds[kind]}</span>
            {/each}
          {/snippet}
          <li>
            {#if info}
              <details>
                <summary>{@render row()}</summary>
                <div class="about">
                  <p>{info.description}</p>
                  {#if info.causes.length}
                    <h4>{s.obd.causes}</h4>
                    <ul>
                      {#each info.causes as cause (cause.text)}
                        <li>{cause.text} <span class="muted small">{s.obd.likelihoods[cause.likelihood]}</span></li>
                      {/each}
                    </ul>
                  {/if}
                  {#if info.symptoms.length}
                    <h4>{s.obd.symptoms}</h4>
                    <ul>
                      {#each info.symptoms as symptom (symptom)}<li>{symptom}</li>{/each}
                    </ul>
                  {/if}
                </div>
              </details>
            {:else}
              <div class="row-plain">{@render row()}</div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if !coverage.incomplete && faults.services.some((item) => [0x03, 0x07, 0x0a].includes(item.service) && item.status === "Available")}
      <p class="positive">{s.obd.none}</p>
    {/if}
    {#if !coverage.available}
      <p class="problem">{s.obd.noReply}</p>
    {:else if coverage.incomplete}
      <p class="problem">{s.diagnosticReport.incompleteFaultRead}</p>
    {/if}
    {#if faults.services.length}
      <details class="coverage">
        <summary>{s.obd.coverage}</summary>
        {#each faults.services as item}
          <div class="check small">
            <span class="muted">{s.obd.ecu(item.ecu)}</span>
            <span>{s.obd.services[item.service] ?? hex(item.service)}</span>
            <span class:problem={item.status === "Failed" || item.status === "Malformed"}>
              {s.obd.availability[item.status]}
            </span>
          </div>
        {/each}
      </details>
    {/if}
  {:else if failed}
    <p class="problem" role="alert">{failed}</p>
  {:else}
    <p class="muted">{s.overview.start}</p>
  {/if}
</section>

<style>
  .coverage {
    margin-top: 1rem;
  }
  summary {
    cursor: pointer;
  }
  .check {
    display: grid;
    grid-template-columns: 1fr 2fr 1fr;
    gap: 0.75rem;
    padding: 0.4rem 0;
  }
</style>
