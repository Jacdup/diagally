<script lang="ts">
  import { operations, operating } from "./operations";
  import { api, type Card, type Definition, type EcuView, type Progress } from "./api";
  import Chooser from "./Chooser.svelte";
  import ScanProgress from "./ScanProgress.svelte";
  import { explain } from "./glossary";
  import { report, say } from "./notice.svelte";
  import { matchText, s } from "./strings";
  import { suggestedProject, type VehicleProfile } from "./vehicleProfiles";

  let {
    profile,
    vehicles,
    vehicle = $bindable(),
    cards = $bindable(),
    searched = $bindable(),
    scanOnly,
    onopen,
    onopened,
  }: {
    profile?: VehicleProfile;
    vehicles: [string, string][];
    vehicle: string;
    cards: Card[];
    /** Closest matches were searched for since the last scan. */
    searched: boolean;
    scanOnly: boolean;
    onopen: (card: Card) => Promise<void>;
    /** An ECU opened from a chosen definition. */
    onopened: (ecu: EcuView) => void;
  } = $props();

  /** Choosing a definition: for this scanned ECU, or null for any; else false. */
  let choosing = $state<Card | null | false>(false);
  const suggestion = $derived(suggestedProject(profile?.choice ?? profile?.hint, vehicles));

  async function open(card: Card) {
    busy = "open";
    await onopen(card);
    busy = null;
  }

  async function choose(definition: Definition) {
    choosing = false;
    busy = "open";
    try {
      const chosen = await api.chooseDefinition(definition.href);
      cards = chosen.cards;
      onopened(chosen.ecu);
    } catch (error) {
      report(error);
    } finally {
      busy = null;
    }
  }

  let busy = $state<"scan" | "search" | "open" | null>(null);
  let cancelled = $state(false);
  let stopped = $state("");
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
  async function run(task: "scan" | "search", command: (request: number) => Promise<Card[] | null>) {
    busy = task;
    cancelled = false;
    stopped = "";
    progress = { done: 0, total: 0, unit: task === "scan" ? "addresses" : "definitions" };
    // ECUs appear as they answer; the final list replaces them.
    try {
      const result = await operations.withProgress<Progress, Card[] | null>(
        api.onScanProgress,
        ({ ecu, ...update }) => {
          progress = update;
          if (ecu && !scanOnly) cards = [...cards, ecu];
        },
        request => cancelled ? Promise.resolve(null) : command(request),
      );
      if (!result) {
        if (task === "scan") cards = [];
        stopped = task === "scan" ? s.vehicle.cancelled : s.vehicle.searchCancelled;
        return false;
      }
      cards = result;
      if (task === "search" && cancelled) stopped = s.vehicle.searchCancelled;
      return true;
    } catch {
      if (task === "scan") cards = [];
      stopped = s.overview.retry;
      return false;
    } finally {
      busy = null;
    }
  }

  async function scan() {
    cards = [];
    scanned = false;
    searched = false;
    if (await run("scan", (request) => api.scan(vehicle, request))) scanned = true;
  }

  async function selectVehicle(next: string) {
    try {
      await operations.run(() => api.forgetVehicle(next));
      cards = [];
      searched = false;
      scanned = false;
      stopped = "";
      vehicle = next;
    } catch (error) {
      report(error);
    }
  }

  async function findClosest() {
    // Cancelled, the ECUs searched in full keep their match and the button
    // stays, to search the rest.
    if (!(await run("search", api.findClosest)) || cancelled) return;
    searched = true;
    if (!cards.some((card) => card.reads)) say(s.vehicle.noneCloser);
  }

  function cancel() {
    cancelled = true;
    api.cancelSearch().catch(() => {
      cancelled = false;
      report(s.vehicle.cancelFailed);
    });
  }
</script>

<section class="panel">
  <div class="toolbar">
    <label class="field inline">
      <span>{s.vehicle.vehicle}</span>
      <select value={vehicle} disabled={!!busy || $operating}
        onchange={(event) => {
          const next = event.currentTarget.value;
          event.currentTarget.value = vehicle;
          void selectVehicle(next);
        }}>
        <option value="">{s.vehicle.all}</option>
        {#each vehicles as [code, name] (code)}
          <option value={code}>{name}</option>
        {/each}
      </select>
    </label>
    {#if suggestion && vehicle !== suggestion[0]}
      {@const [code, name] = suggestion}
      <button disabled={!!busy || $operating} title={name} onclick={() => selectVehicle(code)}>{s.vehicleProfile.project}</button>
    {/if}
    <button class="primary" onclick={scan} disabled={!!busy || $operating}>
      {scanned || cards.length ? s.vehicle.rescan : s.vehicle.scan}
    </button>
    {#if !busy && !$operating && unidentified && !searched}
      <button onclick={findClosest}>{s.vehicle.findClosest}</button>
    {/if}
    {#if !scanOnly}
      <button onclick={() => (choosing = null)} disabled={!!busy || $operating}>{s.vehicle.choose}</button>
    {/if}
  </div>

  {#if stopped}<p role="status">{stopped}</p>{/if}
  {#if busy === "scan" || busy === "search"}
    <ScanProgress label={counting[progress.unit](progress.done, progress.total)}
      done={progress.done} total={progress.total} stopping={cancelled} {cancel} />
  {:else if busy}
    <p class="muted" role="status">{s.vehicle.opening}</p>
  {:else if cards.length}
    <p class="muted">{s.vehicle.found(cards.filter(card => !card.alias).length)}</p>
  {:else if scanned && !stopped}
    <p class="muted">{s.vehicle.none}</p>
  {/if}

  {#if !scanOnly}
    <div class="cards">
      {#each cards as card (`${card.bus} ${card.address}`)}
        {@const meaning = explain(`${card.group} ${card.name}`)}
        <button
          class="card"
          onclick={() => (card.matched === "unknown" ? (choosing = card) : open(card))}
          disabled={!!busy || $operating}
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
  {/if}
</section>

{#if choosing !== false}
  <Chooser card={choosing} onchoose={choose} onclose={() => (choosing = false)} />
{/if}
