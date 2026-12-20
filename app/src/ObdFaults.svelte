<script lang="ts">
  import { operations } from "./operations";
  import { onMount } from "svelte";
  import { api, type ClearResult, type ObdFaults } from "./api";
  import { confirm, report } from "./notice.svelte";
  import { meanings, type CodeInfo } from "./obdCodes";
  import { s } from "./strings";

  let { expert }: { expert: boolean } = $props();

  let faults = $state.raw<ObdFaults | null>(null);
  /** Why they couldn't be read, which mustn't pass for no faults. */
  let failed = $state("");
  let busy = $state(true);
  /** The standard codes' meanings, once loaded. */
  let meaning = $state.raw<Record<string, CodeInfo>>({});

  let results = $state.raw<ClearResult[]>([]);
  const conventional = $derived(faults?.codes.filter((c) => c.uds_status === null) ?? []);
  const enhanced = $derived(faults?.codes.filter((c) => c.uds_status !== null) ?? []);
  const hex = (n: number) => n.toString(16).toUpperCase().padStart(2, "0");
  const kinds = ["stored", "pending", "permanent"] as const;

  async function read() {
    busy = true;
    try {
      faults = await api.obdFaults();
      if (faults.codes.some((c) => c.uds_status === null)) meanings().then((all) => (meaning = all), report);
      failed = "";
    } catch (error) {
      faults = null;
      failed = String(error);
    } finally {
      busy = false;
    }
  }

  async function clear() {
    if (!faults?.targets.length || busy) return;
    const preview = faults;
    busy = true;
    try {
      if (!(await confirm([s.obd.confirmClear, preview.targets.join(", ")].join(" "), s.obd.clear))) return;
      results = [];
      faults = null;
      results = await api.clearObdFaults(preview.confirmation);
      await read();
    } catch (error) {
      failed = String(error);
    } finally {
      busy = false;
    }
  }

  onMount(read);
</script>

<section class="panel">
  <div class="toolbar">
    {#each faults?.readiness ?? [] as row (row.ecu)}
      <span class="tag" class:fail={row.lamp === true} class:ok={row.lamp === false}>
        {s.obd.ecu(row.ecu)} {row.protocols.map((p) => s.obd.protocols[p]).join(" / ")} {row.lamp === null ? s.obd.unavailable : row.lamp ? s.obd.lampOn : s.obd.lampOff}
      </span>
    {/each}
    <span class="grow"></span>
    <button onclick={read} disabled={busy}>{s.obd.refresh}</button>
    <button
      class="danger"
      onclick={() => operations.run(clear).catch(report)}
      disabled={busy || !expert || !faults?.targets.length}
      title={expert ? undefined : s.obd.expertToClear}
    >
      {s.obd.clear}
    </button>
  </div>
  {#if results.length}
    <h3>{s.obd.results}</h3>
    {#each results as result}
      <p class:problem={result.outcome !== "Cleared"}>
        {s.obd.ecu(result.ecu)} {s.obd.outcomes[result.outcome]} {result.reason ?? ""}
      </p>
    {/each}
  {/if}
  {#if faults}
    <p class="muted small">{s.obd.scope}</p>
    <details open>
      <summary>{s.obd.coverage}</summary>
      {#each faults.services as item}
        <div class="small" class:problem={item.status !== "Available"}>
          {s.obd.ecu(item.ecu)} / {hex(item.service)} {s.obd.availability[item.status]}
        </div>
      {/each}
    </details>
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
      <p>{s.obd.enhancedScope}</p>
      {#each enhanced as code}
        <p>{s.obd.ecu(code.ecu)} <strong>{code.code}</strong> {s.obd.status} {hex(code.uds_status!)}</p>
      {/each}
    {/if}
    {#if conventional.length}
      <h3>{s.obd.emissions}</h3>
      <ul class="fault-rows">
        {#each conventional as code (`${code.ecu} ${code.code}`)}
          {@const info = meaning[code.code]}
          {#snippet row()}
            <strong class="code">{code.code}</strong>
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
    {:else if faults.services.some((item) => [0x03, 0x07, 0x0a].includes(item.service) && item.status === "Available")}
      <p>{s.obd.none}</p>
    {/if}
  {:else if busy}
    <p class="muted" role="status">{s.obd.reading}</p>
  {:else}
    <p class="problem">{failed}</p>
  {/if}
</section>
