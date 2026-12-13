<script lang="ts">
  import { api, type Card, type System } from "./api";
  import { s } from "./strings";
  import Back from "./Back.svelte";
  import EcuFaults from "./EcuFaults.svelte";
  import ObdFaults from "./ObdFaults.svelte";
  import SystemCheck from "./SystemCheck.svelte";

  /** `cards`: the ECUs ECU Edit's last scan found. */
  let { cards, expert }: { cards: Card[]; expert: boolean } = $props();

  /** The system being checked, over the faults and the list to choose from. */
  let system = $state.raw<System | null>(null);

  /** The ECUs with a definition, whose faults and systems can be read. */
  const defined = $derived(cards.filter((card) => card.matched !== "unknown"));
  const scanned = $derived(defined.length > 0);
  const listed = api.systems();
</script>

{#if system}
  <Back title={system.name} onback={() => (system = null)} />
  <SystemCheck {system} />
{/if}
<!-- Kept while a system is checked, so that going back doesn't read every ECU again. -->
<div hidden={!!system}>
  <ObdFaults {expert} />
  {#if scanned}
    <EcuFaults cards={defined} />
  {:else}
    <section class="panel">
      <h2>{s.ecuFaults.title}</h2>
      <p class="muted">{s.ecuFaults.scanFirst}</p>
    </section>
  {/if}
  <section class="panel">
    <h2>{s.diagnostics.title}</h2>
    <p class="muted">{scanned ? s.diagnostics.intro : s.diagnostics.scanFirst}</p>
    {#await listed then { systems, folder, problems }}
      <div class="cards">
        {#each systems as chosen (chosen.name)}
          <button class="card" onclick={() => (system = chosen)} disabled={!scanned}>
            <span class="title">{chosen.name}</span>
            <span class="muted small">{s.diagnostics.checkpoints(chosen.checks.length)}</span>
          </button>
        {/each}
      </div>
      {#each problems as problem (problem)}
        <p class="problem small">{problem}</p>
      {/each}
      {#if folder}
        <p class="muted small">{s.diagnostics.more} <span class="path">{folder}</span></p>
      {/if}
    {:catch error}
      <p class="problem">{String(error)}</p>
    {/await}
  </section>
</div>
