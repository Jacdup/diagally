<script lang="ts">
  import { FaultScans, title } from "./faults";
  import { getContext, onMount } from "svelte";
  import { api, type Card, type EcuReading } from "./api";
  import { confirm, report } from "./notice.svelte";
  import { operations, operating } from "./operations";
  import { s } from "./strings";
  import ScanProgress from "./ScanProgress.svelte";

  const scans = getContext<FaultScans>(FaultScans);

  /** The ECUs the last scan matched to a definition, if it has run. */
  let { cards, expert }: { cards: Card[]; expert: boolean } = $props();

  /** An ECU's faults, or why they couldn't be read. */
  type Read = ({ card: Card } & EcuReading) | { card: Card; problem: string };

  let reads = $state.raw<Read[]>([]);
  let busy = $state(false);
  let cancelled = $state(false);
  /** The screen closed: stop asking. */
  let closed = false;

  /** One ECU after another, each shown as it is read. */
  async function readAll(refresh = false) {
    busy = true;
    cancelled = false;
    reads = [];
    for (const card of cards) {
      if (closed) return;
      if (cancelled) break;
      let read: Read;
      try {
        const reading = await scans.ecu(card, () => api.readEcuFaults(card), refresh);
        read = { card, ...reading };
      } catch {
        read = { card, problem: s.diagnosticReport.faultsUnavailable };
      }
      reads = [...reads, read];
    }
    busy = false;
  }

  async function clear(card: Card, confirmation: string | null) {
    if (!expert || busy || !confirmation) return;
    if (!(await confirm(s.ecuFaults.confirmClear(card), s.faults.clear))) return;
    if (closed) return;
    scans.reset(card);
    try {
      await api.clearEcuFaults(card, confirmation);
    } catch (error) {
      report(error);
    }
    if (!closed) await readAll();
  }

  onMount(() => {
    readAll();
    return () => (closed = true);
  });
</script>

<section class="panel">
  {#if !cards.length}
    <p class="muted">{s.ecuFaults.noMatch}</p>
  {:else}
    <div class="toolbar">
      <span class="grow"></span>
      <button onclick={() => readAll(true)} disabled={busy || $operating}>{s.obd.refresh}</button>
    </div>
  {/if}
  {#if busy}
    <ScanProgress label={s.ecuFaults.reading(reads.length, cards.length)}
      done={reads.length} total={cards.length} stopping={cancelled} cancel={() => cancelled = true} />
  {:else if cancelled}
    <p role="status">{s.vehicle.cancelled}</p>
  {/if}
  <ul class="fault-rows">
    {#each reads as read (`${read.card.bus} ${read.card.address}`)}
      <li class="ecu-faults">
        <div class="row-plain">
          <strong>{read.card.name}</strong>
          <span class="muted small">{read.card.group} · {read.card.address}</span>
          {#if "problem" in read}
            <span class="problem small">{read.problem}</span>
          {:else}
            {#if !read.complete}
              <span class="tag warn">{s.ecuFaults.incomplete}</span>
            {:else}
              <span class="tag {read.faults.length ? 'fail' : 'ok'}">
                {read.faults.length ? s.faults.count(read.faults.length) : s.ecuFaults.none}
              </span>
            {/if}
            {#if read.complete && read.faults.length && read.confirmation}
              <button
                class="danger"
                disabled={!expert || busy || $operating}
                title={expert ? undefined : s.obd.expertToClear}
                onclick={() => operations.run(() => clear(read.card, read.confirmation)).catch(report)}
              >{s.faults.clear}</button>
            {/if}
          {/if}
        </div>
        {#if "faults" in read && read.faults.length}
          <ul class="fault-rows">
            {#each read.faults as fault, i (i)}
              <li>
                <details>
                  <summary><span class="what">{title(fault)}</span></summary>
                  <dl class="about">
                    {#each Object.entries(fault) as [field, value] (field)}
                      <dt>{field}</dt>
                      <dd>{value}</dd>
                    {/each}
                  </dl>
                </details>
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>
</section>
