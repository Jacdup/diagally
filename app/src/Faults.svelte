<script lang="ts">
  import { FaultScans } from "./faults";
  import { getContext, onMount } from "svelte";
  import { api, type FaultList } from "./api";
  import { title } from "./faults";
  import { confirm, report } from "./notice.svelte";
  import { s } from "./strings";

  let { expert }: { expert: boolean } = $props();
  const scans = getContext<FaultScans>(FaultScans);

  /** Null when they couldn't be read, which mustn't pass for no faults. */
  let list = $state.raw<FaultList | null>(null);
  let busy = $state(true);
  let closed = false;

  async function read() {
    busy = true;
    try {
      list = await api.readFaults();
    } catch (error) {
      report(error);
      list = null;
    } finally {
      busy = false;
    }
  }

  async function clear() {
    if (!(await confirm(s.faults.confirmClear, s.faults.clear))) return;
    if (closed) return;
    busy = true;
    try {
      scans.reset();
      await api.clearFaults();
    } catch (error) {
      report(error);
    }
    if (!closed) await read();
  }

  onMount(() => {
    void read();
    return () => { closed = true; };
  });
</script>

<section class="faults">
  <div class="toolbar">
    <h2 aria-live="polite">
      {#if busy}
        {s.faults.reading}
      {:else if list === null}
        {s.faults.failed}
      {:else if !list.complete}
        {s.ecuFaults.incomplete}
      {:else}
        {list.faults.length ? s.faults.count(list.faults.length) : s.faults.none}
      {/if}
    </h2>
    <span class="grow"></span>
    <button onclick={read} disabled={busy}>{s.faults.refresh}</button>
    <button class="danger" onclick={clear} disabled={!expert || busy || !list?.complete || !list.faults.length}
      title={expert ? undefined : s.obd.expertToClear}>{s.faults.clear}</button>
  </div>
  {#each list?.faults ?? [] as fault, i (i)}
    <article class="fault">
      <h3>{title(fault)}</h3>
      <dl>
        {#each Object.entries(fault) as [field, value] (field)}
          <dt>{field}</dt>
          <dd>{value}</dd>
        {/each}
      </dl>
    </article>
  {/each}
</section>
