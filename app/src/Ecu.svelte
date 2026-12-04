<script lang="ts">
  import { api, type EcuView } from "./api";
  import { s } from "./strings";
  import Command from "./Command.svelte";
  import Faults from "./Faults.svelte";
  import Info from "./Info.svelte";
  import Live from "./Live.svelte";

  let { ecu, expert }: { ecu: EcuView; expert: boolean } = $props();

  type Tab = "live" | "faults" | "info" | "command";
  /** Commands typed by hand can change the ECU: Expert mode only. */
  const tabs = $derived<Tab[]>(expert ? ["live", "faults", "info", "command"] : ["live", "faults", "info"]);
  let chosen = $state<Tab>("live");
  const tab = $derived(tabs.includes(chosen) ? chosen : "live");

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
      <button role="tab" aria-selected={tab === name} class:active={tab === name} onclick={() => (chosen = name)}>
        {s.ecu[name]}
      </button>
    {/each}
  </div>
  {#if tab === "live"}
    <Live {ecu} {expert} />
  {:else if tab === "faults"}
    <Faults />
  {:else if tab === "command"}
    <Command ecu={ecu.card.name} />
  {:else}
    <Info {ecu} />
  {/if}
</div>
