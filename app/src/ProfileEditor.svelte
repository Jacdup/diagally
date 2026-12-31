<script lang="ts">
  import { operating } from "./operations";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  import { confirmProfile, type VehicleProfile } from "./vehicleProfiles";

  let { profile = $bindable() }: { profile: VehicleProfile } = $props();
  const labels = $derived(s.vehicleProfile);
  const vehicle = $derived(profile.choice ?? profile.hint);
  const name = $derived(vehicle && [vehicle.make, vehicle.model].filter(Boolean).join(" "));
  let draft = $state<VehicleProfile["choice"]>();

  function apply(choice?: VehicleProfile["choice"]) {
    try {
      profile = confirmProfile(profile, choice, localStorage);
      draft = undefined;
    } catch {
      report(labels.failed);
    }
  }
</script>

{#if draft}
  <form onsubmit={(event) => {
    event.preventDefault();
    if (draft?.make.trim()) apply({ make: draft.make.trim(), model: draft.model.trim() });
  }}>
    <div class="toolbar">
      <label class="field"><span>{labels.make}</span><input required maxlength="60" bind:value={draft.make} /></label>
      <label class="field"><span>{labels.model}</span><input maxlength="80" bind:value={draft.model} /></label>
      <button class="primary" disabled={$operating || !draft.make.trim()}>{labels.confirm}</button>
      <button type="button" onclick={() => draft = undefined}>{s.cancel}</button>
      {#if profile.choice}
        <button type="button" disabled={$operating} onclick={() => apply()}>{labels.forget}</button>
      {/if}
    </div>
    <p class="muted small">{profile.key ? labels.local : labels.temporary}</p>
  </form>
{:else}
  <div class="toolbar">
    {#if name}
      <strong>{profile.choice ? name : labels.suggested(name)}</strong>
    {/if}
    <button disabled={$operating} onclick={() => draft = vehicle ? { ...vehicle } : { make: "", model: "" }}>
      {profile.choice ? labels.edit : labels.choose}
    </button>
  </div>
{/if}

<style>
  .toolbar { margin-bottom: .75rem; }
  strong { overflow-wrap: anywhere; }
  input { max-width: 100%; }
</style>
