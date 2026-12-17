<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type EthernetCar, type Port } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  import Segmented from "./Segmented.svelte";

  let {
    onconnected,
  }: { onconnected: (adapter: string, vehicles: [string, string][], vehicle: string) => void } =
    $props();

  /** The port of cars' diagnostic gateways. */
  const DOIP_PORT = ":13400";
  /** What the backend opens as the simulated vehicle. */
  const SIMULATOR = "Simulator";

  let mode = $state<keyof typeof s.connect.modes>("usb");
  let speed = $state<keyof typeof s.connect.rates>("auto");
  let ports = $state<Port[]>([]);
  let port = $state("");
  let wifi = $state("192.168.0.10:35000");
  let cars = $state<EthernetCar[]>([]);
  let car = $state("");
  let looking = $state(false);
  let database = $state("");
  let busy = $state(false);

  // Ports the system doesn't say the type of show under both USB and Bluetooth.
  const listed = $derived(ports.filter((p) => p.kind === mode || p.kind === "other"));
  const target = $derived.by(() => {
    if (mode === "demo") return SIMULATOR;
    if (mode === "wifi") return wifi.trim();
    if (mode === "ethernet") return cars.length ? car : "";
    return port;
  });

  $effect(() => {
    if (!listed.some((p) => p.name === port)) port = listed[0]?.name ?? "";
  });

  $effect(() => {
    if (mode === "ethernet") lookForCars();
  });

  onMount(async () => {
    try {
      const [saved, found] = await Promise.all([api.settings(), api.adapters()]);
      ports = found;
      database = saved.database;
      if (saved.adapter === SIMULATOR) {
        mode = "demo";
      } else if (saved.adapter.endsWith(DOIP_PORT)) {
        car = saved.adapter;
        mode = "ethernet";
      } else if (saved.adapter.includes(":")) {
        mode = "wifi";
        wifi = saved.adapter;
      } else if (saved.adapter) {
        const kind = found.find((p) => p.name === saved.adapter)?.kind;
        mode = kind === "bluetooth" ? "bluetooth" : "usb";
        port = saved.adapter;
      }
    } catch (error) {
      report(error);
    }
  });

  async function refresh() {
    try {
      ports = await api.adapters();
    } catch (error) {
      report(error);
    }
  }

  async function lookForCars() {
    looking = true;
    try {
      cars = await api.carsOnEthernet();
      if (cars.length && !cars.some((found) => found.address === car)) car = cars[0].address;
    } catch (error) {
      report(error);
    } finally {
      looking = false;
    }
  }

  async function browse() {
    const path = await open({
      filters: [
        { name: s.connect.database, extensions: ["zip"] },
        { name: s.connect.ddt2000Folder, extensions: ["xml"] },
      ],
    });
    if (typeof path === "string") database = path;
  }

  async function connect(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    try {
      const automatic = mode === "demo" || mode === "ethernet" || speed === "auto";
      const done = await api.connect(target, database, automatic ? null : speed === "fast" ? 500 : 250);
      onconnected(done.adapter, done.vehicles, done.vehicle);
    } catch (error) {
      report(error);
    } finally {
      busy = false;
    }
  }
</script>

<form class="panel narrow" onsubmit={connect}>
  <h1>{s.connect.title}</h1>
  <p class="muted">{s.connect.hint}</p>

  <div class="field">
    <span>{s.connect.connection}</span>
    <Segmented label={s.connect.connection} options={s.connect.modes} bind:value={mode} disabled={busy} />
  </div>

  {#if (mode === "usb" || mode === "bluetooth") && listed.length}
    <div class="field">
      <span>{s.connect.port}</span>
      <div class="row">
        <select bind:value={port} disabled={busy} aria-label={s.connect.port}>
          {#each listed as option (option.name)}
            <option value={option.name}>
              {option.description ? `${option.name} · ${option.description}` : option.name}
            </option>
          {/each}
        </select>
        <button type="button" onclick={refresh} disabled={busy}>{s.connect.refresh}</button>
      </div>
    </div>
  {:else if mode === "usb" || mode === "bluetooth"}
    <div class="field">
      <p class="muted small">{mode === "usb" ? s.connect.noUsb : s.connect.noBluetooth}</p>
      <button type="button" onclick={refresh} disabled={busy}>{s.connect.refresh}</button>
    </div>
  {:else if mode === "ethernet" && looking}
    <p class="muted small" role="status">{s.connect.lookingForCar}</p>
  {:else if mode === "ethernet" && cars.length}
    <div class="field">
      <span>{s.connect.car}</span>
      <div class="row">
        <select bind:value={car} disabled={busy} aria-label={s.connect.car}>
          {#each cars as option (option.address)}
            <option value={option.address}>{option.vin ? `${option.vin} · ${option.address}` : option.address}</option>
          {/each}
        </select>
        <button type="button" onclick={lookForCars} disabled={busy}>{s.connect.refresh}</button>
      </div>
    </div>
  {:else if mode === "ethernet"}
    <div class="field">
      <p class="muted small">{s.connect.noCar}</p>
      <button type="button" onclick={lookForCars} disabled={busy}>{s.connect.refresh}</button>
    </div>
  {:else if mode === "wifi"}
    <label class="field">
      <span>{s.connect.address}</span>
      <input bind:value={wifi} spellcheck="false" disabled={busy} />
    </label>
  {:else}
    <p class="muted small">{s.connect.demo}</p>
  {/if}

  {#if mode !== "demo" && mode !== "ethernet"}
    <div class="field">
      <span>{s.connect.canRate}</span>
      <Segmented label={s.connect.canRate} options={s.connect.rates} bind:value={speed} disabled={busy} />
    </div>
  {/if}

  <div class="field">
    <span>{s.connect.database}</span>
    <div class="row">
      <input
        readonly
        value={database}
        placeholder={s.connect.databaseHint}
        title={database}
        aria-label={s.connect.database}
      />
      <button type="button" onclick={browse} disabled={busy}>{s.connect.browse}</button>
    </div>
    {#if !database}<p class="muted small">{s.connect.needDatabase}</p>{/if}
  </div>

  <button class="primary wide" disabled={busy || !database || !target}>
    {busy ? s.connect.connecting : s.connect.connect}
  </button>
</form>
