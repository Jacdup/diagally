<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  /** Lines kept on screen: a menu macro can print for hours. */
  const KEPT = 2000;
  let file = $state("");
  let folder = $state("");
  let files = $state<string[]>([]);
  let names = $state<string[]>([]);
  let selected = $state("");
  let trace = $state(false);

  async function browse() {
    const path = await open({ directory: true });
    if (typeof path !== "string") return;
    try {
      const catalog = await api.macroCatalog(path);
      folder = path;
      file = selected = "";
      ({ files, names } = catalog);
    } catch (error) { report(error); }
  }
  let output = $state<string[]>([]);
  let running = $state(false);
  let key = $state("");
  let screen = $state<HTMLElement>();

  onMount(() => {
    const listening = api.onMacroOutput(({ clear, text }) => {
      output = clear ? [] : [...output.slice(-(KEPT - 1)), text];
    });
    // Closing the window stops its macro.
    const closing = getCurrentWindow().onCloseRequested(async () => {
      if (running) await api.stopMacro();
    });
    return () => {
      listening.then((unlisten) => unlisten());
      closing.then((unlisten) => unlisten());
    };
  });

  // Keeps the newest output in sight.
  $effect(() => {
    output.length;
    tick().then(() => screen?.scrollTo({ top: screen.scrollHeight }));
  });

  async function choose() {
    const path = await open({ filters: [{ name: s.utilities.macroFiles, extensions: ["cmd", "txt"] }] });
    if (typeof path === "string") {
      file = path;
      folder = selected = "";
    }
  }

  async function run() {
    running = true;
    output = [];
    try {
      await api.runMacro(selected ? folder : file, selected || undefined, trace);
      output = [...output, s.utilities.finished];
    } catch (error) {
      report(error);
    } finally {
      running = false;
    }
  }

  function send(event: SubmitEvent) {
    event.preventDefault();
    if (!key) return;
    api.macroKey(key).catch(report);
    key = "";
  }

  const name = (path: string) => path.split(/[\\/]/).pop();
  const focus = (node: HTMLElement) => node.focus();
</script>

<div class="row">
  <button onclick={choose} disabled={running}>{s.utilities.open}</button>
  <button onclick={browse} disabled={running}>{s.utilities.folder}</button>
  {#if folder}
    <select class="grow" aria-label={s.utilities.macroFiles} disabled={running}
      value={selected ? "m" + selected : file ? "f" + file : ""}
      onchange={(event) => {
        const key = event.currentTarget.value;
        selected = key.startsWith("m") ? key.slice(1) : "";
        file = key.startsWith("f") ? key.slice(1) : "";
      }}>
      <option value="">{s.utilities.noMacro}</option>
      <optgroup label={s.utilities.commands}>
        {#each files as path}<option value={"f" + path}>{name(path)}</option>{/each}
      </optgroup>
      <optgroup label={s.utilities.named}>
        {#each names as entry}<option value={"m" + entry}>{entry}</option>{/each}
      </optgroup>
    </select>
  {:else}
    <span class="grow muted small file" title={file}>{file ? name(file) : s.utilities.noMacro}</span>
  {/if}
  {#if running}
    <button onclick={() => api.stopMacro().catch(report)}>{s.utilities.stop}</button>
  {:else}
    <button class="primary" onclick={run} disabled={!file && !selected}>{s.utilities.run}</button>
  {/if}
</div>
<label class="row small"><input type="checkbox" bind:checked={trace} disabled={running} />{s.utilities.trace}</label>
<pre class="console" bind:this={screen}>{output.join("\n")}</pre>
{#if running}
  <form class="row" onsubmit={send}>
    <input bind:value={key} maxlength="8" placeholder={s.utilities.key} aria-label={s.utilities.key} use:focus />
    <button disabled={!key}>{s.utilities.sendKey}</button>
  </form>
{/if}
