<script lang="ts">
  import { api, type Card, type Progress } from "./api";
  import { explain } from "./glossary";
  import { notice, report } from "./notice.svelte";
  import { matchText, s } from "./strings";

  let {
    vehicles,
    vehicle = $bindable(),
    cards = $bindable(),
    searched = $bindable(),
    onopen,
  }: {
    vehicles: [string, string][];
    vehicle: string;
    cards: Card[];
    /** Closest matches were searched for since the last scan. */
    searched: boolean;
    onopen: (card: Card) => void;
  } = $props();

  let busy = $state<"scan" | "search" | null>(null);
  let cancelled = $state(false);
  let scanned = $state(false);
  let progress = $state<Omit<Progress, "ecu">>({ done: 0, total: 0, unit: "addresses" });
  const unidentified = $derived(
    cards.some((card) => card.matched === "closest" || card.matched === "unknown"),
  );
  const counting = {
    addresses: s.vehicle.scanning,
    definitions: s.vehicle.reading,
    commands: s.vehicle.testing,
  };

  /** Runs a command that reports progress like a scan; true if it succeeded. */
  async function run(task: "scan" | "search", command: () => Promise<Card[]>) {
    busy = task;
    progress = { done: 0, total: 0, unit: task === "scan" ? "addresses" : "definitions" };
    // ECUs appear as they answer; the final list replaces them.
    const stop = await api.onScanProgress(({ ecu, ...update }) => {
      progress = update;
      if (ecu) cards = [...cards, ecu];
    });
    try {
      cards = await command();
      return true;
    } catch (error) {
      report(error);
      return false;
    } finally {
      stop();
      busy = null;
    }
  }

  async function scan() {
    cards = [];
    searched = false;
    if (await run("scan", () => api.scan(vehicle))) scanned = true;
  }

  async function findClosest() {
    cancelled = false;
    // Cancelled, the ECUs searched in full keep their match and the button
    // stays, to search the rest.
    if (!(await run("search", api.findClosest)) || cancelled) return;
    searched = true;
    if (!cards.some((card) => card.reads)) notice.message = s.vehicle.noneCloser;
  }

  function cancel() {
    cancelled = true;
    api.cancelSearch().catch(report);
  }
</script>

<section class="panel">
  <div class="toolbar">
    <label class="field inline">
      <span>{s.vehicle.vehicle}</span>
      <select bind:value={vehicle} disabled={!!busy}>
        <option value="">{s.vehicle.all}</option>
        {#each vehicles as [code, name] (code)}
          <option value={code}>{name}</option>
        {/each}
      </select>
    </label>
    <button class="primary" onclick={scan} disabled={!!busy}>
      {scanned || cards.length ? s.vehicle.rescan : s.vehicle.scan}
    </button>
    {#if !busy && unidentified && !searched}
      <button onclick={findClosest}>{s.vehicle.findClosest}</button>
    {/if}
  </div>

  {#if busy}
    <div class="progress">
      <progress max={progress.total || 1} value={progress.done}></progress>
      <span class="muted">{counting[progress.unit](progress.done, progress.total)}</span>
      {#if busy === "search"}
        <button onclick={cancel} disabled={cancelled}>
          {cancelled ? s.vehicle.cancelling : s.vehicle.cancel}
        </button>
      {/if}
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
        <span class="tag {card.matched}">{matchText(card)}</span>
      </button>
    {/each}
  </div>
</section>
