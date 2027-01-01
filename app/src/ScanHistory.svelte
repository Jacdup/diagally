<script lang="ts">
  import Back from "./Back.svelte";
  import ScanComparison from "./ScanComparison.svelte";
  import { loadScans, savedVehicles, saveOverviewScans } from "./scanStorage";
  import { s } from "./strings";

  let { connected = false, vehicle, onback }: {
    connected?: boolean;
    vehicle?: string;
    onback: () => void;
  } = $props();

  const labels = $derived(s.scanHistory);
  const choices = $derived(connected ? Promise.resolve(vehicle ? [vehicle] : []) : savedVehicles());
  let selected = $state<string>();

  function name(key: string) {
    return key === "demo" ? s.connect.modes.demo : key.replace(/^vehicle:/, "");
  }
</script>

<section class="panel">
  <Back title={labels.title} {onback} />
  {#if !$saveOverviewScans}<p class="muted">{labels.paused}</p>{/if}
  {#await choices}
    <p role="status">{s.chooser.loading}</p>
  {:then vehicles}
    {@const key = connected ? vehicle : selected ?? vehicles[0]}
    {#if !key}
      {#if $saveOverviewScans}<p>{connected ? labels.unidentified : labels.empty}</p>{/if}
    {:else}
      {#if vehicles.length > 1}
        <label class="field">{s.overview.vehicle}
          <select value={key} onchange={event => selected = event.currentTarget.value}>
            {#each vehicles as id}<option value={id}>{name(id)}</option>{/each}
          </select>
        </label>
      {:else}
        <h2>{name(key)}</h2>
      {/if}
      {#key key}
        {#await loadScans(key)}
          <p role="status">{s.chooser.loading}</p>
        {:then scans}
          {#if scans.length}
            <ScanComparison {scans} />
          {:else if $saveOverviewScans}
            <p>{labels.empty}</p>
          {/if}
        {:catch}
          <p class="problem">{labels.unavailable}</p>
        {/await}
      {/key}
    {/if}
  {:catch}
    <p class="problem">{labels.unavailable}</p>
  {/await}
</section>
