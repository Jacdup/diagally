<script lang="ts">
  import { api } from "./api";
  import Dialog from "./Dialog.svelte";
  import { confirm, report } from "./notice.svelte";
  import { s } from "./strings";

  let { expert = $bindable(), onclose }: { expert: boolean; onclose: () => void } = $props();

  const logs = api.logFolder();

  async function toggle(event: Event) {
    const box = event.currentTarget as HTMLInputElement;
    const on = box.checked;
    if (on && !(await confirm(s.settingsPanel.confirmExpert, s.settingsPanel.turnOn, s.settingsPanel.expert))) {
      box.checked = false;
      return;
    }
    try {
      await api.setExpert(on);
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
  {#await logs then folder}
    {#if folder}
      <p class="muted small">{s.settingsPanel.logs} <span class="path">{folder}</span></p>
    {/if}
  {/await}
  <p class="muted small">{s.settingsPanel.about}</p>
</Dialog>
