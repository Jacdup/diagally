<script lang="ts">
  import { api, type System } from "./api";
  import { s } from "./strings";
  import Back from "./Back.svelte";
  import SystemCheck from "./SystemCheck.svelte";

  /** The system being checked; while none is, the list to choose from. */
  let system = $state.raw<System | null>(null);

  const listed = api.systems();
</script>

{#if system}
  <Back title={system.name} onback={() => (system = null)} />
  <SystemCheck {system} />
{:else}
  <section class="panel">
    <h2>{s.diagnostics.title}</h2>
    <p class="muted">{s.diagnostics.intro}</p>
    {#await listed then { systems, folder, problems }}
      <div class="cards">
        {#each systems as chosen (chosen.name)}
          <button class="card" onclick={() => (system = chosen)}>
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
