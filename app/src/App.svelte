<script lang="ts">
  import { api, type Card, type EcuView } from "./api";
  import { report } from "./notice.svelte";
  import { screens, type ScreenId } from "./screens";
  import { s } from "./strings";
  import type { Units } from "./units";
  import Connect from "./Connect.svelte";
  import Dashboards from "./Dashboards.svelte";
  import Diagnostics from "./Diagnostics.svelte";
  import EcuEdit from "./EcuEdit.svelte";
  import Icon from "./Icon.svelte";
  import Logs from "./Logs.svelte";
  import Menu from "./Menu.svelte";
  import Settings from "./Settings.svelte";
  import Toast from "./Toast.svelte";
  import { allUtilities, bySection, openUtility, utilities } from "./utilities";

  // What the screens share: the connection, the last scan, the ECU open, and settings.
  let active = $state<ScreenId>("ecu");
  /** The adapter's identity; empty while not connected. */
  let adapter = $state("");
  let vehicles = $state<[string, string][]>([]);
  let vehicle = $state("");
  let cards = $state<Card[]>([]);
  let searched = $state(false);
  let ecu = $state<EcuView | null>(null);
  let expert = $state(false);
  let units = $state<Units>(localStorage.getItem("units") === "imperial" ? "imperial" : "metric");
  let showSettings = $state(false);
  let main: HTMLElement;
  let menu = $state.raw(utilities);
  allUtilities().then((all) => (menu = all), report);

  $effect(() => localStorage.setItem("units", units));

  const screen = $derived(screens.find((screen) => screen.id === active) ?? screens[0]);
  const connected = $derived(adapter !== "");
  /** Diagnostics checks the ECUs a scan matched. */
  const scanned = $derived(connected && cards.some((card) => card.matched !== "unknown"));

  // Each screen, and each ECU opened, starts at its top.
  $effect(() => {
    void [active, ecu];
    main.scrollTo(0, 0);
  });

  function onconnected(identity: string, list: [string, string][], last: string) {
    adapter = identity;
    vehicles = list;
    vehicle = last;
    cards = [];
    searched = false;
    ecu = null;
  }

  function disconnect() {
    adapter = "";
    cards = [];
    ecu = null;
    api.disconnect().catch(report);
  }
</script>

<header class="bar">
  <nav class="menus">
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
  <span class="grow"></span>
  {#if expert}
    <span class="tag warn">{s.settingsPanel.expert}</span>
  {/if}
  {#if connected}
    <span class="connection" title={adapter}>{s.connectedTo(adapter)}</span>
    <button onclick={disconnect}>{s.disconnect}</button>
  {/if}
</header>

<div class="body">
  <nav class="rail" aria-label={s.screens.label}>
    {#each screens as item (item.id)}
      {@const waiting = item.needs === "scan" && !scanned}
      <button
        aria-current={item.id === active ? "page" : undefined}
        disabled={waiting}
        title={waiting ? s.diagnostics.scanFirst : undefined}
        onclick={() => (active = item.id)}
      >
        <Icon name={item.icon} />{s.screens[item.id]}
      </button>
    {/each}
  </nav>

  <main bind:this={main}>
    {#if screen.needs && !connected}
      <Connect {onconnected} />
    {:else if screen.needs === "scan" && !scanned}
      <p class="muted">{s.diagnostics.scanFirst}</p>
    {:else if active === "ecu"}
      <EcuEdit {vehicles} bind:vehicle bind:cards bind:searched bind:ecu {expert} />
    {:else if active === "diagnostics"}
      <Diagnostics />
    {:else if active === "dashboards"}
      <Dashboards {units} />
    {:else if active === "logs"}
      <Logs {units} />
    {/if}
  </main>
</div>

<Toast />

{#if showSettings}
  <Settings bind:expert bind:units onclose={() => (showSettings = false)} />
{/if}
