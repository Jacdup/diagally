<script lang="ts">
  import { api, type Card, type EcuView } from "./api";
  import { notice, report } from "./notice.svelte";
  import { s } from "./strings";
  import Connect from "./Connect.svelte";
  import Ecu from "./Ecu.svelte";
  import Icon from "./Icon.svelte";
  import Settings from "./Settings.svelte";
  import Vehicle from "./Vehicle.svelte";

  let view = $state<"connect" | "vehicle" | "ecu">("connect");
  let adapter = $state("");
  let vehicles = $state<[string, string][]>([]);
  let vehicle = $state("");
  let cards = $state<Card[]>([]);
  let searched = $state(false);
  let ecu = $state<EcuView | null>(null);
  let expert = $state(false);
  let showSettings = $state(false);

  function connected(identity: string, list: [string, string][], last: string) {
    adapter = identity;
    vehicles = list;
    vehicle = last;
    cards = [];
    searched = false;
    view = "vehicle";
  }

  async function open(card: Card) {
    try {
      ecu = await api.openEcu(card);
      view = "ecu";
    } catch (error) {
      report(error);
    }
  }

  function back() {
    if (view === "ecu") {
      view = "vehicle";
      ecu = null;
    } else {
      view = "connect";
      api.disconnect().catch(report);
    }
  }
</script>

<header class="bar">
  {#if view !== "connect"}
    <button class="icon" onclick={back} aria-label={s.back} title={s.back}>
      <Icon name="back" />
    </button>
  {/if}
  <span class="brand">diagally</span>
  {#if view !== "connect"}
    <span class="crumbs">
      <span>{adapter}</span>
      {#if view === "ecu" && ecu}
        <span class="sep">/</span><span>{ecu.card.name}</span>
      {/if}
    </span>
  {/if}
  <span class="grow"></span>
  {#if expert}
    <span class="tag warn">{s.settingsPanel.expert}</span>
  {/if}
  <button class="icon" onclick={() => (showSettings = true)} aria-label={s.settings} title={s.settings}>
    <Icon name="settings" />
  </button>
</header>

<main>
  {#if view === "connect"}
    <Connect onconnected={connected} />
  {:else if view === "vehicle"}
    <Vehicle
      {vehicles}
      bind:vehicle
      bind:cards
      bind:searched
      onopen={open}
      onopened={(opened) => {
        ecu = opened;
        view = "ecu";
      }}
    />
  {:else if ecu}
    <Ecu {ecu} {expert} />
  {/if}
</main>

{#if notice.message}
  <div class="toast" role="alert">
    <span>{notice.message}</span>
    <button class="icon" onclick={() => (notice.message = "")} aria-label={s.dismiss}>
      <Icon name="close" />
    </button>
  </div>
{/if}

{#if showSettings}
  <Settings bind:expert onclose={() => (showSettings = false)} />
{/if}
