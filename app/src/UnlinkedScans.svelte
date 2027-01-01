<script lang="ts">
  import Back from "./Back.svelte";
  import ScanComparison from "./ScanComparison.svelte";
  import { historyKeys, loadScans } from "./scanStorage";
  import { s } from "./strings";
  import { unlinkedHistories } from "./vehicleProfiles";

  let { onback }: { onback: () => void } = $props();
  const labels = $derived(s.scanHistory);
  const histories = historyKeys().then(keys => unlinkedHistories(localStorage, keys));
  let selected = $state("");
</script>

<Back title={labels.unlinked} {onback} />
{#await histories}
  <p role="status">{s.chooser.loading}</p>
{:then keys}
  {#if keys.length}
    <label class="field">{s.overview.vehicle}
      <select bind:value={selected}>
        <option value="">{labels.selectHistory}</option>
        {#each keys as key}
          <option value={key}>{key === "demo" ? labels.legacyDemo : key.slice("vehicle:".length)}</option>
        {/each}
      </select>
    </label>
    {#if selected}
      {#key selected}
        {#await loadScans(selected)}
          <p role="status">{s.chooser.loading}</p>
        {:then scans}
          {#if scans.length}<ScanComparison {scans} archived />{/if}
        {:catch}
          <p class="problem">{labels.unavailable}</p>
        {/await}
      {/key}
    {/if}
  {:else}
    <p>{labels.noUnlinked}</p>
  {/if}
{:catch}
  <p class="problem">{labels.unavailable}</p>
{/await}
