<script lang="ts">
  import { operations, operating } from "./operations";
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type Vehicles } from "./api";
  import { report, say } from "./notice.svelte";
  import { s } from "./strings";
  import DefinitionEditor from "./DefinitionEditor.svelte";
  let editing = $state(false);

  async function folder() {
    const chosen = await open({directory: true});
    if (typeof chosen === "string") await load(chosen);
  }

  async function build() {
    try {
      if (await api.buildDatabase()) say(s.editor.done);
    } catch { report(s.editor.failed); }
  }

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
    } catch (error) {
      report(error);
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
    } catch (error) {
      report(error);
    } finally {
      busy = false;
    }
  }

  async function browse() {
    const chosen = await open({
      filters: [
        { name: s.database.label, extensions: ["zip"] },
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
    <div class="row">
      <button onclick={() => operations.run(folder).catch(report)} disabled={busy || $operating}>{s.editor.folder}</button>
      <button onclick={() => editing = true} disabled={busy || $operating}>{s.editor.title}</button>
      {#if path}<button onclick={() => operations.run(build).catch(report)} disabled={busy || $operating}>{s.editor.build}</button>{/if}
    </div>
    {#if editing}<DefinitionEditor loaded={!!path} onclose={() => editing = false} />{/if}
    {#if busy}
      <p class="muted small" role="status">{s.database.opening}</p>
    {:else if !path}
      <p class="muted small">{s.database.need}</p>
    {/if}
  </div>
</section>
