<script lang="ts">
  import { api, type Activity } from "./api";
  import { report } from "./notice.svelte";
  import { confirm } from "./notice.svelte";
  import { s } from "./strings";

  let { ecu }: { ecu: string } = $props();

  /** Services that only read, or start a session: sent without asking. */
  const READS = ["10", "17", "18", "19", "1A", "21", "22", "23", "3E"];

  let typed = $state("");
  let query = $state("");
  const templates = api.writeTemplates();
  let template = $state("");
  let inputs = $state<Record<string, string>>({});

  async function preview(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    try {
      typed = await api.previewWrite(template, $state.snapshot(inputs));
      invalid = false;
    } catch {
      typed = "";
      report(s.command.badValues);
    } finally { busy = false; }
  }
  let activity = $state<Activity | null>();
  const counters = Object.keys(s.command.counts) as (keyof typeof s.command.counts)[];

  async function refresh() {
    try {
      activity = await api.adapterActivity();
    } catch { activity = null; }
  }

  async function inspect(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    try {
      const reply = await api.adapterQuery(query);
      sent = [{ request: query, reply, failed: false }, ...sent];
      query = "";
    } catch { report(s.command.unavailable); }
    finally { busy = false; await refresh(); }
  }
  let busy = $state(false);
  let invalid = $state(false);
  /** What was sent, most recent first, with the reply or why there is none. */
  let sent = $state<{ request: string; reply: string; failed: boolean }[]>([]);

  async function send(event: SubmitEvent) {
    event.preventDefault();
    const digits = typed.replace(/\s+/g, "").toUpperCase();
    invalid = !/^([0-9A-F]{2})+$/.test(digits);
    if (invalid) return;
    const request = digits.match(/../g)!.join(" ");
    const changes = !READS.includes(request.slice(0, 2));
    if (changes && !(await confirm(s.command.confirm(request, ecu), s.command.send, s.command.confirmTitle))) {
      return;
    }
    busy = true;
    try {
      sent = [{ request, reply: await api.sendCommand(request), failed: false }, ...sent];
      typed = "";
    } catch (error) {
      sent = [{ request, reply: String(error), failed: true }, ...sent];
    } finally {
      busy = false;
    }
  }
</script>

<section class="command">
  {#await templates then writes}
    {#if Object.keys(writes).length}
      <details>
        <summary>{s.command.templates}</summary>
        <form class="field" onsubmit={preview}>
          <select required bind:value={template} aria-label={s.command.choose} disabled={busy}
            onchange={() => { inputs = {}; typed = ""; }}>
            <option value="">{s.command.choose}</option>
            {#each Object.keys(writes) as name}<option>{name}</option>{/each}
          </select>
          {#each writes[template] ?? [] as field (field)}
            <label>{field}<input required disabled={busy} bind:value={inputs[field]} oninput={() => typed = ""} /></label>
          {/each}
          <button disabled={busy || !template}>{s.command.preview}</button>
        </form>
      </details>
    {/if}
  {:catch}<p class="problem">{s.command.unavailable}</p>{/await}
  <form class="field" onsubmit={send}>
    <label for="request">{s.command.request}</label>
    <div class="row">
      <input
        id="request"
        class="hex"
        bind:value={typed}
        aria-invalid={invalid}
        aria-describedby="request-problem"
        placeholder={s.command.placeholder}
        spellcheck="false"
        autocapitalize="characters"
        autocomplete="off"
      />
      <button class="primary" disabled={busy || !typed.trim()}>{s.command.send}</button>
    </div>
    <p id="request-problem" class="problem small" role="status">{invalid ? s.command.invalid : ""}</p>
  </form>
  <details ontoggle={(event) => { if (event.currentTarget.open) void refresh(); }}>
    <summary>{s.command.activity}</summary>
    <form class="field" onsubmit={inspect}>
      <label for="query">{s.command.adapter}</label>
      <div class="row">
        <input id="query" bind:value={query} spellcheck="false" />
        <button disabled={busy || !query.trim()}>{s.command.send}</button>
        <button type="button" onclick={refresh} disabled={busy}>{s.command.refresh}</button>
      </div>
      <span class="muted small">{s.command.queryHint}</span>
    </form>
    {#if activity}
      <div class="row small">{#each counters as key}<span>{s.command.counts[key]} {activity[key]}</span>{/each}</div>
      <pre class="console" style="max-height:16rem">{activity.exchanges.map(([line, reply]) => line + " → " + reply.trim()).join("\n")}</pre>
    {:else if activity === null}<p>{s.command.unavailable}</p>{/if}
  </details>
  <ol class="sent">
    {#each sent as entry, i (sent.length - i)}
      <li>
        <code>{entry.request}</code>
        <span class:problem={entry.failed}>{entry.failed ? entry.reply : `→ ${entry.reply}`}</span>
      </li>
    {/each}
  </ol>
</section>
