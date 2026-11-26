<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let {
    onconnected,
  }: { onconnected: (adapter: string, vehicles: [string, string][], vehicle: string) => void } =
    $props();

  const WIFI = "wifi";
  let ports = $state<string[]>([]);
  let choice = $state("");
  let wifi = $state("192.168.0.10:35000");
  let database = $state("");
  let busy = $state(false);

  onMount(async () => {
    try {
      const [saved, found] = await Promise.all([api.settings(), api.adapters()]);
      ports = found;
      database = saved.database;
      if (saved.adapter.includes(":")) {
        choice = WIFI;
        wifi = saved.adapter;
      } else {
        choice = found.includes(saved.adapter) ? saved.adapter : (found[0] ?? WIFI);
      }
    } catch (error) {
      report(error);
    }
  });

  async function browse() {
    const path = await open({ filters: [{ name: s.connect.database, extensions: ["zip"] }] });
    if (typeof path === "string") database = path;
  }

  async function connect() {
    busy = true;
    try {
      const done = await api.connect(choice === WIFI ? wifi.trim() : choice, database);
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

  <label class="field">
    <span>{s.connect.adapter}</span>
    <select bind:value={choice} disabled={busy}>
      {#each ports as port (port)}
        <option value={port}>{port}</option>
      {/each}
      <option value={WIFI}>{s.connect.wifi}</option>
    </select>
  </label>

  {#if choice === WIFI}
    <label class="field">
      <span>{s.connect.address}</span>
      <input bind:value={wifi} spellcheck="false" disabled={busy} />
    </label>
  {/if}

  <div class="field">
    <span>{s.connect.database}</span>
    <div class="row">
      <input readonly value={database} placeholder={s.connect.databaseHint} title={database} />
      <button class="secondary" onclick={browse} disabled={busy}>{s.connect.browse}</button>
    </div>
  </div>

  <button class="primary wide" onclick={connect} disabled={busy || !database || !choice}>
    {busy ? s.connect.connecting : s.connect.connect}
  </button>
</section>
