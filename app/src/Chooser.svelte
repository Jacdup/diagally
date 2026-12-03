<script lang="ts">
  import { api, type Card, type Definition } from "./api";
  import { explain } from "./glossary";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let {
    card,
    onchoose,
    onclose,
  }: {
    /** The scanned ECU to choose a definition for, else any of the vehicle's. */
    card: Card | null;
    onchoose: (definition: Definition) => void;
    onclose: () => void;
  } = $props();

  /** Rows drawn at once: a whole database has thousands. */
  const SHOWN = 200;

  let definitions = $state<Definition[] | null>(null);
  let search = $state("");
  /** Lists every vehicle's definitions, not only the chosen vehicle's. */
  let every = $state(false);

  $effect(() => {
    const all = every;
    definitions = null;
    api.definitions(card, all).then((list) => {
      if (all === every) definitions = list;
    }, report);
  });

  // What a search looks in, worked out once: the whole database has thousands.
  const searchable = $derived(
    (definitions ?? []).map((d) => ({
      definition: d,
      text: `${d.name} ${d.group} ${explain(`${d.group} ${d.name}`)} ${d.address}`.toLowerCase(),
    })),
  );

  const matching = $derived.by(() => {
    const words = search.toLowerCase().split(/\s+/).filter(Boolean);
    return searchable.filter(({ text }) => words.every((word) => text.includes(word))).map((d) => d.definition);
  });

  const identity = (ident: Card["ident"]) =>
    [ident.supplier_code, ident.soft_version, ident.version].map((part) => part.trim()).filter(Boolean).join(" · ");
  const focus = (node: HTMLElement) => node.focus();
</script>

<svelte:window onkeydown={(event) => event.key === "Escape" && onclose()} />

<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="dialog wide" role="dialog" aria-modal="true" aria-labelledby="chooser-title">
  <h2 id="chooser-title">{card ? s.chooser.titleFor(card) : s.chooser.title}</h2>
  <p class="muted small">{card ? s.chooser.hintFor : every ? s.chooser.hintEvery : s.chooser.hint}</p>
  {#if card && identity(card.ident)}
    <p class="small">{s.chooser.reports(identity(card.ident))}</p>
  {/if}
  <input bind:value={search} placeholder={s.chooser.search} aria-label={s.chooser.search} use:focus />
  {#if !card}
    <label class="check small">
      <input type="checkbox" bind:checked={every} />
      {s.chooser.every}
    </label>
  {/if}
  <div class="choices">
    {#if definitions === null}
      <p class="muted">{s.chooser.loading}</p>
    {:else if !matching.length}
      <p class="muted">{s.chooser.none}</p>
    {/if}
    {#each matching.slice(0, SHOWN) as definition (definition.href)}
      {@const meaning = explain(`${definition.group} ${definition.name}`)}
      <button class="choice" onclick={() => onchoose(definition)}>
        <span class="title">{definition.name}</span>
        {#if meaning}<span class="small">{meaning}</span>{/if}
        <span class="muted small">
          {definition.group} · {definition.address}{definition.bus === "KWP2000" ? ` · ${s.vehicle.kline}` : ""}
          {#if definition.ident && identity(definition.ident)}· {identity(definition.ident)}{/if}
        </span>
        {#if (card || every) && definition.fitted}<span class="tag exact">{s.chooser.fitted}</span>{/if}
      </button>
    {/each}
    {#if matching.length > SHOWN}
      <p class="muted small">{s.chooser.more(matching.length - SHOWN)}</p>
    {/if}
  </div>
  <button class="primary" onclick={onclose}>{s.settingsPanel.close}</button>
</div>
