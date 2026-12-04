<script lang="ts">
  import { api, type Card, type EcuView, type System } from "./api";
  import { notice, report } from "./notice.svelte";
  import { s } from "./strings";
  import Connect from "./Connect.svelte";
  import Diagnostics from "./Diagnostics.svelte";
  import Ecu from "./Ecu.svelte";
  import Icon from "./Icon.svelte";
  import Settings from "./Settings.svelte";
  import Utilities from "./Utilities.svelte";
  import SystemCheck from "./SystemCheck.svelte";
  import Vehicle from "./Vehicle.svelte";

  let view = $state<"connect" | "vehicle" | "ecu" | "diagnostics">("connect");
  let adapter = $state("");
  let vehicles = $state<[string, string][]>([]);
  let vehicle = $state("");
  let cards = $state<Card[]>([]);
  let searched = $state(false);
  let ecu = $state<EcuView | null>(null);
  /** The system being checked, in Diagnostics. */
  let system = $state.raw<System | null>(null);
  let expert = $state(false);
  let showSettings = $state(false);
  let showUtilities = $state(false);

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
    } else if (view === "diagnostics") {
      if (system) system = null;
      else view = "vehicle";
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
      {:else if view === "diagnostics"}
        <span class="sep">/</span><span>{s.diagnostics.title}</span>
        {#if system}<span class="sep">/</span><span>{system.name}</span>{/if}
      {/if}
    </span>
  {/if}
  <span class="grow"></span>
  {#if view === "vehicle" && cards.some((card) => card.matched !== "unknown")}
    <button onclick={() => (view = "diagnostics")}>{s.diagnostics.title}</button>
  {/if}
  {#if expert}
    <span class="tag warn">{s.settingsPanel.expert}</span>
  {/if}
  <button class="icon" onclick={() => (showUtilities = true)} aria-label={s.utilities.title} title={s.utilities.title}>
    <Icon name="tools" />
  </button>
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
  {:else if view === "diagnostics"}
    {#if system}
      <SystemCheck {system} />
    {:else}
      <Diagnostics onchoose={(chosen) => (system = chosen)} />
    {/if}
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

{#if showUtilities}
  <Utilities connected={view !== "connect"} {expert} onclose={() => (showUtilities = false)} />
{/if}

{#if showSettings}
  <Settings bind:expert onclose={() => (showSettings = false)} />
{/if}
