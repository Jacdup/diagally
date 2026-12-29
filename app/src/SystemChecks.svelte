<script lang="ts">
  import { api, type System } from "./api";
  import { s } from "./strings";
  import Back from "./Back.svelte";
  import SystemCheck from "./SystemCheck.svelte";

  /** `scanned`: whether ECU Edit's scan matched an ECU to a definition. */
  let { scanned, oninspect }: { scanned: boolean; oninspect: (system: System) => void } = $props();

  /** The system being checked, in place of the list. */
  let system = $state.raw<System | null>(null);
  const listed = api.systems();
</script>

{#if system}
  <Back title={system.name} onback={() => (system = null)} />
  {#if system.inspection}
    {@const chosen = system}
    <section class="panel">
      <p>{s.inspection.intro}</p>
      {#if !scanned}<p class="muted">{s.inspection.scan}</p>{/if}
      <button class="primary" onclick={() => oninspect(chosen)}>{s.diagnostics.start}</button>
    </section>
  {:else}
    <SystemCheck {system} />
  {/if}
{:else}
  <section class="panel">
    <p class="muted">{scanned ? s.diagnostics.intro : s.diagnostics.scanFirst}</p>
    {#await listed then { systems, folder, problems }}
      <div class="cards">
        {#each systems as chosen (chosen.name)}
          <button class="card" onclick={() => (system = chosen)} disabled={!scanned && !chosen.inspection}>
            <span class="title">{chosen.name}</span>
            <span class="muted small">{chosen.inspection ? s.inspection.summary : s.diagnostics.checkpoints(chosen.checks.length)}</span>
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
