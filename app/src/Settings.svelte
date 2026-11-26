<script lang="ts">
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let { expert = $bindable(), onclose }: { expert: boolean; onclose: () => void } = $props();

  async function toggle(event: Event) {
    const box = event.currentTarget as HTMLInputElement;
    const on = box.checked;
    if (on && !(await ask(s.settingsPanel.confirmExpert, { title: s.settingsPanel.expert, kind: "warning" }))) {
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

<svelte:window onkeydown={(event) => event.key === "Escape" && onclose()} />

<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title">
  <h2 id="settings-title">{s.settings}</h2>
  <label class="switch">
    <input type="checkbox" checked={expert} onchange={toggle} />
    <span>
      <strong>{s.settingsPanel.expert}</strong>
      <span class="muted small">{s.settingsPanel.expertHint}</span>
    </span>
  </label>
  <p class="muted small">{s.settingsPanel.about}</p>
  <button class="primary" onclick={onclose}>{s.settingsPanel.close}</button>
</div>
