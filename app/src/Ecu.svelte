<script lang="ts">
  import { api, type EcuView } from "./api";
  import Icon from "./Icon.svelte";
  import { s } from "./strings";
  import Command from "./Command.svelte";
  import Faults from "./Faults.svelte";
  import Info from "./Info.svelte";
  import Live from "./Live.svelte";

  let { ecu, expert, inventory }: { ecu: EcuView; expert: boolean; inventory: number } = $props();

  type Tab = "live" | "faults" | "info" | "command";
  /** Commands typed by hand can change the ECU: Write Mode only. */
  const tabs = $derived<Tab[]>(expert ? ["live", "faults", "info", "command"] : ["live", "faults", "info"]);
  let chosen = $state<Tab>("live");
  const tab = $derived(tabs.includes(chosen) ? chosen : "live");

  // Live keeps the ECU's session open by reading it; elsewhere tester present
  // does, every 1.5 s as in ddt4all.
  $effect(() => {
    if (tab === "live") return;
    // A slow adapter must not accumulate requests behind the current one.
    let pending = false;
    const timer = setInterval(async () => {
      if (pending) return;
      pending = true;
      try {
        await api.testerPresent();
      } catch {
        // The worker closes the vehicle and warns on persistent loss.
      } finally {
        pending = false;
      }
    }, 1500);
    return () => clearInterval(timer);
  });
</script>

<div class="ecu">
  <nav class="tabs" aria-label={ecu.card.name}>
    {#each tabs as name (name)}
      <button aria-current={tab === name} onclick={() => (chosen = name)}>
        <Icon {name} />{s.ecu[name]}
      </button>
    {/each}
  </nav>
  {#if tab === "live"}
    <Live {ecu} {expert} />
  {:else if tab === "faults"}
    {#key inventory}<Faults {expert} />{/key}
  {:else if tab === "command"}
    <Command ecu={ecu.card.name} />
  {:else}
    <Info {ecu} />
  {/if}
</div>
