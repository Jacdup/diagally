<script lang="ts">
  import { onMount } from "svelte";
  import { api, type ObdFaults } from "./api";
  import { confirm, report } from "./notice.svelte";
  import { s } from "./strings";

  let { expert }: { expert: boolean } = $props();

  let faults = $state.raw<ObdFaults | null>(null);
  /** Why they couldn't be read, which mustn't pass for no faults. */
  let failed = $state("");
  let busy = $state(true);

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

  onMount(read);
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
    <dl class="codes">
      {#each ["stored", "pending", "permanent"] as const as kind (kind)}
        {@const codes = faults[kind]}
        {#if codes}
          <dt>{s.obd.kinds[kind]}</dt>
          <dd>{codes.length ? codes.join(", ") : s.obd.none}</dd>
        {/if}
      {/each}
    </dl>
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
