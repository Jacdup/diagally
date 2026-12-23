<script lang="ts">
  import { api, type Definition, type Ident } from "./api";
  import { blank, parseDocument, addReading } from "./authoring";
  import Dialog from "./Dialog.svelte";
  import SearchDropdown from "./SearchDropdown.svelte";
  import { s } from "./strings";

  let { loaded, onclose }: { loaded: boolean; onclose: () => void } = $props();
  const t = s.editor;
  let doc = $state(blank());
  let raw = $state<string>();
  let message = $state("");
  let search = $state("");
  let label = $state("");
  let request = $state("");
  let unit = $state("");
  let first = $state(3);
  let bits = $state(8);
  let left = $state(12);
  let top = $state(12);
  let screen = $state("");
  let project = $state("");
  let canId = $state("");
  let busy = $state(false);
  let ident = $state<Ident>({ diagnostic_version: "", supplier_code: "", soft_version: "", version: "" });
  const fields = Object.keys(t.identity) as (keyof Ident)[];
  const bus = ["CAN", "KWP2000", "ISO8", "DoIP"];
  const list = $derived(loaded ? api.definitions(null, true) : Promise.resolve<Definition[]>([]));
  const layout = $derived(doc.layout?.screens?.[screen]);
  const shown = $derived(doc.definition.obd);
  const json = () => JSON.stringify(doc, null, 2);
  let original = json();

  async function load(href?: string) {
    if (original !== (raw ?? json()) && !window.confirm(t.discard)) return;
    busy = true;
    try {
      doc = href ? await api.document(href) : blank();
      original = json();
      raw = undefined;
      screen = Object.keys(doc.layout?.screens ?? {})[0] ?? "";
      project = doc.entry.projects[0] ?? "";
      if (doc.entry.autoidents.length) ident = { ...doc.entry.autoidents[0] };
      message = "";
    } catch { message = t.invalid; }
    finally { busy = false; }
  }

  function apply() {
    try {
      doc = parseDocument(raw ?? json());
      raw = undefined;
      message = "";
      return true;
    } catch { message = t.badSource; return false; }
  }

  async function save() {
    if (!apply()) return;
    busy = true;
    try {
      if (await api.exportDefinition($state.snapshot(doc))) {
        original = json();
        message = t.done;
      }
    } catch { message = t.failed; }
    finally { busy = false; }
  }

  function place() {
    try {
      addReading(doc, label, request, first, bits, unit, screen, left, top);
      top += 36;
      label = request = message = "";
    } catch { message = t.invalid; }
  }

  async function identify() {
    try {
      const result = await api.identify(shown.funcaddr, shown.protocol, $state.snapshot(ident));
      message = result ? (result[1] ? t.match : t.approximate) + " · " + result[0] : t.none;
    } catch { message = t.invalid; }
  }

  async function reverse() {
    try { message = (await api.addresses(canId, project)).join(", ") || t.none; }
    catch { message = t.invalid; }
  }
</script>

