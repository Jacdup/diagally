<script lang="ts">
  import { FaultScans } from "./faults";
  import { onMount, setContext } from "svelte";
  import { operations, operating } from "./operations";
  import { availableGauges, savedGauges } from "./dashboards";
  import { TripSampler } from "./trips";
  import { reportVin } from "./diagnosticReport";
  import { carLabel, confirmProfile, updateCarLinks, type Vehicle, type VehicleProfile } from "./vehicleProfiles";
  import { api, type Card, type EcuView, type SavedCar, type Trip } from "./api";
  import { confirm, report, say } from "./notice.svelte";
  import ProfileEditor from "./ProfileEditor.svelte";
  import { screens, type ScreenId } from "./screens";
  import { s } from "./strings";
  import type { Units } from "./units";
  import Connect from "./Connect.svelte";
  import Overview from "./Overview.svelte";
  import LanguageSelector from "./LanguageSelector.svelte";
  import Dashboards from "./Dashboards.svelte";
  import Diagnostics, { type DiagnosticTab } from "./Diagnostics.svelte";
  import EcuEdit from "./EcuEdit.svelte";
  import DefinitionEditor from "./DefinitionEditor.svelte";
  import Icon from "./Icon.svelte";
  import Logs from "./Logs.svelte";
  import Settings from "./Settings.svelte";
  import Toast from "./Toast.svelte";

  // What the screens share: the connection, the database, the last scan, the ECU
  // open, and settings.
  const scans = setContext(FaultScans, new FaultScans());
  let diagnosticTab = $state<DiagnosticTab>("obd");
  let active = $state<ScreenId>(screens[0].id);
  let ecuTab = $state<"vehicle" | "utilities" | "editor">("vehicle");
  let editorVisited = $state(false);
  $effect(() => {
    if (ecuTab === "editor") editorVisited = true;
  });
  /** The adapter's identity; empty while not connected. */
  let adapter = $state("");
  /** The open database's path; empty until one is opened. */
  let database = $state("");
  let vehicles = $state<[string, string][]>([]);
  let vehicle = $state("");
  let profile = $state.raw<VehicleProfile>();
  let cars = $state.raw<SavedCar[]>([]);
  let showCars = $state(false);
  const selected = $derived(carLabel(profile?.choice));
  let cards = $state<Card[]>([]);
  const coverage = $derived(cards.filter(card => !card.alias));
  function replaceCards(next: Card[]) {
    scans.reset();
    cards = next;
  }
  let searched = $state(false);
  let ecu = $state<EcuView | null>(null);
  let expert = $state(false);
  let units = $state<Units>(localStorage.getItem("units") === "imperial" ? "imperial" : "metric");
  let showSettings = $state(false);
  let main: HTMLElement;

  $effect(() => localStorage.setItem("units", units));

  const screen = $derived(screens.find((screen) => screen.id === active) ?? screens[0]);
  const connected = $derived(adapter !== "");
  const demo = $derived(adapter === "Simulator");
  const connectionStatus = $derived(connected ? s.connectedTo(demo ? s.connect.modes.demo : adapter) : s.disconnected);

  // The recorder lives above the rail. Dashboard reads double as trip samples.
  let trip = $state.raw<Trip>();
  let starting = $state(false);
  const sampler = new TripSampler();

  async function read(pids: number[]) {
    const current = trip;
    const reading = await sampler.read(api.obdRead, pids, current);
    if (current && trip?.generation === current.generation) {
      if (reading.generation !== current.generation || reading.problem) {
        trip = undefined;
        report(reading.problem ? s.logs.saveFailed : s.logs.interrupted);
      }
    }
    return reading;
  }

  async function toggleRecording() {
    if (trip) {
      try {
        await sampler.stop(async () => {
          try {
            if (trip) await read([]);
          } catch {
            report(s.logs.interrupted);
          }
        }, api.flushTrips);
      } catch {
        report(s.logs.saveFailed);
      } finally {
        trip = undefined;
      }
      return;
    }
    starting = true;
    try {
      await sampler.finish();
      const { generation, pids: available } = await api.obdPids();
      const chosen = savedGauges(localStorage.getItem("logValues"), []);
      const pids = availableGauges(chosen, available).map((pid) => pid.id);
      const { value: vin } = reportVin(await api.vehicleInformation());
      const next = { generation, vin, pids };
      const first = await sampler.read(api.obdRead, [], { ...next, start: true });
      if (first.problem) {
        report(s.logs.saveFailed);
        return;
      }
      if (first.generation !== generation) {
        report(s.logs.unavailable);
        return;
      }
      if (!Object.keys(first.values).length) {
        report(s.logs.unsupported);
        return;
      }
      trip = { ...next, demo: first.demo };
    } catch {
      report(s.logs.unavailable);
    } finally {
      starting = false;
    }
  }

  $effect(() => {
    const current = trip;
    if (!current) return;
    const timer = setInterval(async () => {
      if (current !== trip || $operating || !sampler.due(performance.now())) return;
      try {
        await read([]);
      } catch {
        if (trip === current) {
          trip = undefined;
          report(s.logs.interrupted);
        }
      }
    }, 1000);
    return () => clearInterval(timer);
  });

  // Each screen, and each ECU opened, starts at its top.
  $effect(() => {
    void [active, ecu, connected];
    main.scrollTo(0, 0);
  });

  onMount(() => {
    api.cars().then(result => cars = result, report);
    // Writes can also originate in a separate plugin or macro window.
    const writes = api.onFaultsInvalidated(() => {
      scans.reset();
      inventory++;
    }).catch(report);
    const listener = api.onInventoryInvalidated((change) => {
      // The invoking command installs the replacement inventory itself.
      if (change.kind === "CarLoaded") return;
      if (change.kind !== "DatabaseOpened" && change.kind !== "ProjectChanged") {
        showCars = false;
        profile = undefined;
        vehicle = "";
      }
      if (change.kind === "CommunicationLost") {
        trip = undefined;
        report(s.vehicleLost);
      } else if (change.kind === "Disconnected") {
        report(s.lost);
        trip = undefined;
        adapter = "";
        database = "";
      } else if (change.kind === "Reconnected" && connected) {
        adapter = change.identity;
        say(s.reconnected);
      }
      ecu = null;
      scans.reset();
      inventory++;
      if (change.kind !== "DatabaseOpened") {
        cards = [];
        searched = false;
      }
    }).catch(report);
    return () => {
      listener.then((stop) => stop?.());
      writes.then((stop) => stop?.());
    };
  });

  function onconnected(identity: string) {
    vehicle = "";
    scans.reset();
    inventory++;
    diagnosticTab = "obd";
    adapter = identity;
    ecuTab = "vehicle";
    database = "";
    vehicles = [];
    cards = [];
    searched = false;
    ecu = null;
    const saved = cars.find(car => car.name === profile?.choice?.name);
    if (saved?.scanned) openCar(saved);
  }

  function openCar(car: SavedCar) {
    operations.run(async () => {
      if (connected) {
        if (!database && car.scanned) {
          const path = (await api.settings()).database;
          if (!path) throw new Error(s.vehicleProfile.database);
          vehicles = (await api.openDatabase(path)).vehicles;
          database = path;
          cards = [];
          vehicle = "";
          searched = false;
        }
        const loaded = await api.loadCar(car.name);
        vehicle = loaded.vehicle;
        ecu = null;
        replaceCards(loaded.cards);
        searched = cards.some(card => card.reads);
        inventory++;
      }
      // Opening a saved scan is explicit. Only user confirmation links it to a live VIN.
      const { name, make, model } = car;
      profile = { identity: "pending", choice: { name, make, model } };
      showCars = false;
    }).catch(report);
  }

  function applyCar(choice?: Vehicle, action?: "save" | "edit") {
    operations.run(async () => {
      const current = profile ?? { identity: "pending" };
      if (action && choice?.name) {
        const { name, make, model } = choice;
        const previous = action === "edit" ? current.choice?.name : undefined;
        if (previous !== name && cars.some(car => car.name === name)
          && !(await confirm(s.vehicle.confirmReplace(name), s.vehicle.replace))) return;
        await api.saveCar({ name, make, model }, previous);
        cars = await api.cars();
        const linked = current.choice?.name === name ? name : previous;
        updateCarLinks(localStorage, { name, make, model }, linked);
        say(s.vehicle.saved(name));
      } else if (connected && current.choice && choice !== current.choice) {
        // A standard scan can exist even without an ECU inventory.
        if (cards.length || vehicle) await api.forgetVehicle("");
        vehicle = "";
        ecu = null;
        replaceCards([]);
        inventory++;
        searched = false;
      }
      profile = confirmProfile(current, choice, localStorage);
      showCars = false;
    }).catch(report);
  }

  let inventory = $state(0);
  let disconnecting = $state(false);
  const carBusy = $derived($operating || starting || !!trip || disconnecting);
  function disconnect() {
    profile = undefined;
    scans.reset();
    inventory++;
    trip = undefined;
    disconnecting = true;
    adapter = "";
    database = "";
    cards = [];
    ecu = null;
    operations.run(api.disconnect).catch(report).finally(() => (disconnecting = false));
  }
