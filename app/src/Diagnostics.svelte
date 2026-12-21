<script module lang="ts">
  const tabs = ["obd", "ecu", "live", "readiness", "systems"] as const;
  export type DiagnosticTab = (typeof tabs)[number];
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import { operating } from "./operations";
  import Dashboards from "./Dashboards.svelte";
  import type { Units } from "./units";
  import { type api, type Card } from "./api";
  import { s } from "./strings";
  import DiagnosticReport from "./DiagnosticReport.svelte";
  import EcuFaults from "./EcuFaults.svelte";
  import ObdFaults from "./ObdFaults.svelte";
  import Readiness from "./Readiness.svelte";
  import SystemChecks from "./SystemChecks.svelte";

  let exporting = $state(false);
  let { units, read, cards, expert, inventory, children, tab = $bindable() }: {
    units: Units;
    read: typeof api.obdRead;
    cards: Card[];
    expert: boolean;
    inventory: number;
    children: Snippet;
    tab: DiagnosticTab;
  } = $props();

  /** The ECUs with a definition, whose faults and systems can be read. */
  const defined = $derived(cards.filter((card) => card.matched !== "unknown"));
</script>

{#if exporting}
  <DiagnosticReport {cards} {inventory} onclose={() => (exporting = false)} />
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
  {:else if tab === "live"}
    <Dashboards {units} {read} mode="live" />
  {:else if tab === "ecu"}
    {@render children()}
    {#key cards}
      {#if cards.length}<EcuFaults cards={defined} {expert} />{/if}
    {/key}
  {:else if tab === "readiness"}
    <Readiness />
  {:else}
    {#key inventory}<SystemChecks scanned={defined.length > 0} />{/key}
  {/if}
{/if}
