<script lang="ts">
  import { api, type System } from "./api";
  import { s } from "./strings";

  let { onchoose }: { onchoose: (system: System) => void } = $props();

  const listed = api.systems();
</script>

<section class="panel">
  <h2>{s.diagnostics.title}</h2>
  <p class="muted">{s.diagnostics.intro}</p>
  {#await listed then { systems, folder, problems }}
    <div class="cards">
      {#each systems as system (system.name)}
        <button class="card" onclick={() => onchoose(system)}>
          <span class="title">{system.name}</span>
          <span class="muted small">{s.diagnostics.checkpoints(system.checks.length)}</span>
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
