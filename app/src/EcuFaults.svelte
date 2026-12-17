<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Card, type Fault } from "./api";
  import { title } from "./faults";
  import { s } from "./strings";

  /** The ECUs the last scan matched to a definition, if it has run. */
  let { cards }: { cards: Card[] } = $props();

  /** An ECU's faults, or why they couldn't be read. */
  type Read = { card: Card; faults: Fault[] } | { card: Card; problem: string };

  let reads = $state.raw<Read[]>([]);
  let busy = $state(false);
  /** The screen closed: stop asking. */
  let closed = false;

  /** One ECU after another, each shown as it is read. */
  async function readAll() {
    busy = true;
    reads = [];
    for (const card of cards) {
      if (closed) return;
      let read: Read;
      try {
        read = { card, faults: await api.readEcuFaults(card.address, card.bus) };
      } catch (error) {
        read = { card, problem: String(error) };
      }
      reads = [...reads, read];
    }
    busy = false;
  }

  onMount(() => {
    readAll();
    return () => (closed = true);
  });
</script>

<section class="panel">
  {#if !cards.length}
    <p class="muted">{s.ecuFaults.scanFirst}</p>
  {:else}
    <div class="toolbar">
      <span class="grow"></span>
      <button onclick={readAll} disabled={busy}>{s.obd.refresh}</button>
    </div>
  {/if}
  {#if busy}
    <p class="muted" role="status">{s.ecuFaults.reading(reads.length, cards.length)}</p>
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
            <span class="tag {read.faults.length ? 'fail' : 'ok'}">
              {read.faults.length ? s.faults.count(read.faults.length) : s.ecuFaults.none}
            </span>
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
