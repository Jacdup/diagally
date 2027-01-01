<script lang="ts">
  import { api, type Card, type EcuView, type Vehicles } from "./api";
  import { report } from "./notice.svelte";
  import Utilities from "./Utilities.svelte";
  import Back from "./Back.svelte";
  import Database from "./Database.svelte";
  import { operating } from "./operations";
  import Icon from "./Icon.svelte";
  import { s } from "./strings";
  import Ecu from "./Ecu.svelte";
  import Vehicle from "./Vehicle.svelte";
  import type { VehicleProfile } from "./vehicleProfiles";

  /** The database, the car's ECUs as a scan found them, then the one opened. */
  let {
    profile,
    inventory,
    database = $bindable(),
    vehicles = $bindable(),
    vehicle = $bindable(),
    cards = $bindable(),
    searched = $bindable(),
    ecu = $bindable(),
    expert,
    scanOnly = false,
    tab = $bindable("vehicle"),
  }: {
    profile?: VehicleProfile;
    inventory: number;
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
    tab?: "vehicle" | "utilities" | "editor";
  } = $props();

  /** Another database: the last scan's ECUs were the previous one's. */
  function opened(found: Vehicles) {
    ecu = null;
    vehicles = found.vehicles;
    vehicle = "";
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
    <button aria-current={tab === "vehicle"} disabled={$operating} onclick={() => tab = "vehicle"}>
      <Icon name="vehicle" />{s.editor.vehicle}
    </button>
    <button aria-current={tab === "utilities"} disabled={$operating} onclick={() => tab = "utilities"}>
      <Icon name="tools" />{s.utilities.title}
    </button>
    <button aria-current={tab === "editor"} disabled={$operating} onclick={() => tab = "editor"}>
      <Icon name="editor" />{s.editor.title}
    </button>
  </nav>
{/if}

{#if tab === "utilities"}
  <Utilities />
{:else if tab === "vehicle" && ecu && !scanOnly}
  <Back title={ecu.card.name} onback={() => (ecu = null)} />
  <Ecu {ecu} {expert} {inventory} />
{:else if tab === "vehicle"}
  <Database bind:path={database} onopened={opened} />
  {#if database}
    <Vehicle
      {profile}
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
