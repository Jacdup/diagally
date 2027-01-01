<script module lang="ts">
  const tabs = ["obd", "ecu", "readiness", "systems"] as const;
  export type DiagnosticTab = (typeof tabs)[number];
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import { operating } from "./operations";
  import type { Card, System } from "./api";
  import Icon from "./Icon.svelte";
  import { s } from "./strings";
  import DiagnosticReport from "./DiagnosticReport.svelte";
  import EcuFaults from "./EcuFaults.svelte";
  import ObdFaults from "./ObdFaults.svelte";
  import Readiness from "./Readiness.svelte";
  import SystemChecks from "./SystemChecks.svelte";

  let exporting = $state.raw<"general" | System>();
  let { cards, expert, inventory, demo, children, tab = $bindable() }: {
    demo: boolean;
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
  <DiagnosticReport {cards} {inventory} {demo} inspection={exporting === "general" ? undefined : exporting}
    onclose={() => (exporting = undefined)} />
{:else}
  <nav class="tabs" aria-label={s.screens.diagnostics}>
    {#each tabs as name (name)}
      <button disabled={$operating} aria-current={tab === name} onclick={() => (tab = name)}>
        <Icon {name} />{s.diagnostics.tabs[name]}
      </button>
    {/each}
    <span class="grow"></span>
    <button disabled={$operating} onclick={() => (exporting = "general")}>
      <Icon name="export" />{s.diagnosticReport.export}
    </button>
  </nav>
  {#if tab === "obd"}
    {#key inventory}<ObdFaults {expert} />{/key}
  {:else if tab === "ecu"}
    {@render children()}
    {#key inventory}
      {#key cards}
        {#if cards.length}<EcuFaults cards={defined} {expert} />{/if}
      {/key}
    {/key}
  {:else if tab === "readiness"}
    {#key inventory}<Readiness />{/key}
  {:else}
    {#key inventory}
      <SystemChecks scanned={defined.length > 0} oninspect={(system) => (exporting = system)} />
    {/key}
  {/if}
{/if}
