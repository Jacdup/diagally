<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Reading, type Report, type System, type Taking } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let { system }: { system: System } = $props();

  /** The car's ECUs taking part, those with a role first; null until known. */
  let ecus = $state<Taking[] | null>(null);
  let running = $state(false);
  /** The ECU being read while the check runs. */
  let current = $state<Taking | null>(null);
  /** What was read from each ECU so far, by bus and address. */
  let readings = $state.raw<Record<string, Reading>>({});
  let result = $state.raw<Report | null>(null);

  const key = (ecu: Taking) => `${ecu.bus} ${ecu.address}`;
  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
  const roles = $derived(ecus?.filter((ecu) => ecu.role) ?? []);
  const missing = $derived(system.ecus.filter((role) => !roles.some((ecu) => ecu.role === role.name)));
  /** The system's values, by ECU with a role. */
  const values = $derived(
    roles
      .map((ecu) => [ecu, readings[key(ecu)]] as const)
      .filter(([, reading]) => reading && Object.keys(reading.values).length),
  );

  onMount(() => {
    api.systemEcus(system).then((list) => (ecus = list), report);
    // Leaving the page ends the check once the read under way is done.
    return () => (running = false);
  });

  /**
   * Reads every ECU taking part, then evaluates, over and over until stopped.
   * The first pass reads everything once; later ones only what the checkpoints test.
   */
  async function start() {
    if (!ecus) return;
    running = true;
    readings = {};
    result = null;
    try {
      while (running) {
        for (const ecu of ecus) {
          if (!running) break;
          current = ecu;
          const reading = await api.readSystemEcu(system, ecu, readings[key(ecu)] ?? null);
          readings = { ...readings, [key(ecu)]: reading };
        }
        if (!running) break;
        result = await api.evaluateSystem(system, Object.values(readings));
        await pause(250);
      }
    } catch (error) {
      report(error);
    } finally {
      running = false;
      current = null;
    }
  }
</script>

<section class="panel system">
  <h2>{system.name}</h2>
  {#if system.instructions}<p>{system.instructions}</p>{/if}

  {#if ecus === null}
    <p class="muted">{s.diagnostics.loading}</p>
  {:else if !roles.length}
    <p class="muted">{s.diagnostics.noEcus}</p>
  {:else}
    <dl class="list">
      {#each roles as ecu (key(ecu))}
        <dt>{ecu.role}</dt>
        <dd>{ecu.name}</dd>
      {/each}
      {#each missing as role (role.role)}
        <dt>{role.name}</dt>
        <dd class="missing">{s.diagnostics.notFound}</dd>
      {/each}
    </dl>
    <div class="toolbar">
      {#if running}
        <button onclick={() => (running = false)}>{s.diagnostics.stop}</button>
        {#if current}<span class="muted">{s.diagnostics.reading(current.name)}</span>{/if}
      {:else}
        <button class="primary" onclick={start}>{s.diagnostics.start}</button>
        {#if !result}<span class="muted small">{s.diagnostics.firstPass}</span>{/if}
      {/if}
    </div>
  {/if}

  {#if result}
    <div class="verdict {result.verdict.level}" role="status">
      <h3>{result.verdict.headline}</h3>
      <p>{result.verdict.explanation}</p>
      {#if result.verdict.action}
        <p><strong>{s.diagnostics.whatToDo}</strong> {result.verdict.action}</p>
      {/if}
    </div>
  {/if}

  <h3>{s.diagnostics.checkpointsTitle}</h3>
  <ol class="checkpoints">
    {#each system.checks as check, i (i)}
      {@const outcome = result?.checks[i]}
      <li>
        <span class="tag {outcome?.state ?? ''}">{outcome ? s.diagnostics.states[outcome.state] : "—"}</span>
        <span>
          {check.title}
          {#if check.precondition}<span class="muted small">· {s.diagnostics.condition}</span>{/if}
        </span>
        {#if outcome?.values.length}<span class="muted small">{outcome.values.join("; ")}</span>{/if}
      </li>
    {/each}
  </ol>

  {#if result?.findings.length}
    <h3>{s.diagnostics.findings}</h3>
    <ul class="findings">
      {#each result.findings as finding, i (i)}
        <li>
          <strong>{finding.ecu}</strong>: {finding.text}
          {#if finding.action}<br /><span class="muted small">{finding.action}</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if result?.notes.length}
    <ul class="muted small">
      {#each result.notes as note, i (i)}<li>{note}</li>{/each}
    </ul>
  {/if}

  {#if values.length}
    <h3>{s.diagnostics.values}</h3>
    {#each values as [ecu, reading] (key(ecu))}
      <details>
        <summary>
          {ecu.role} · {ecu.name}
          <span class="muted small">{s.diagnostics.valueCount(Object.keys(reading.values).length)}</span>
        </summary>
        <dl class="list">
          {#each Object.entries(reading.values) as [name, value] (name)}
            <dt>{name}</dt>
            <dd>{value ?? s.diagnostics.noAnswer}</dd>
          {/each}
        </dl>
      </details>
    {/each}
  {/if}
</section>
