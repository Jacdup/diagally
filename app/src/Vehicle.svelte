<script lang="ts">
  import { api, type Card } from "./api";
  import { explain } from "./glossary";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let {
    vehicles,
    vehicle = $bindable(),
    cards = $bindable(),
    onopen,
  }: {
    vehicles: [string, string][];
    vehicle: string;
    cards: Card[];
    onopen: (card: Card) => void;
  } = $props();

  let busy = $state(false);
  let scanned = $state(false);
  let progress = $state({ done: 0, total: 0 });

  async function scan() {
    busy = true;
    cards = [];
    progress = { done: 0, total: 0 };
    // ECUs appear as they answer; the final list replaces them.
    const stop = await api.onScanProgress((update) => {
      progress = { done: update.done, total: update.total };
      if (update.ecu) cards = [...cards, update.ecu];
    });
    try {
      cards = await api.scan(vehicle);
      scanned = true;
    } catch (error) {
      report(error);
    } finally {
      stop();
      busy = false;
    }
  }
</script>

<section class="panel">
  <div class="toolbar">
    <label class="field inline">
      <span>{s.vehicle.vehicle}</span>
      <select bind:value={vehicle} disabled={busy}>
        <option value="">{s.vehicle.all}</option>
        {#each vehicles as [code, name] (code)}
          <option value={code}>{name}</option>
        {/each}
      </select>
    </label>
    <button class="primary" onclick={scan} disabled={busy}>
      {scanned || cards.length ? s.vehicle.rescan : s.vehicle.scan}
    </button>
  </div>

  {#if busy}
    <div class="progress">
      <progress max={progress.total || 1} value={progress.done}></progress>
      <span class="muted">{s.vehicle.scanning(progress.done, progress.total)}</span>
    </div>
  {:else if cards.length}
    <p class="muted">{s.vehicle.found(cards.length)}</p>
  {:else}
    <p class="muted">{scanned ? s.vehicle.none : s.vehicle.intro}</p>
  {/if}

  <div class="cards">
    {#each cards as card (`${card.bus} ${card.address}`)}
      {@const meaning = explain(`${card.group} ${card.name}`)}
      <button class="card" onclick={() => onopen(card)} disabled={card.matched === "unknown"}>
        <span class="title">{card.name}</span>
        {#if meaning}<span class="small">{meaning}</span>{/if}
        <span class="muted">
          {card.group} · {card.address}{card.bus === "KWP2000" ? ` · ${s.vehicle.kline}` : ""}
        </span>
        <span class="tag {card.matched}">{s.vehicle[card.matched]}</span>
      </button>
    {/each}
  </div>
</section>
