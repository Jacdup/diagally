<script lang="ts">
  import { report } from "./notice.svelte";
  import { operating } from "./operations";
  import { s } from "./strings";
  import { allUtilities, bySection, openUtility, utilities } from "./utilities";

  let tools = $state.raw(utilities);
  allUtilities().then(all => tools = all, report);
</script>

{#each bySection(tools) as [group, items] (group)}
  <section class="panel" aria-label={group || s.utilities.title}>
    {#if group}<h2>{group}</h2>{/if}
    <div class="cards">
      {#each items as utility (utility.id)}
        <button class="card" disabled={$operating} onclick={() => openUtility(utility).catch(report)}>
          <span class="title">{utility.name}</span>
        </button>
      {/each}
    </div>
  </section>
{/each}
