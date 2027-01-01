<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { preset, presets } from "./connection";
  import { api, type EthernetCar, type Port, type Profile, type GatewayStatus } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  import Segmented from "./Segmented.svelte";
  import ScanHistory from "./ScanHistory.svelte";
  import { carLabel, linkedVehicleKey, type Vehicle } from "./vehicleProfiles";

  let { onconnected, selectedCar }: {
    onconnected: (adapter: string) => void;
    selectedCar?: Vehicle;
  } = $props();
  const vehicle = $derived(linkedVehicleKey(localStorage, selectedCar));
  let history = $state.raw<Vehicle>();
  const viewingHistory = $derived(!!vehicle && history === selectedCar);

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
  let manual = $state("");
  let profiles = $state<Record<string, Profile>>({});
  let profile = $state<Profile>(preset("auto"));
  const kinds = Object.keys(presets) as (keyof typeof presets)[];
  let status = $state<GatewayStatus>();
  const serial = $derived(mode === "usb" || mode === "bluetooth");
  let looking = $state(false);
  let busy = $state(false);
  let failed = $state("");

  // Ports the system doesn't say the type of show under both USB and Bluetooth.
  const listed = $derived(ports.filter((p) => p.kind === mode || p.kind === "other"));
  const target = $derived.by(() => {
    if (mode === "demo") return SIMULATOR;
    if (mode === "wifi") return wifi.trim();
    if (mode === "ethernet") return manual.trim() || (cars.length ? car : "");
    return port;
  });

  $effect(() => {
    if (!listed.some((p) => p.name === port)) port = listed[0]?.name ?? "";
  });

  $effect(() => {
    if (mode === "ethernet") lookForCars();
  });

  $effect(() => {
    const ethernet = mode === "ethernet";
    const saved = profiles[target];
    // Preserve explicitly chosen TLS while entering a manual address.
    const requireTls = ethernet && untrack(() => profile.tls);
    profile = saved && saved.ethernet === ethernet
      ? { ...preset("auto", ethernet), ...saved, kind: saved.kind || "auto", tls: saved.tls || requireTls }
      : { ...preset("auto", ethernet), tls: requireTls };
    status = undefined;
    failed = "";
  });

  async function inspect() {
    busy = true;
    status = undefined;
    try {
      status = await api.gatewayStatus(target, profile.timeout_ms);
    } catch {
      report(s.connect.noStatus);
    } finally {
      busy = false;
    }
  }

  onMount(async () => {
    try {
      const [saved, found] = await Promise.all([api.settings(), api.adapters()]);
      ports = found;
      profiles = saved.profiles ?? {};
      if (saved.adapter === SIMULATOR) {
        mode = "demo";
      } else if (saved.adapter.endsWith(DOIP_PORT) || profiles[saved.adapter]?.ethernet) {
        if (profiles[saved.adapter]?.manual || !saved.adapter.endsWith(DOIP_PORT)) manual = saved.adapter;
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
    } catch {
      report(s.connect.portsFailed);
    }
  });

  async function refresh() {
    try {
      ports = await api.adapters();
    } catch {
      report(s.connect.portsFailed);
    }
  }

  async function lookForCars() {
    looking = true;
    try {
      cars = await api.carsOnEthernet();
      if (cars.length && !cars.some((found) => found.address === car)) car = cars[0].address;
    } catch {
      report(s.connect.noCar);
    } finally {
      looking = false;
    }
  }

  async function connect(event: SubmitEvent) {
    event.preventDefault();
    failed = "";
    busy = true;
    try {
      const automatic = mode === "demo" || mode === "ethernet" || speed === "auto";
      const options = { ...$state.snapshot(profile), manual: mode === "ethernet" && !!manual.trim() };
      onconnected(await api.connect(target, automatic ? null : speed === "fast" ? 500 : 250, options));
    } catch {
      failed = s.connect.failed[mode];
    } finally {
      busy = false;
    }
  }

  function showFailure(message: HTMLElement) {
    message.scrollIntoView({ block: "center" });
  }
</script>

{#if viewingHistory && vehicle}
  <ScanHistory {vehicle} name={carLabel(selectedCar)} onback={() => history = undefined} />
{/if}
<form class="panel narrow" onsubmit={connect} hidden={viewingHistory}>
  <h1>{s.connect.title}</h1>
  {#if mode !== "demo"}<p class="muted">{s.connect.hint}</p>{/if}

  <div class="field">
    <span>{s.connect.connection}</span>
    <Segmented label={s.connect.connection} options={s.connect.modes}
      icons={{ usb: "usb", bluetooth: "bluetooth", wifi: "wifi", ethernet: "ethernet", demo: "demo" }}
      bind:value={mode} disabled={busy} />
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
        <select bind:value={car} disabled={busy || !!manual.trim()} aria-label={s.connect.car}>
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
      <Segmented label={s.connect.canRate} options={s.connect.rates}
        icons={{ auto: "auto", fast: "fast", slow: "slow" }}
        bind:value={speed} disabled={busy} />
    </div>
  {/if}

  {#if mode === "ethernet"}
    <label class="field">{s.connect.gateway}
      <input bind:value={manual} disabled={busy} spellcheck="false" placeholder={s.connect.gatewayHint} />
    </label>
    <label class="row"><input type="checkbox" bind:checked={profile.tls} disabled={busy} />{s.connect.secure}</label>
    <button type="button" disabled={busy || !target} onclick={inspect}>{s.connect.inspect}</button>
    {#if status}
      <p role="status">{status.sockets ? s.connect.capacity(...status.sockets) : ""}
        {status.power === 1 ? s.connect.ready : status.power === 0 ? s.connect.notReady : ""}
        {status.max_bytes != null ? s.connect.limit(status.max_bytes) : ""}
        {#if !status.sockets && status.power !== 1 && status.power !== 0}{s.connect.noStatus}{/if}
      </p>
    {/if}
  {/if}
  {#if mode !== "demo"}
    <details class="field">
      <summary>{s.connect.advanced}</summary>
      {#if serial}
        <label class="field">{s.connect.profile}
          <select value={profile.kind} disabled={busy}
            onchange={(event) => profile = preset(event.currentTarget.value as keyof typeof presets)}>
            {#each kinds as kind}<option value={kind}>{s.connect.types[kind]}</option>{/each}
          </select>
        </label>
      {/if}
      <label class="field">{s.connect.timeout}
        <input type="number" min="0" max={mode === "ethernet" ? 30000 : 1020} required bind:value={profile.timeout_ms} disabled={busy} />
      </label>
      {#if mode !== "ethernet"}
        <label class="field">{s.connect.prompt}
          <select bind:value={profile.prompt_ms} disabled={busy}>
            <option value={0}>{s.connect.rates.auto}</option>
            {#each [1500,2000,3000,4000,5000,10000,30000] as ms}<option value={ms}>{ms} ms</option>{/each}
          </select>
        </label>
        <label class="row"><input type="checkbox" disabled={busy} bind:checked={profile.second} />{s.connect.second}</label>
        <label class="row"><input type="checkbox" disabled={busy} bind:checked={profile.host_frames} />{s.connect.hostFrames}</label>
      {/if}
      {#if serial}
        <label class="field">{s.connect.serial}
          <select bind:value={profile.speed} disabled={busy}>
            <option value={0}>{s.connect.rates.auto}</option>
            {#each [57600,115200,230400,500000,1000000,2000000] as baud}<option value={baud}>{baud}</option>{/each}
          </select>
        </label>
        <label class="row"><input type="checkbox" disabled={busy} bind:checked={profile.rts_cts} />{s.connect.flow}</label>
        <label class="row"><input type="checkbox" disabled={busy} bind:checked={profile.dsr_dtr} />{s.connect.readyFlow}</label>
      {/if}
    </details>
  {/if}

  {#if failed}<p class="problem" role="alert" use:showFailure>{failed}</p>{/if}
  <div class="submit">
    <button class="primary wide" disabled={busy || !target}>
      {busy ? s.connect.connecting : s.connect.connect}
    </button>
  </div>
  {#if vehicle}
    <button type="button" class="wide" disabled={busy} onclick={() => history = selectedCar}>{s.scanHistory.title}</button>
  {/if}
</form>

<style>
  .submit {
    position: sticky;
    bottom: 0;
    background: var(--surface);
    padding-block: 0.5rem;
    margin-block: -0.5rem 0.25rem;
  }
  form :is(input, select, summary, button) { scroll-margin-bottom: 4rem; }
</style>
