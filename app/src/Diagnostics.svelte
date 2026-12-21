<script lang="ts">
  import { operating } from "./operations";
  import { type Card } from "./api";
  import { s } from "./strings";
  import DiagnosticReport from "./DiagnosticReport.svelte";
  import EcuFaults from "./EcuFaults.svelte";
  import ObdFaults from "./ObdFaults.svelte";
  import Readiness from "./Readiness.svelte";
  import SystemChecks from "./SystemChecks.svelte";

  /** `cards`: the ECUs ECU Edit's last scan found. */
  let { cards, expert, inventory, vehicle, adapter, ethernetVin }: {
    vehicle: string; inventory: number; cards: Card[]; expert: boolean; adapter: string; ethernetVin: string;
  } = $props();

  let exporting = $state(false);
  const tabs = ["obd", "ecu", "readiness", "systems"] as const;
  let tab = $state<(typeof tabs)[number]>("obd");

  /** The ECUs with a definition, whose faults and systems can be read. */
  const defined = $derived(cards.filter((card) => card.matched !== "unknown"));
</script>

{#if exporting}
  <DiagnosticReport {cards} {vehicle} {adapter} {ethernetVin} {inventory} onclose={() => (exporting = false)} />
{:else}
  <nav class="tabs" style:flex-wrap="wrap" aria-label={s.screens.diagnostics}>
    {#each tabs as name (name)}
      <button disabled={$operating} aria-current={tab === name} onclick={() => (tab = name)}>{s.diagnostics.tabs[name]}</button>
    {/each}
    <span class="grow"></span>
    <button disabled={$operating} onclick={() => (exporting = true)}>{s.diagnosticReport.export}</button>
  </nav>
  {#if tab === "obd"}
    <ObdFaults {expert} />
  {:else if tab === "ecu"}
    <EcuFaults cards={defined} />
  {:else if tab === "readiness"}
    <Readiness />
  {:else}
    {#key inventory}<SystemChecks scanned={defined.length > 0} />{/key}
  {/if}
{/if}
