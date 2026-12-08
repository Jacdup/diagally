<script lang="ts">
  import { api, type Card, type EcuView, type System } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  import Connect from "./Connect.svelte";
  import Diagnostics from "./Diagnostics.svelte";
  import Ecu from "./Ecu.svelte";
  import Icon from "./Icon.svelte";
  import Menu from "./Menu.svelte";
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
  let main: HTMLElement;
  let menu = $state.raw(utilities);
  allUtilities().then((all) => (menu = all), report);
  /** Diagnostics checks the ECUs a scan matched. */
  const diagnosable = $derived(view !== "connect" && cards.some((card) => card.matched !== "unknown"));

  /** The page Back leaves; the first pages have none. */
  const page = $derived(view === "ecu" ? ecu?.card.name : view === "diagnostics" && (system?.name ?? s.diagnostics.title));

  // Each page starts at its top.
  $effect(() => {
    void [view, system];
    main.scrollTo(0, 0);
  });

  function diagnose() {
    ecu = null;
    system = null;
    view = "diagnostics";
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

<header class="bar">
  <span class="brand">diagally</span>
  <nav class="menus">
    <button
      aria-current={view === "diagnostics"}
      onclick={diagnose}
      disabled={!diagnosable}
      title={diagnosable ? undefined : s.diagnostics.scanFirst}
    >
      <Icon name="diagnostics" />{s.diagnostics.title}
    </button>
    <Menu>
      {#snippet label()}<Icon name="tools" />{s.utilities.title}{/snippet}
      {#each bySection(menu) as [group, items] (group)}
        <div role="group" aria-label={group || undefined}>
          {#if group}<span class="menu-group" aria-hidden="true">{group}</span>{/if}
          {#each items as utility (utility.id)}
            <button onclick={() => openUtility(utility).catch(report)}>{utility.name}</button>
          {/each}
        </div>
      {/each}
    </Menu>
    <button onclick={() => (showSettings = true)}>
      <Icon name="settings" />{s.settings}
    </button>
  </nav>
  {#if page}
    <div class="page">
      <button onclick={back}><Icon name="back" />{s.back}</button>
      <strong title={page}>{page}</strong>
    </div>
  {/if}
  <span class="grow"></span>
  {#if expert}
    <span class="tag warn">{s.settingsPanel.expert}</span>
  {/if}
  {#if view !== "connect"}
    <span class="connection" title={adapter}>{s.connectedTo(adapter)}</span>
  {/if}
  {#if view === "vehicle"}
    <button onclick={back}>{s.disconnect}</button>
  {/if}
</header>

<main bind:this={main}>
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
