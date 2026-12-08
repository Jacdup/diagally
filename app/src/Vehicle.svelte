<script lang="ts">
  import { onMount } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api, type Card, type Definition, type EcuView, type Progress } from "./api";
  import Chooser from "./Chooser.svelte";
  import { explain } from "./glossary";
  import { notice, report } from "./notice.svelte";
  import { matchText, s } from "./strings";

  let {
    vehicles,
    vehicle = $bindable(),
    cards = $bindable(),
    searched = $bindable(),
    onopen,
    onopened,
  }: {
    vehicles: [string, string][];
    vehicle: string;
    cards: Card[];
    /** Closest matches were searched for since the last scan. */
    searched: boolean;
    onopen: (card: Card) => void;
    /** An ECU opened from a chosen definition. */
    onopened: (ecu: EcuView) => void;
  } = $props();

  /** Choosing a definition: for this scanned ECU, or null for any; else false. */
  let choosing = $state<Card | null | false>(false);

  async function choose(definition: Definition) {
    choosing = false;
    try {
      const chosen = await api.chooseDefinition(definition.href);
      cards = chosen.cards;
      onopened(chosen.ecu);
    } catch (error) {
      report(error);
    }
  }

  let busy = $state<"scan" | "search" | "load" | null>(null);
  /** Names of the saved cars. */
  let cars = $state<string[]>([]);
  /** The name being typed while saving the car, else null. */
  let naming = $state<string | null>(null);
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

  onMount(() => {
    api.cars().then((names) => (cars = names), report);
  });

  /** Opens a saved car: its ECUs, without scanning. */
  async function load(event: Event & { currentTarget: HTMLSelectElement }) {
    const name = event.currentTarget.value;
    event.currentTarget.value = "";
    busy = "load";
    try {
      const car = await api.loadCar(name);
      vehicle = car.vehicle;
      cards = car.cards;
      scanned = true;
      // A car saved after a closest-match search needn't be searched again.
      searched = cards.some((card) => card.reads);
    } catch (error) {
      report(error);
    } finally {
      busy = null;
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const name = naming?.trim();
    if (!name) return;
    if (cars.includes(name) && !(await ask(s.vehicle.replace(name), { title: s.vehicle.save, kind: "warning" }))) {
      return;
    }
    try {
      cars = await api.saveCar(name);
      naming = null;
      notice.message = s.vehicle.saved(name);
    } catch (error) {
      report(error);
    }
  }

  const focus = (node: HTMLElement) => node.focus();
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
    <button onclick={() => (choosing = null)} disabled={!!busy}>{s.vehicle.choose}</button>
    {#if !busy && cards.length}
      {#if naming === null}
        <button onclick={() => (naming = vehicles.find(([code]) => code === vehicle)?.[1] ?? "")}>
          {s.vehicle.save}
        </button>
      {:else}
        <form class="row" onsubmit={save}>
          <input
            bind:value={naming}
            aria-label={s.vehicle.saveName}
            placeholder={s.vehicle.saveName}
            onkeydown={(event) => event.key === "Escape" && (naming = null)}
            use:focus
          />
          <button class="primary" disabled={!naming.trim()}>{s.vehicle.save}</button>
        </form>
      {/if}
    {/if}
    {#if cars.length}
      <select class="push" aria-label={s.vehicle.savedCars} onchange={load} disabled={!!busy}>
        <option value="" selected disabled>{s.vehicle.openSaved}</option>
        {#each cars as car (car)}
          <option value={car}>{car}</option>
        {/each}
      </select>
    {/if}
  </div>

  {#if busy === "scan" || busy === "search"}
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
      <button
        class="card"
        onclick={() => (card.matched === "unknown" ? (choosing = card) : onopen(card))}
        disabled={!!busy}
      >
        <span class="title">{card.name}</span>
        {#if meaning}<span class="small">{meaning}</span>{/if}
        <span class="muted">
          {card.group} · {card.address}{card.bus === "CAN" ? "" : ` · ${s.vehicle.buses[card.bus]}`}
        </span>
        <span class="tag {card.matched}">{matchText(card)}</span>
      </button>
    {/each}
  </div>
</section>

{#if choosing !== false}
  <Chooser card={choosing} onchoose={choose} onclose={() => (choosing = false)} />
{/if}
