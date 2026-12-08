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

<div class="row">
  <button class="secondary" onclick={choose} disabled={running}>{s.utilities.open}</button>
  <span class="grow muted small file" title={file}>{file ? name(file) : ""}</span>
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
