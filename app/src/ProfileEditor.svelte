<script lang="ts">
  import { untrack } from "svelte";
  import type { SavedCar } from "./api";
  import Dialog from "./Dialog.svelte";
  import SearchDropdown from "./SearchDropdown.svelte";
  import { operating } from "./operations";
  import { s } from "./strings";
  import { carLabel, makes, matches, modelsFor, type Vehicle, type VehicleProfile } from "./vehicleProfiles";

  let { profile, cars, onopen, onapply, onclose }: {
    profile?: VehicleProfile;
    cars: SavedCar[];
    onopen: (car: SavedCar) => void;
    onapply: (choice?: Vehicle, action?: "save" | "edit") => void;
    onclose: () => void;
  } = $props();
  const labels = $derived(s.vehicleProfile);
  let mode = $state<"choose" | "save" | "edit">("choose");
  let carSearch = $state("");
  const initial = untrack(() => profile?.choice ?? profile?.hint);
  let make = $state(initial?.make ?? "");
  let model = $state(initial?.model ?? "");
  let name = $state(initial?.name ?? "");
  let makeSearch = $state("");
  let modelSearch = $state("");
  const models = $derived(modelsFor(make));
  const valid = $derived(models.includes(model));
  const title = $derived(mode === "choose" ? labels.choose : mode === "save" ? s.vehicle.save : labels.edit);

  function apply() {
    if (!valid) return;
    const choice = { make, model };
    if (mode !== "choose") onapply({ ...choice, name: name.trim() || make + " " + model }, mode);
    else onapply(initial?.make === make && initial.model === model ? initial : choice);
  }
</script>

<Dialog {title} {onclose}>
  {#if mode === "choose"}
    <div class="toolbar">
      <SearchDropdown label={s.vehicle.openSaved} placeholder={labels.searchCars}
        disabled={$operating || !cars.length} bind:search={carSearch}>
        {#snippet children(close)}
          {#each cars.filter(car => matches(carLabel(car), carSearch)) as car (car.name)}
            <button onclick={() => { close(); onopen(car); }}>{carLabel(car)}</button>
          {:else}
            <p>{labels.noMatches}</p>
          {/each}
        {/snippet}
      </SearchDropdown>
      {#if initial?.name}
        <button disabled={$operating} onclick={() => mode = "edit"}>{labels.edit}</button>
      {/if}
    </div>
    {#if !profile?.choice && initial}
      <p class="muted">{labels.suggested(carLabel(initial))}</p>
    {/if}
  {/if}
  <div class="field">
    <span>{labels.make}</span>
    <SearchDropdown label={make || labels.make} placeholder={labels.searchMake} bind:search={makeSearch}>
      {#snippet children(close)}
        {#each makes.filter(item => matches(item, makeSearch)) as item (item)}
          <button onclick={() => {
            if (make !== item) model = "";
            make = item;
            close();
          }}>{item}</button>
        {:else}
          <p>{labels.noMatches}</p>
        {/each}
      {/snippet}
    </SearchDropdown>
  </div>
  <div class="field">
    <span>{labels.model}</span>
    <SearchDropdown label={model || labels.model} placeholder={labels.searchModel} bind:search={modelSearch} disabled={!make}>
      {#snippet children(close)}
        {#each models.filter(item => matches(item, modelSearch)) as item (item)}
          <button onclick={() => { model = item; close(); }}>{item}</button>
        {:else}
          <p>{labels.noMatches}</p>
        {/each}
      {/snippet}
    </SearchDropdown>
  </div>
  {#if mode !== "choose"}
    <label class="field">
      <span>{labels.nickname}</span>
      <input maxlength="100" bind:value={name} placeholder={make + " " + model} />
    </label>
    <p class="muted small">{mode === "edit" ? labels.keepScan : labels.save}</p>
  {/if}
  {#if profile?.key || mode === "choose"}
    <p class="muted small">{profile?.key ? labels.local : labels.temporary}</p>
  {/if}
  <div class="toolbar">
    <button class="primary" disabled={$operating || !valid} onclick={apply}>
      {mode === "save" ? s.vehicle.save : mode === "edit" ? labels.update : labels.confirm}
    </button>
    {#if mode === "choose"}
      <button disabled={$operating} onclick={() => mode = "save"}>{s.vehicle.save}</button>
    {/if}
    {#if mode === "choose" && profile?.choice}
      <button disabled={$operating} onclick={() => onapply()}>{labels.forget}</button>
    {/if}
  </div>
</Dialog>

<style>
  .field, .toolbar { margin: 0; }
  .field :global(.drop) { width: 100%; text-align: start; }
</style>
