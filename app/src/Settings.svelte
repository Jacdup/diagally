<script lang="ts">
  import { delays } from "./presentation";
  import { theme } from "./theme";
  import { screenDelay } from "./screenDelay";
  import { saveOverviewScans, setScanSaving } from "./scanStorage";
  import { api } from "./api";
  import Dialog from "./Dialog.svelte";
  import UnlinkedScans from "./UnlinkedScans.svelte";
  import LanguageSelector from "./LanguageSelector.svelte";
  import { confirm, report } from "./notice.svelte";
  import { s } from "./strings";
  import type { Units } from "./units";
  import Segmented from "./Segmented.svelte";

  let {
    connected,
    connectionStatus,
    expert = $bindable(),
    units = $bindable(),
    onclose,
  }: { connected: boolean; connectionStatus: string; expert: boolean; units: Units; onclose: () => void } = $props();

  const logs = api.logFolder().catch(() => null);
  const labels = $derived(s.settingsPanel);
  let recovering = $state(false);

  function setHistory(event: Event) {
    const box = event.currentTarget as HTMLInputElement;
    try {
      setScanSaving(box.checked);
    } catch {
      box.checked = $saveOverviewScans;
      report(labels.historyFailed);
    }
  }

  async function toggle(event: Event) {
    const box = event.currentTarget as HTMLInputElement;
    const on = box.checked;
    if (on && !(await confirm(s.settingsPanel.confirmExpert, s.settingsPanel.turnOn, s.settingsPanel.expert))) {
      box.checked = false;
      return;
    }
    try {
      await api.setExpert(on, s.backup);
      expert = on;
    } catch (error) {
      box.checked = expert;
      report(error);
    }
  }
</script>

{#snippet preferences()}
  <div class="groups">
    <div>
      <section>
        <h3>{s.connect.connection}</h3>
        <strong>{connectionStatus}</strong>
        <p class="muted small">{connected ? labels.changeConnection : labels.connectionHint}</p>
        <label class="field inline">
          <span>{s.live.refresh}</span>
          <select bind:value={$screenDelay}>
            {#each delays as ms}<option value={ms}>{ms} ms</option>{/each}
          </select>
        </label>
      </section>
      <section>
        <h3>{labels.appearance}</h3>
        <div class="field">
          <span>{labels.theme}</span>
          <Segmented label={labels.theme} options={labels.themes}
            icons={{ system: "monitor", light: "sun", dark: "moon" }} bind:value={$theme} />
        </div>
        <div class="field">
          <span>{labels.units}</span>
          <Segmented label={labels.units} options={{ metric: labels.metric, imperial: labels.imperial }}
            icons={{ metric: "ruler", imperial: "ruler" }} bind:value={units} />
        </div>
        <LanguageSelector />
      </section>
    </div>
    <div>
      <section>
        <h3>{labels.privacy}</h3>
        <label class="switch">
          <input type="checkbox" checked={$saveOverviewScans} onchange={setHistory} />
          <span>
            <strong>{labels.history}</strong>
            <span class="muted small">{labels.historyHint}</span>
          </span>
        </label>
        <button class="archive" onclick={() => recovering = true}>{s.scanHistory.unlinked}</button>
        {#await logs then folder}
          {#if folder}
            <p class="muted small">{labels.logs} <span class="path">{folder}</span></p>
          {/if}
        {/await}
      </section>
      <section>
        <h3>{labels.advanced}</h3>
        <label class="switch">
          <input type="checkbox" checked={expert} onchange={toggle} />
          <span>
            <strong>{labels.expert}</strong>
            <span class="muted small">{labels.expertHint}</span>
          </span>
        </label>
      </section>
    </div>
  </div>
  <footer class="muted small">
    <p>{labels.about}</p>
    <p>{s.vehicleProfile.credits}</p>
  </footer>
{/snippet}

<Dialog wide title={s.settings} {onclose}>
  {#if recovering}
    <UnlinkedScans onback={() => recovering = false} />
  {:else}
    {@render preferences()}
  {/if}
</Dialog>

<style>
  .groups {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr));
    gap: 1rem 1.75rem;
  }
  section + section { margin-top: 1rem; }
  section, footer {
    border-top: 1px solid var(--border);
    padding-top: 1rem;
    overflow-wrap: anywhere;
  }
  h3 { font-size: 1.05rem; margin-bottom: .65rem; }
  .inline, .archive { margin-top: .65rem; }
  section :global(.field:last-child) { margin-bottom: 0; }
  .field.inline { justify-content: space-between; margin-top: .85rem; }
</style>
