<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Fault } from "./api";
  import { confirm, report } from "./notice.svelte";
  import { s } from "./strings";

  /** Null when they couldn't be read, which mustn't pass for no faults. */
  let faults = $state<Fault[] | null>(null);
  let busy = $state(true);

  // The field naming the faulty part leads; ECU files call it differently.
  function title(fault: Fault) {
    const key = Object.keys(fault).find((k) => /DeviceIdentifier|FirstDTC|^DTC$/i.test(k));
    return key ? fault[key] : Object.values(fault)[0];
  }

  async function read() {
    busy = true;
    try {
      faults = await api.readFaults();
    } catch (error) {
      report(error);
      faults = null;
    } finally {
      busy = false;
    }
  }

  async function clear() {
    if (!(await confirm(s.faults.confirmClear, s.faults.clear))) return;
    busy = true;
    try {
      await api.clearFaults();
    } catch (error) {
      report(error);
    }
    await read();
  }

  onMount(read);
</script>

<section class="faults">
  <div class="toolbar">
    <h2 aria-live="polite">
      {#if busy}
        {s.faults.reading}
      {:else if faults === null}
        {s.faults.failed}
      {:else}
        {faults.length ? s.faults.count(faults.length) : s.faults.none}
      {/if}
    </h2>
    <span class="grow"></span>
    <button onclick={read} disabled={busy}>{s.faults.refresh}</button>
    <button class="danger" onclick={clear} disabled={busy || !faults?.length}>{s.faults.clear}</button>
  </div>
  {#each faults ?? [] as fault, i (i)}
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
