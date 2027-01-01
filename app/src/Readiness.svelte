<script lang="ts">
  import { getContext, onMount } from "svelte";
  import { FaultScans } from "./faults";
  import { api, type Readiness } from "./api";
  import { s } from "./strings";

  const scans = getContext<FaultScans>(FaultScans);
  let rows = $state.raw<Readiness[] | null>(null);
  /** Why it couldn't be read, which mustn't pass for no self-tests. */
  let failed = $state("");
  let busy = $state(false);

  onMount(() => {
    if (scans.cachedReadiness) void show(scans.cachedReadiness);
  });

  async function show(request: Promise<Readiness[]>) {
    busy = true;
    try {
      rows = await request;
      failed = "";
    } catch {
      rows = null;
      failed = s.overview.retry;
    } finally {
      busy = false;
    }
  }
</script>

<section class="panel">
  <div class="toolbar">
    {#if rows}<span class="grow"></span>{/if}
    <button class:primary={!rows} disabled={busy} onclick={() => show(scans.scanReadiness(api.obdReadiness))}>
      {rows ? s.obd.refresh : s.vehicle.scan}
    </button>
  </div>
  {#if busy}
    <p class="muted" role="status">{s.obd.reading}</p>
  {:else if rows}
    {#each rows as row (row.ecu)}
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
    {:else}
      <p class="problem" role="status">{s.overview.retry}</p>
    {/each}
  {:else if failed}
    <p class="problem">{failed}</p>
  {:else}
    <p class="muted">{s.diagnostics.checkReadiness}</p>
  {/if}
</section>
