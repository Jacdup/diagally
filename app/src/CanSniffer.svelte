<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, type MessageFrame, type MessageList } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let lists = $state<MessageList[]>([]);
  let list = $state("");
  let frames = $state<MessageFrame[]>([]);
  let frameName = $state("");
  /** The latest value heard of each of the frame's data. */
  let values = $state<Record<string, string>>({});
  let running = $state(false);
  let failed = $state("");
  const frame = $derived(frames.find((candidate) => candidate.name === frameName));

  function load() {
    failed = "";
    api.messageLists().then(
      (all) => {
        lists = all;
        list ||= all[0]?.href ?? "";
      },
      (error) => (failed = String(error)),
    );
  }

  onMount(() => {
    load();
    const window = getCurrentWindow();
    // Opened before connecting, say: tried again when the window is chosen again.
    const focusing = window.onFocusChanged(({ payload: focused }) => {
      if (focused && failed) load();
    });
    const listening = api.onSnifferValues((heard) => Object.assign(values, heard));
    // Closing the window stops the sniffer.
    const closing = window.onCloseRequested(async () => {
      if (running) await api.stopSniffing();
    });
    return () => {
      for (const unlisten of [focusing, listening, closing]) unlisten.then((stop) => stop());
    };
  });

  // The chosen list's frames.
  $effect(() => {
    const href = list;
    if (!href) return;
    api.messageFrames(href).then((all) => {
      if (href !== list) return;
      frames = all;
      frameName = all[0]?.name ?? "";
    }, report);
  });

  async function start() {
    running = true;
    values = {};
    try {
      await api.sniff(list, frameName);
    } catch (error) {
      report(error);
    } finally {
      running = false;
    }
  }
</script>

{#if failed}
  <p class="verdict bad" role="status">{failed}</p>
{:else}
  <label class="field">
    <span>{s.utilities.messageList}</span>
    <select bind:value={list} disabled={running}>
      {#each lists as option (option.href)}<option value={option.href}>{option.name}</option>{/each}
    </select>
  </label>
  <div class="field">
    <span id="frame">{s.utilities.frame}</span>
    <div class="row">
      <select aria-labelledby="frame" bind:value={frameName} disabled={running || !frames.length}>
        {#each frames as option (option.name)}<option value={option.name}>{option.name} · {option.id}</option>{/each}
      </select>
      {#if running}
        <button class="secondary" onclick={() => api.stopSniffing().catch(report)}>{s.utilities.stop}</button>
      {:else}
        <button class="primary" onclick={start} disabled={!frame}>{s.utilities.start}</button>
      {/if}
    </div>
  </div>
  {#if frame}
    <dl class="list">
      {#each frame.values as value (value.name)}
        <dt>{value.name}</dt>
        <dd>{values[value.name] ?? "–"} {value.unit}</dd>
      {/each}
    </dl>
  {/if}
{/if}
