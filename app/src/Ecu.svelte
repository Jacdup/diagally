<script lang="ts">
  import { api, type EcuView } from "./api";
  import { s } from "./strings";
  import Faults from "./Faults.svelte";
  import Info from "./Info.svelte";
  import Live from "./Live.svelte";

  let { ecu, expert }: { ecu: EcuView; expert: boolean } = $props();

  const tabs = ["live", "faults", "info"] as const;
  let tab = $state<(typeof tabs)[number]>("live");

  // Live keeps the ECU's session open by reading it; elsewhere tester present
  // does, every 1.5 s as in ddt4all.
  $effect(() => {
    if (tab === "live") return;
    const timer = setInterval(() => api.testerPresent().catch(() => {}), 1500);
    return () => clearInterval(timer);
  });
</script>

<div class="ecu">
  <div class="tabs" role="tablist">
    {#each tabs as name (name)}
      <button role="tab" aria-selected={tab === name} class:active={tab === name} onclick={() => (tab = name)}>
        {s.ecu[name]}
      </button>
    {/each}
  </div>
  {#if tab === "live"}
    <Live {ecu} {expert} />
  {:else if tab === "faults"}
    <Faults />
  {:else}
    <Info {ecu} />
  {/if}
</div>
