<script lang="ts">
  import { delays } from "./presentation";
  import { theme } from "./theme";
  import { screenDelay } from "./screenDelay";
  import { api } from "./api";
  import Dialog from "./Dialog.svelte";
  import LanguageSelector from "./LanguageSelector.svelte";
  import { confirm, report } from "./notice.svelte";
  import { s } from "./strings";
  import type { Units } from "./units";
  import Segmented from "./Segmented.svelte";

  let {
    connected,
    expert = $bindable(),
    units = $bindable(),
    onclose,
  }: { connected: boolean; expert: boolean; units: Units; onclose: () => void } = $props();

  const logs = api.logFolder();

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

<Dialog title={s.settings} {onclose}>
  <label class="switch">
    <input type="checkbox" checked={expert} onchange={toggle} />
    <span>
      <strong>{s.settingsPanel.expert}</strong>
      <span class="muted small">{s.settingsPanel.expertHint}</span>
    </span>
  </label>
  <div class="field">
    <span>{s.settingsPanel.theme}</span>
    <Segmented
      label={s.settingsPanel.theme}
      options={s.settingsPanel.themes}
      icons={{ system: "monitor", light: "sun", dark: "moon" }}
      bind:value={$theme}
    />
  </div>
  <div class="field">
    <span>{s.settingsPanel.units}</span>
    <Segmented
      label={s.settingsPanel.units}
      options={{ metric: s.settingsPanel.metric, imperial: s.settingsPanel.imperial }}
      icons={{ metric: "ruler", imperial: "ruler" }}
      bind:value={units}
    />
  </div>
  <label class="field">
    <span>{s.live.refresh}</span>
    <select bind:value={$screenDelay}>
      {#each delays as ms}<option value={ms}>{ms} ms</option>{/each}
    </select>
  </label>
  {#if connected}<LanguageSelector />{/if}
  {#await logs then folder}
    {#if folder}
      <p class="muted small">{s.settingsPanel.logs} <span class="path">{folder}</span></p>
    {/if}
  {/await}
  <p class="muted small">{s.settingsPanel.about}</p>
  <p class="muted small">{s.vehicleProfile.credits}</p>
</Dialog>
