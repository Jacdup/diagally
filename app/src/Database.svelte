<script lang="ts">
  import { operations, operating } from "./operations";
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type Vehicles } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  /** The open database's path, empty until one is. The last one used opens by itself. */
  let {
    path = $bindable(),
    onopened,
  }: { path: string; onopened: (vehicles: Vehicles) => void } = $props();

  let busy = $state(!path);

  onMount(() => {
    if (!path) operations.run(restore).catch(report);
  });

  async function restore() {
    try {
      const saved = (await api.settings()).database;
      if (saved) await load(saved);
    } catch {
      report(s.database.failed);
    } finally {
      busy = false;
    }
  }

  async function load(chosen: string) {
    busy = true;
    try {
      const vehicles = await api.openDatabase(chosen);
      path = chosen;
      onopened(vehicles);
    } catch {
      report(s.database.failed);
    } finally {
      busy = false;
    }
  }

  async function browse() {
    const chosen = await open({
      filters: [
        { name: s.database.label, extensions: ["zip"] },
        { name: s.database.targets, extensions: ["targets"] },
        { name: s.database.ddt2000Folder, extensions: ["xml"] },
      ],
    });
    if (typeof chosen === "string") await load(chosen);
  }
</script>

<section class="panel database">
  <div class="field">
    <span>{s.database.label}</span>
    <div class="row">
      <input readonly value={path} placeholder={s.database.hint} title={path} aria-label={s.database.label} />
      <button type="button" onclick={() => operations.run(browse).catch(report)} disabled={busy || $operating}>{s.database.browse}</button>
    </div>
    {#if busy}
      <p class="muted small" role="status">{s.database.opening}</p>
    {:else if !path}
      <p class="muted small">{s.database.need}</p>
    {/if}
  </div>
</section>
