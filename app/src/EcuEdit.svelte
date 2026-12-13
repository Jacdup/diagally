<script lang="ts">
  import { api, type Card, type EcuView } from "./api";
  import { report } from "./notice.svelte";
  import Back from "./Back.svelte";
  import Ecu from "./Ecu.svelte";
  import Vehicle from "./Vehicle.svelte";

  /** The car's ECUs as a scan found them, then the one opened. */
  let {
    vehicles,
    vehicle = $bindable(),
    cards = $bindable(),
    searched = $bindable(),
    ecu = $bindable(),
    expert,
  }: {
    vehicles: [string, string][];
    vehicle: string;
    cards: Card[];
    /** Closest matches were searched for since the last scan. */
    searched: boolean;
    ecu: EcuView | null;
    expert: boolean;
  } = $props();

  async function open(card: Card) {
    try {
      ecu = await api.openEcu(card);
    } catch (error) {
      report(error);
    }
  }
</script>

{#if ecu}
  <Back title={ecu.card.name} onback={() => (ecu = null)} />
  <Ecu {ecu} {expert} />
{:else}
  <Vehicle
    {vehicles}
    bind:vehicle
    bind:cards
    bind:searched
    onopen={open}
    onopened={(opened) => (ecu = opened)}
  />
{/if}
