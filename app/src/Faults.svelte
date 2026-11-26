<script lang="ts">
  import { onMount } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api, type Fault } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";
  import Icon from "./Icon.svelte";

  let faults = $state<Fault[] | null>(null);
  let busy = $state(false);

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
      faults = [];
    } finally {
      busy = false;
    }
  }

  async function clear() {
    if (!(await ask(s.faults.confirmClear, { title: s.faults.clear, kind: "warning" }))) return;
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
    <h2>{faults === null ? s.faults.reading : faults.length ? s.faults.count(faults.length) : s.faults.none}</h2>
    <span class="grow"></span>
    <button class="icon" onclick={read} disabled={busy} aria-label={s.faults.refresh} title={s.faults.refresh}>
      <Icon name="refresh" />
    </button>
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
