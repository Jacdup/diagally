<script lang="ts">
  import { onMount, tick } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let { connected, expert, onclose }: { connected: boolean; expert: boolean; onclose: () => void } = $props();

  const tools = ["crc", "macros"] as const;
  let tool = $state<(typeof tools)[number]>("crc");

  let vin = $state("");
  let crc = $state("");
  $effect(() => {
    const asked = vin;
    api.vinCrc(asked).then((result) => {
      if (asked === vin) crc = result;
    }, report);
  });

  /** Lines kept on screen: a menu macro can print for hours. */
  const KEPT = 2000;
  let file = $state("");
  let output = $state<string[]>([]);
  let running = $state(false);
  let key = $state("");
  let screen = $state<HTMLElement>();

  onMount(() => {
    const stop = api.onMacroOutput(({ clear, text }) => {
      output = clear ? [] : [...output.slice(-(KEPT - 1)), text];
    });
    return () => {
      stop.then((unlisten) => unlisten());
      if (running) api.stopMacro().catch(report);
    };
  });

  // Keeps the newest output in sight.
  $effect(() => {
    output.length;
    tick().then(() => screen?.scrollTo({ top: screen.scrollHeight }));
  });

  async function choose() {
    const path = await open({ filters: [{ name: s.utilities.macroFiles, extensions: ["cmd", "txt"] }] });
    if (typeof path === "string") file = path;
  }

  async function run() {
    running = true;
    output = [];
    try {
      await api.runMacro(file);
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

<svelte:window onkeydown={(event) => event.key === "Escape" && !running && onclose()} />

<div class="backdrop" role="presentation" onclick={() => !running && onclose()}></div>
<div class="dialog wide" role="dialog" aria-modal="true" aria-labelledby="utilities-title">
  <h2 id="utilities-title">{s.utilities.title}</h2>
  <div class="segmented" role="tablist">
    {#each tools as option (option)}
      <button role="tab" aria-selected={tool === option} class:active={tool === option} onclick={() => (tool = option)}>
        {s.utilities[option]}
      </button>
    {/each}
  </div>

  {#if tool === "crc"}
    <p class="muted small">{s.utilities.crcHint}</p>
    <label class="field">
      <span>{s.utilities.vin}</span>
      <input class="vin" bind:value={vin} maxlength="17" spellcheck="false" use:focus />
    </label>
    <p>{s.utilities.crcIs} <output class="crc">{crc}</output></p>
  {:else}
    <p class="muted small">{s.utilities.macrosHint}</p>
    {#if !connected}
      <p class="muted">{s.utilities.needsConnection}</p>
    {:else if !expert}
      <p class="muted">{s.utilities.needsExpert}</p>
    {:else}
      <div class="row">
        <button class="secondary" onclick={choose} disabled={running}>{s.utilities.open}</button>
        <span class="grow muted small file" title={file}>{file ? name(file) : s.utilities.noFile}</span>
        {#if running}
          <button class="secondary" onclick={() => api.stopMacro().catch(report)}>{s.utilities.stop}</button>
        {:else}
          <button class="primary" onclick={run} disabled={!file}>{s.utilities.run}</button>
        {/if}
      </div>
      <pre class="console" bind:this={screen}>{output.join("\n")}</pre>
      {#if running}
        <form class="row" onsubmit={send}>
          <input bind:value={key} maxlength="8" placeholder={s.utilities.key} aria-label={s.utilities.key} use:focus />
          <button class="secondary" disabled={!key}>{s.utilities.sendKey}</button>
        </form>
      {/if}
    {/if}
  {/if}
  <button class="primary" onclick={onclose} disabled={running}>{s.settingsPanel.close}</button>
</div>
