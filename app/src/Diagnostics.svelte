<script lang="ts">
  import { api, type System } from "./api";
  import { s } from "./strings";
  import Back from "./Back.svelte";
  import ObdFaults from "./ObdFaults.svelte";
  import SystemCheck from "./SystemCheck.svelte";

  /** `scanned`: ECU Edit's scan matched ECUs, whose systems can be checked. */
  let { scanned, expert }: { scanned: boolean; expert: boolean } = $props();

  /** The system being checked; while none is, the engine's codes and the list to choose from. */
  let system = $state.raw<System | null>(null);

  const listed = api.systems();
</script>

{#if system}
  <Back title={system.name} onback={() => (system = null)} />
  <SystemCheck {system} />
{:else}
  <ObdFaults {expert} />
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
{/if}
