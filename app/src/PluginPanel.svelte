<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, type PluginAction, type PluginField, type PluginView } from "./api";
  import { confirm, report } from "./notice.svelte";
  import { s } from "./strings";

  /** Shows any ECU plugin's window as the plugin describes it. */
  let { id }: { id: string } = $props();
  let view = $state<PluginView>();
  /** The fields' values: what the user typed, unless the plugin changes them. */
  let values = $state<Record<string, string>>({});
  let working = $state(false);
  let failed = $state("");

  function show(next: PluginView) {
    for (const field of next.fields) {
      const before = view?.fields.find((shown) => shown.id === field.id);
      if (field.value !== before?.value) values[field.id] = field.value;
    }
    view = next;
  }

  function open() {
    failed = "";
    api.pluginOpen(id).then(show, (error) => (failed = String(error)));
  }

  onMount(() => {
    open();
    const window = getCurrentWindow();
    // Opened before connecting, say: tried again when the window is chosen again.
    const focusing = window.onFocusChanged(({ payload: focused }) => {
      if (focused && failed) open();
    });
    const invalidated = api.onInventoryInvalidated(() => {
      view = undefined;
      values = {};
      failed = s.connectionChanged;
    });
    const closing = window.onCloseRequested(() => api.pluginClose(id).catch(report));
    return () => {
      focusing.then((unlisten) => unlisten());
      invalidated.then((unlisten) => unlisten());
      closing.then((unlisten) => unlisten());
    };
  });

  /** Runs `action`. A poll leaves the buttons alone, and is skipped while an action runs. */
  async function run(action: string, poll = false) {
    if (working) return;
    if (!poll) working = true;
    try {
      show(await api.pluginAct(id, action, $state.snapshot(values)));
    } catch (error) {
      report(error);
    } finally {
      if (!poll) working = false;
    }
  }

  async function press(action: PluginAction) {
    if (action.confirm && !(await confirm(action.confirm, action.label))) return;
    await run(action.id);
  }

  function changed(field: PluginField) {
    if (field.on_change) run(field.on_change);
  }

  // Repeats the poll action while the window is open, a pause after each answer.
  $effect(() => {
    const poll = view?.poll;
    if (!poll) return;
    const timer = setTimeout(() => run(poll[0], true), poll[1]);
    return () => clearTimeout(timer);
  });
</script>

{#snippet button(action: PluginAction)}
  <button
    class:danger={action.danger}
    disabled={!action.enabled || working}
    onclick={() => press(action)}
  >
    {action.label}
  </button>
{/snippet}

<div class="plugin-panel">
  {#if view}
    {#if view.warning}<p class="problem">{view.warning}</p>{/if}
    {#if view.hint}<p class="muted">{view.hint}</p>{/if}
    {#each view.fields as field (field.id)}
      {#if field.kind === "toggle"}
        <label class="switch">
          <input
            type="checkbox"
            checked={values[field.id] === "true"}
            onchange={(event) => {
              values[field.id] = String(event.currentTarget.checked);
              changed(field);
            }}
          />
          <span>{field.label}</span>
        </label>
      {:else}
        <div class="field">
          <span id="field-{field.id}">{field.label}</span>
          <div class="row">
            {#if field.kind === "input"}
              <input
                aria-labelledby="field-{field.id}"
                bind:value={values[field.id]}
                maxlength={field.max ?? undefined}
                spellcheck="false"
                onchange={() => changed(field)}
              />
            {:else}
              <output aria-labelledby="field-{field.id}">{values[field.id] || s.live.noValue}</output>
            {/if}
            {#if field.action}{@render button(field.action)}{/if}
          </div>
        </div>
      {/if}
    {/each}
    <div class="buttons">
      {#each view.actions as action (action.id)}{@render button(action)}{/each}
    </div>
    {#if view.status}<p class="verdict {view.status.level}" role="status">{view.status.text}</p>{/if}
  {:else if failed}
    <p class="verdict bad" role="status">{failed}</p>
  {/if}
</div>