</script>

<header class="bar">
  <div class="brand">
    <svg viewBox="413 649 468 148" fill="currentColor" fill-rule="evenodd" role="img" aria-label={s.brand}>
      <use href="/diagally-logo.svg#diag" />
      <use href="/diagally-logo.svg#ally" />
    </svg>
  </div>
  <nav class="menus">
    <button disabled={carBusy} onclick={() => showCars = true}>
      <Icon name="vehicle" />{s.vehicleProfile.choose}
    </button>
    <button disabled={$operating} onclick={() => (showSettings = true)}>
      <Icon name="settings" />{s.settings}
    </button>
  </nav>
  {#if trip}<span class="tag fail" role="status">&#9679; {s.logs.active}</span>{/if}
  {#if expert}
    <span class="tag warn">{s.settingsPanel.expert}</span>
  {/if}
  <div class="adapter-controls">
    {#if connected || selected}
      <div class="adapter-info">
        <span class="connection" title={adapter}>{connectionStatus}</span>
        {#if selected}<strong class="car-name" title={selected}>{selected}</strong>{/if}
      </div>
    {/if}
    {#if connected}
      <button disabled={$operating} onclick={disconnect}>{s.disconnect}</button>
    {:else}
      <LanguageSelector compact />
    {/if}
    <span class="adapter-light" class:connected role="status" title={connectionStatus}>
      <span>{connectionStatus}</span>
    </span>
  </div>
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
    {:else if !connected && (screen.needs || active === "overview")}
      <Connect {onconnected} selectedCar={profile?.choice} />
    {:else if active === "overview"}
      {#key inventory}
        <Overview {adapter} cards={coverage} {inventory} hasDatabase={!!database} bind:profile
          ondiagnostics={(tab) => { diagnosticTab = tab; active = "diagnostics"; }} />
      {/key}
    {:else if active === "ecu"}
      <EcuEdit {profile} {inventory} bind:tab={ecuTab} bind:database bind:vehicles bind:vehicle bind:cards={() => cards, replaceCards} bind:searched bind:ecu {expert} />
    {:else if active === "diagnostics"}
      <Diagnostics bind:tab={diagnosticTab} cards={coverage} {expert} {inventory} {demo}>
        <EcuEdit scanOnly {profile} {inventory} bind:database bind:vehicles bind:vehicle bind:cards={() => cards, replaceCards} bind:searched bind:ecu {expert} />
      </Diagnostics>
    {:else if active === "dashboards"}
      {#key inventory}
        <Dashboards {units} {read} bind:profile {demo} />
      {/key}
    {:else if active === "logs"}
      <Logs {read} {units} {connected} {trip} {starting} {toggleRecording}
        onselection={(pids) => { if (trip) trip = { ...trip, pids }; }} />
    {/if}
    <!-- A draft belongs to the window. Only the available definitions follow the database. -->
    {#if editorVisited}
      <div hidden={!connected || active !== "ecu" || ecuTab !== "editor"}>
        <DefinitionEditor {database} />
      </div>
    {/if}
  </main>
</div>

<Toast />

{#if showCars}
  <ProfileEditor {profile} {cars} onopen={openCar} onapply={applyCar} onclose={() => showCars = false} />
{/if}

{#if showSettings}
  <Settings {connected} {connectionStatus} bind:expert bind:units onclose={() => (showSettings = false)} />
{/if}
