<script lang="ts">
  import { api, type Card, type EcuView, type Vehicles } from "./api";
  import { report } from "./notice.svelte";
  import Back from "./Back.svelte";
  import Database from "./Database.svelte";
  import DefinitionEditor from "./DefinitionEditor.svelte";
  import { operating } from "./operations";
  import { s } from "./strings";
  import Ecu from "./Ecu.svelte";
  import Vehicle from "./Vehicle.svelte";

  /** The database, the car's ECUs as a scan found them, then the one opened. */
  let {
    database = $bindable(),
    vehicles = $bindable(),
    vehicle = $bindable(),
    cards = $bindable(),
    searched = $bindable(),
    ecu = $bindable(),
    expert,
    scanOnly = false,
  }: {
    /** The open database's path; empty until one is. */
    database: string;
    vehicles: [string, string][];
    vehicle: string;
    cards: Card[];
    /** Closest matches were searched for since the last scan. */
    searched: boolean;
    ecu: EcuView | null;
    expert: boolean;
    scanOnly?: boolean;
  } = $props();

  let editing = $state(false);
  let visited = $state(false);

  /** Another database: the last scan's ECUs were the previous one's. */
  function opened(found: Vehicles) {
    ecu = null;
    vehicles = found.vehicles;
    vehicle = found.vehicle;
    cards = [];
    searched = false;
  }

  async function open(card: Card) {
    try {
      ecu = await api.openEcu(card);
    } catch (error) {
      report(error);
    }
  }
</script>

{#if !scanOnly}
  <nav class="tabs" aria-label={s.screens.ecu}>
    <button aria-current={!editing} disabled={$operating} onclick={() => editing = false}>{s.editor.vehicle}</button>
    <button aria-current={editing} disabled={$operating} onclick={() => { visited = true; editing = true; }}>{s.editor.title}</button>
  </nav>
  {#if visited}
    <div hidden={!editing}>
      {#key database}<DefinitionEditor loaded={!!database} />{/key}
    </div>
  {/if}
{/if}

{#if !editing && ecu && !scanOnly}
  <Back title={ecu.card.name} onback={() => (ecu = null)} />
  <Ecu {ecu} {expert} />
{:else if !editing}
  <Database bind:path={database} onopened={opened} />
  {#if database}
    <Vehicle
      {vehicles}
      bind:vehicle
      {scanOnly}
      bind:cards={() => cards, (next) => { ecu = null; cards = next; }}
      bind:searched
      onopen={open}
      onopened={(chosen) => (ecu = chosen)}
    />
  {/if}
{/if}
