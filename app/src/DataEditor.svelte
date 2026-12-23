<script lang="ts">
  import type { Document } from "./authoring";
  import SearchDropdown from "./SearchDropdown.svelte";
  import { s } from "./strings";

  let { definition = $bindable() }: { definition: Document["definition"] } = $props();
  const t = $derived(s.editor);
  const sessions = $derived(Object.keys(t.sessions) as (keyof typeof t.sessions)[]);
  const texts = ["unit", "description", "comment"] as const;
  const flags = ["scaled", "signed", "byte", "binary", "bytesascii"] as const;
  const groups = ["sendbyte_dataitems", "receivebyte_dataitems"] as const;
  const options = $derived([
    ...Object.keys(definition.data).map(name => ({ kind: "data" as const, name })),
    ...definition.requests.map(({name}, index) => ({ kind: "requests" as const, name, index })),
    ...definition.devices.map(({name}, index) => ({ kind: "devices" as const, name, index })),
  ]);
  let selected = $state<(typeof options)[number]>();
  let search = $state("");
  const query = $derived(search.trim().toLowerCase());
</script>

<details>
  <summary>{t.dataEditor}</summary>
  <SearchDropdown label={selected ? t.kinds[selected.kind] + " · " + selected.name : t.select}
    placeholder={t.find} bind:search>
    {#snippet children(close)}
      <div class="items">
        {#each options.filter(o => o.name.toLowerCase().includes(query)).slice(0,200) as option}
          <button onclick={() => { selected = option; close(); }}>{t.kinds[option.kind]} · {option.name}</button>
        {:else}<p>{t.none}</p>{/each}
      </div>
    {/snippet}
  </SearchDropdown>
  {#if selected?.kind === "data"}
    {@const data = definition.data[selected.name]}
    <div class="fields">
      {#each texts as key}
        <label>{t[key]}<input bind:value={data[key]} /></label>
      {/each}
    </div>
    <div class="row">
      {#each flags as key}
        <label class="row"><input type="checkbox" bind:checked={data[key]} />{t[key]}</label>
      {/each}
    </div>
    {#if data.scaled}
      <div class="fields">
        <label>{t.step}<input type="number" step="any" placeholder="1" bind:value={data.step} /></label>
        <label>{t.offset}<input type="number" step="any" placeholder="0" bind:value={data.offset} /></label>
        <label>{t.divideby}<input type="number" step="any" placeholder="1" bind:value={data.divideby} /></label>
        <label>{t.format}<input bind:value={data.format} /></label>
      </div>
    {/if}
  {:else if selected?.kind === "requests"}
    {@const request = definition.requests[selected.index]}
    <div class="row">
      <label>{t.minimum} <input type="number" min="0" max="65535" bind:value={request.minbytes} /></label>
      <label class="row"><input type="checkbox" bind:checked={request.manualsend} />{t.manual}</label>
    </div>
    <p>{t.denied}</p>
    <div class="row">
      {#each sessions as key}
        <label class="row"><input type="checkbox" checked={request.deny_sds?.includes(key)}
          onchange={e => {
            const others = (request.deny_sds ?? []).filter(k => k !== key);
            request.deny_sds = e.currentTarget.checked ? [...others, key] : others;
          }} />{t.sessions[key]}</label>
      {/each}
    </div>
    {#each groups as group}
      {#if Object.keys(request[group] ?? {}).length}
        <p>{t.reference} · {group === groups[0] ? t.sent : t.received}</p>
        <div class="row">
          {#each Object.entries(request[group] ?? {}) as [name, item]}
            <label class="row"><input type="checkbox" bind:checked={item.ref} />{name}</label>
          {/each}
        </div>
      {/if}
    {/each}
  {:else if selected?.kind === "devices"}
    {@const device = definition.devices[selected.index]}
    <label>{t.type} <input type="number" min="0" bind:value={device.dtctype} /></label>
    {#if device.devicedata}
      <p>{t.flags}</p>
      <div class="fields">
        {#each Object.keys(device.devicedata) as name}
          <label>{name}<input bind:value={device.devicedata[name]} /></label>
        {/each}
      </div>
    {/if}
  {/if}
</details>

<style>
  summary { cursor: pointer; margin-block: 0.85rem; }
  .items { display: grid; }
  .items button { text-align: left; }
  .fields { display: grid; grid-template-columns: repeat(auto-fit, minmax(8rem, 1fr)); gap: 0.65rem; margin: 0.65rem 0; }
  .fields label { display: grid; gap: 0.25rem; }
  .fields input { min-width: 0; width: 100%; }
  .row { flex-wrap: wrap; }
</style>
