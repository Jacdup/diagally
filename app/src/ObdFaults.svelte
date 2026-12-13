<script lang="ts">
  import { onMount } from "svelte";
  import { api, type ObdFaults } from "./api";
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

  const kinds = ["stored", "pending", "permanent"] as const;

  async function read() {
    busy = true;
    try {
      faults = await api.obdFaults();
      failed = "";
    } catch (error) {
      faults = null;
      failed = String(error);
    } finally {
      busy = false;
    }
  }

  async function clear() {
    if (!(await confirm(s.obd.confirmClear, s.obd.clear))) return;
    busy = true;
    try {
      await api.clearObdFaults();
    } catch (error) {
      report(error);
    }
    await read();
  }

  onMount(() => {
    read();
    meanings().then((all) => (meaning = all), report);
  });
</script>

<section class="panel">
  <div class="toolbar">
    <h2>{s.obd.title}</h2>
    {#if faults}
      <span class="tag {faults.lamp ? 'fail' : 'ok'}">{faults.lamp ? s.obd.lampOn : s.obd.lampOff}</span>
    {/if}
    <span class="grow"></span>
    <button onclick={read} disabled={busy}>{s.obd.refresh}</button>
    <button
      class="danger"
      onclick={clear}
      disabled={busy || !expert || !faults}
      title={expert ? undefined : s.obd.expertToClear}
    >
      {s.obd.clear}
    </button>
  </div>
  {#if faults}
    {#if faults.codes.length}
      <ul class="fault-rows">
        {#each faults.codes as code (`${code.ecu} ${code.code}`)}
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
    {:else}
      <p>{s.obd.none}</p>
    {/if}
    {#if faults.monitors.length}
      <h3>{s.obd.readiness}</h3>
      <ul class="monitors">
        {#each faults.monitors as monitor (monitor.name)}
          <li>
            {s.obd.monitors[monitor.name] ?? monitor.name}
            <span class="tag {monitor.ready ? 'ok' : 'warn'}">{monitor.ready ? s.obd.ready : s.obd.notReady}</span>
          </li>
        {/each}
      </ul>
    {/if}
  {:else if busy}
    <p class="muted" role="status">{s.obd.reading}</p>
  {:else}
    <p class="problem">{failed}</p>
  {/if}
</section>
