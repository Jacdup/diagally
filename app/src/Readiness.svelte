<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Readiness } from "./api";
  import { s } from "./strings";

  let faults = $state.raw<Readiness[] | null>(null);
  /** Why it couldn't be read, which mustn't pass for no self-tests. */
  let failed = $state("");
  let busy = $state(true);

  async function read() {
    busy = true;
    try {
      faults = await api.obdReadiness();
      failed = "";
    } catch (error) {
      faults = null;
      failed = String(error);
    } finally {
      busy = false;
    }
  }

  onMount(read);
</script>

<section class="panel">
  <div class="toolbar">
    <span class="grow"></span>
    <button onclick={read} disabled={busy}>{s.obd.refresh}</button>
  </div>
  {#if faults}
    {#each faults as row (row.ecu)}
      <h3>{s.obd.ecu(row.ecu)} {row.protocols.map((p) => s.obd.protocols[p]).join(" / ")} / {row.lamp === null ? s.obd.unavailable : row.lamp ? s.obd.lampOn : s.obd.lampOff}</h3>
      {#if row.monitors.length}
        <ul class="monitors">
          {#each row.monitors as monitor (monitor.name)}
            <li>
              {s.obd.monitors[monitor.name] ?? monitor.name}
              <span class="tag {monitor.ready ? 'ok' : 'warn'}">{monitor.ready ? s.obd.ready : s.obd.notReady}</span>
            </li>
          {/each}
        </ul>
      {:else if row.lamp !== null}
        <p>{s.obd.noMonitors}</p>
      {/if}
    {/each}
  {:else if busy}
    <p class="muted" role="status">{s.obd.reading}</p>
  {:else}
    <p class="problem">{failed}</p>
  {/if}
</section>
