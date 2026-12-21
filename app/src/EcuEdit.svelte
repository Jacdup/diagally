<script lang="ts">
  import { api, type Card, type EcuView, type Vehicles } from "./api";
  import { report } from "./notice.svelte";
  import Back from "./Back.svelte";
  import Database from "./Database.svelte";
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

{#if ecu && !scanOnly}
  <Back title={ecu.card.name} onback={() => (ecu = null)} />
  <Ecu {ecu} {expert} />
{:else}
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