<Dialog title={t.title} wide {onclose}>
  <p class="muted small">{t.help}</p>
  <div class="row">
    <button disabled={busy} onclick={() => load()}>{t.create}</button>
    {#if loaded}
      {#await list then definitions}
        <SearchDropdown label={t.load} placeholder={t.search} bind:search disabled={busy}>
          {#snippet children(close)}
            <div class="results">
              {#each definitions.filter(d => [d.name,d.group,d.address,d.href].join(" ").toLowerCase().includes(search.toLowerCase())).slice(0,200) as option}
                <button onclick={() => {close(); void load(option.href);}}>{option.name} · {option.address} · {option.href}</button>
              {:else}<p>{t.none}</p>{/each}
            </div>
          {/snippet}
        </SearchDropdown>
      {:catch}<p>{t.invalid}</p>{/await}
    {/if}
    <button class="primary" disabled={busy} onclick={save}>{t.export}</button>
  </div>
  {#if message}<p role="status">{message}</p>{/if}
  <fieldset disabled={busy || raw !== undefined}>
    <div class="fields">
      <label>{t.name}<input bind:value={doc.definition.ecuname} /></label>
      <label>{t.group}<input bind:value={shown.funcname} /></label>
      <label>{t.address}<input bind:value={shown.funcaddr} /></label>
      <label>{t.bus}<select bind:value={shown.protocol}>{#each bus as item}<option>{item}</option>{/each}</select></label>
      {#if shown.protocol === "CAN"}
        <label>{t.tx}<input bind:value={shown.send_id} /></label>
        <label>{t.rx}<input bind:value={shown.recv_id} /></label>
      {/if}
    </div>
    <details>
      <summary>{t.keywords}</summary>
      <div class="fields">
        {#each fields as key}<label>{t.identity[key]}<input bind:value={ident[key]} /></label>{/each}
        <label>{t.project}<input bind:value={project} /></label>
        {#if loaded}<label>{t.lookup}<input bind:value={canId} /></label>{/if}
      </div>
      <div class="row">
        <button disabled={!fields.every(k => ident[k]?.trim())} onclick={() => {
          doc.entry.autoidents.push($state.snapshot(ident));
          if (project.trim() && !doc.entry.projects.includes(project.trim())) doc.entry.projects.push(project.trim());
          message = t.addTarget + " · " + doc.entry.autoidents.length;
        }}>{t.addTarget}</button>
        {#if loaded}
          <button onclick={identify}>{t.identify}</button>
          <button onclick={reverse} disabled={!canId}>{t.lookup}</button>
        {/if}
      </div>
    </details>
    <details>
      <summary>{t.designer}</summary>
      <div class="fields">
        <label>{t.screen}<input list="screen-names" bind:value={screen} /></label>
        <datalist id="screen-names">{#each Object.keys(doc.layout?.screens ?? {}) as key}<option>{key}</option>{/each}</datalist>
        <label>{t.field}<input bind:value={label} /></label>
        <label>{t.request}<input bind:value={request} /></label>
        <label>{t.first}<input type="number" min="1" bind:value={first} /></label>
        <label>{t.size}<select bind:value={bits}>{#each [8,16,24,32] as n}<option value={n}>{n}</option>{/each}</select></label>
        <label>{t.unit}<input bind:value={unit} /></label>
        <label>{t.left}<input type="number" min="0" bind:value={left} /></label>
        <label>{t.top}<input type="number" min="0" bind:value={top} /></label>
      </div>
      <button onclick={place}>{t.add}</button>
      {#if layout?.width && layout.height}
        <div class="preview" style:aspect-ratio={layout.width + " / " + layout.height}>
          {#each layout.displays ?? [] as item}
            {#if item.rect}
              <span style:left={item.rect.left / layout.width * 100 + "%"} style:top={item.rect.top / layout.height * 100 + "%"}
                style:width={item.rect.width / layout.width * 100 + "%"}>{item.text}</span>
            {/if}
          {/each}
        </div>
      {/if}
    </details>
  </fieldset>
  {#if raw === undefined}
    <button disabled={busy} onclick={() => raw = json()}>{t.source}</button>
  {:else}
    <textarea aria-label={t.source} rows="14" spellcheck="false" bind:value={raw}></textarea>
    <button onclick={apply}>{t.update}</button>
    <button onclick={() => raw = undefined}>{s.cancel}</button>
  {/if}
</Dialog>

<style>
  fieldset { padding: 0; border: 0; margin: 1rem 0; }
  .fields { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: 0.65rem; margin: 0.65rem 0; }
  label { display: grid; gap: 0.25rem; font-size: 0.9rem; }
  input, select { min-width: 0; width: 100%; }
  summary { cursor: pointer; margin-top: 0.85rem; }
  textarea { width: 100%; font-family: monospace; }
  .preview { position: relative; background: var(--sunken); margin-top: 0.75rem; overflow: hidden; max-height: 22rem; }
  .preview span { background: var(--surface); position: absolute; font-size: 0.8rem; overflow: hidden; white-space: nowrap; }
</style>
