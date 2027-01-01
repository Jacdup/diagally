<script lang="ts">
  import Back from "./Back.svelte";
  import ScanComparison from "./ScanComparison.svelte";
  import { loadScans, saveOverviewScans } from "./scanStorage";
  import { s } from "./strings";

  let { vehicle, name, onback }: {
    vehicle: string;
    name: string;
    onback: () => void;
  } = $props();

  const labels = $derived(s.scanHistory);
</script>

<section class="panel">
  <Back title={labels.title} {onback} />
  <h2>{name}</h2>
  {#if !$saveOverviewScans}<p class="muted">{labels.paused}</p>{/if}
  {#key vehicle}
    {#await loadScans(vehicle)}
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
</section>
