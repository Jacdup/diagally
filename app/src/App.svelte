<script lang="ts">
  import { api, type Card, type EcuView, type System } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  import Connect from "./Connect.svelte";
  import Diagnostics from "./Diagnostics.svelte";
  import Ecu from "./Ecu.svelte";
  import Icon from "./Icon.svelte";
  import Settings from "./Settings.svelte";
  import SystemCheck from "./SystemCheck.svelte";
  import Toast from "./Toast.svelte";
  import { allUtilities, bySection, openUtility, utilities } from "./utilities";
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
  let menu = $state.raw(utilities);
  allUtilities().then((all) => (menu = all), report);
  /** Diagnostics checks the ECUs a scan matched. */
  const diagnosable = $derived(view !== "connect" && cards.some((card) => card.matched !== "unknown"));

  function diagnose() {
    ecu = null;
    system = null;
    view = "diagnostics";
  }

  /** Closes the Utilities menu on a click elsewhere. */
  function outside(event: MouseEvent) {
    if (!(event.target as Element).closest(".menu")) showUtilities = false;
  }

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

<svelte:window
  onclick={outside}
  onkeydown={(event) => event.key === "Escape" && (showUtilities = false)}
/>

<header class="bar">
  {#if view !== "connect"}
    <button class="icon" onclick={back} aria-label={s.back} title={s.back}>
      <Icon name="back" />
    </button>
  {/if}
  <span class="brand">diagally</span>
  <nav class="menus">
    <button class:active={view === "diagnostics"} onclick={diagnose} disabled={!diagnosable}>
      {s.diagnostics.title}
    </button>
    <div class="menu">
      <button
        class="icon"
        aria-haspopup="menu"
        aria-expanded={showUtilities}
        aria-label={s.utilities.title}
        title={s.utilities.title}
        onclick={() => (showUtilities = !showUtilities)}
      >
        <Icon name="tools" />
      </button>
      {#if showUtilities}
        <div class="menu-list" role="menu">
          {#each bySection(menu) as [group, items] (group)}
            <div role="group" aria-label={group || undefined}>
              {#if group}<span class="menu-group" aria-hidden="true">{group}</span>{/if}
              {#each items as utility (utility.id)}
                <button
                  role="menuitem"
                  onclick={() => {
                    showUtilities = false;
                    openUtility(utility).catch(report);
                  }}>{utility.name}</button
                >
              {/each}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </nav>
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

<Toast />

{#if showSettings}
  <Settings bind:expert onclose={() => (showSettings = false)} />
{/if}
