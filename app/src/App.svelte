<script lang="ts">
  import { FaultScans } from "./faults";
  import { onMount, setContext } from "svelte";
  import { operations, operating } from "./operations";
  import { api, type Card, type EcuView } from "./api";
  import { report } from "./notice.svelte";
  import { screens, type ScreenId } from "./screens";
  import { s } from "./strings";
  import type { Units } from "./units";
  import Connect from "./Connect.svelte";
  import Dashboards from "./Dashboards.svelte";
  import Diagnostics, { type DiagnosticTab } from "./Diagnostics.svelte";
  import EcuEdit from "./EcuEdit.svelte";
  import Icon from "./Icon.svelte";
  import Logs from "./Logs.svelte";
  import Menu from "./Menu.svelte";
  import Settings from "./Settings.svelte";
  import Toast from "./Toast.svelte";
  import { allUtilities, bySection, openUtility, utilities } from "./utilities";

  // What the screens share: the connection, the database, the last scan, the ECU
  // open, and settings.
  const scans = setContext(FaultScans, new FaultScans());
  let diagnosticTab = $state<DiagnosticTab>("obd");
  let active = $state<ScreenId>(screens[0].id);
  /** The adapter's identity; empty while not connected. */
  let adapter = $state("");
  /** The open database's path; empty until one is opened. */
  let database = $state("");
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

  // Each screen, and each ECU opened, starts at its top.
  $effect(() => {
    void [active, ecu];
    main.scrollTo(0, 0);
  });

  onMount(() => {
    const listener = api.onInventoryInvalidated(() => {
      ecu = null;
      scans.reset();
      inventory++;
      cards = [];
      searched = false;
    }).catch(report);
    return () => { listener.then((stop) => stop?.()); };
  });

  function onconnected(identity: string) {
    scans.reset();
    diagnosticTab = "obd";
    adapter = identity;
    database = "";
    vehicles = [];
    cards = [];
    searched = false;
    ecu = null;
  }

  let inventory = $state(0);
  let disconnecting = $state(false);
  function disconnect() {
    disconnecting = true;
    adapter = "";
    database = "";
    cards = [];
    ecu = null;
    operations.run(api.disconnect).catch(report).finally(() => (disconnecting = false));
  }
</script>

<header class="bar">
  <nav class="menus">
    <Menu disabled={$operating}>
      {#snippet label()}<Icon name="tools" />{s.utilities.title}{/snippet}
      {#each bySection(menu) as [group, items] (group)}
        <div role="group" aria-label={group || undefined}>
          {#if group}<span class="menu-group" aria-hidden="true">{group}</span>{/if}
          {#each items as utility (utility.id)}
            <button disabled={$operating} onclick={() => openUtility(utility).catch(report)}>{utility.name}</button>
          {/each}
        </div>
      {/each}
    </Menu>
    <button disabled={$operating} onclick={() => (showSettings = true)}>
      <Icon name="settings" />{s.settings}
    </button>
  </nav>
  <span class="grow"></span>
  {#if expert}
    <span class="tag warn">{s.settingsPanel.expert}</span>
  {/if}
  {#if connected}
    <span class="connection" title={adapter}>{s.connectedTo(adapter)}</span>
    <button disabled={$operating} onclick={disconnect}>{s.disconnect}</button>
  {/if}
</header>

<div class="body">
  <nav class="rail" aria-label={s.screens.label}>
    {#each screens as item (item.id)}
      <button disabled={$operating} aria-current={item.id === active ? "page" : undefined} onclick={() => (active = item.id)}>
        <Icon name={item.icon} />{s.screens[item.id]}
      </button>
    {/each}
  </nav>

  <main bind:this={main}>
    {#if disconnecting}
      <p role="status">{s.disconnect}</p>
    {:else if screen.needs && !connected}
      <Connect {onconnected} />
    {:else if active === "ecu"}
      <EcuEdit bind:database bind:vehicles bind:vehicle bind:cards bind:searched bind:ecu {expert} />
    {:else if active === "diagnostics"}
      <Diagnostics bind:tab={diagnosticTab} {cards} {expert} {inventory}>
        <EcuEdit scanOnly bind:database bind:vehicles bind:vehicle bind:cards bind:searched bind:ecu {expert} />
      </Diagnostics>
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
