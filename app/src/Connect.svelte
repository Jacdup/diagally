<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type Port } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  import Icon from "./Icon.svelte";

  let {
    onconnected,
  }: { onconnected: (adapter: string, vehicles: [string, string][], vehicle: string) => void } =
    $props();

  const modes = ["usb", "bluetooth", "wifi", "demo"] as const;
  /** What the backend opens as the simulated vehicle. */
  const SIMULATOR = "Simulator";

  let mode = $state<(typeof modes)[number]>("usb");
  let ports = $state<Port[]>([]);
  let port = $state("");
  let wifi = $state("192.168.0.10:35000");
  let database = $state("");
  let busy = $state(false);

  // Ports the system doesn't say the type of show under both USB and Bluetooth.
  const listed = $derived(ports.filter((p) => p.kind === mode || p.kind === "other"));
  const target = $derived(mode === "demo" ? SIMULATOR : mode === "wifi" ? wifi.trim() : port);

  $effect(() => {
    if (!listed.some((p) => p.name === port)) port = listed[0]?.name ?? "";
  });

  onMount(async () => {
    try {
      const [saved, found] = await Promise.all([api.settings(), api.adapters()]);
      ports = found;
      database = saved.database;
      if (saved.adapter === SIMULATOR) {
        mode = "demo";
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

  async function browse() {
    const path = await open({ filters: [{ name: s.connect.database, extensions: ["zip"] }] });
    if (typeof path === "string") database = path;
  }

  async function connect() {
    busy = true;
    try {
      const done = await api.connect(target, database);
      onconnected(done.adapter, done.vehicles, done.vehicle);
    } catch (error) {
      report(error);
    } finally {
      busy = false;
    }
  }
</script>

<section class="panel narrow">
  <h1>{s.connect.title}</h1>
  <p class="muted">{s.connect.hint}</p>

  <div class="field">
    <span>{s.connect.connection}</span>
    <div class="segmented fill" role="radiogroup" aria-label={s.connect.connection}>
      {#each modes as option (option)}
        <button
          role="radio"
          aria-checked={mode === option}
          class:active={mode === option}
          onclick={() => (mode = option)}
          disabled={busy}>{s.connect.modes[option]}</button
        >
      {/each}
    </div>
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
        <button class="icon" onclick={refresh} disabled={busy} aria-label={s.connect.refresh} title={s.connect.refresh}>
          <Icon name="refresh" />
        </button>
      </div>
      {#if mode === "bluetooth"}
        <p class="muted small">{s.connect.pairFirst}</p>
      {/if}
    </div>
  {:else if mode === "usb" || mode === "bluetooth"}
    <div class="field">
      <p class="muted small">{mode === "usb" ? s.connect.noUsb : s.connect.noBluetooth}</p>
      <button class="secondary" onclick={refresh} disabled={busy}>{s.connect.refresh}</button>
    </div>
  {:else if mode === "wifi"}
    <label class="field">
      <span>{s.connect.address}</span>
      <input bind:value={wifi} spellcheck="false" disabled={busy} />
    </label>
  {:else}
    <p class="muted small">{s.connect.demo}</p>
  {/if}

  <div class="field">
    <span>{s.connect.database}</span>
    <div class="row">
      <input readonly value={database} placeholder={s.connect.databaseHint} title={database} />
      <button class="secondary" onclick={browse} disabled={busy}>{s.connect.browse}</button>
    </div>
  </div>

  <button class="primary wide" onclick={connect} disabled={busy || !database || !target}>
    {busy ? s.connect.connecting : s.connect.connect}
  </button>
</section>
