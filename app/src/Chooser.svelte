<script lang="ts">
  import { api, type Card, type Definition } from "./api";
  import { onMount } from "svelte";
  import Dialog from "./Dialog.svelte";
  import { explain } from "./glossary";
  import { identity, filterDefinitions } from "./chooser";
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

  let definitions = $state.raw<Definition[] | null>(null);
  let input: HTMLInputElement;
  let results: HTMLDivElement;
  onMount(() => input.focus());

  let search = $state("");
  /** Lists every vehicle's definitions, not only the chosen vehicle's. */
  let every = $state(false);

  $effect(() => {
    let current = true;
    definitions = null;
    api.definitions(card, every).then((list) => {
      if (current) definitions = list;
    }, (error) => {
      if (current) {
        definitions = [];
        report(error);
      }
    });
    return () => { current = false; };
  });

  // Cache the glossary lookup for both filtering and rendering.
  const searchable = $derived((definitions ?? []).map(definition => {
    const { group, name, address, ident } = definition;
    const meaning = explain(`${group} ${name}`);
    const details = ident ? identity(ident) : "";
    return { definition, meaning, details, text: [name, group, meaning, address, details].join(" ").toLowerCase() };
  }));
  const matching = $derived(filterDefinitions(searchable, search));

  function navigate(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.target === input) {
      if (event.key === "Enter") results.querySelector("button")?.click();
      else if (event.key === "ArrowDown") results.querySelector("button")?.focus();
      else return;
    } else if (event.target instanceof HTMLButtonElement) {
      const row = event.target;
      if (event.key === "ArrowUp") (row.previousElementSibling instanceof HTMLButtonElement ? row.previousElementSibling : input).focus();
      else if (event.key === "ArrowDown" && row.nextElementSibling instanceof HTMLButtonElement) row.nextElementSibling.focus();
      else return;
    } else return;
    event.preventDefault();
  }
</script>

<Dialog title={card ? s.chooser.titleFor(card) : s.chooser.title} wide {onclose}>
  {#if card && identity(card.ident)}
    <p class="small">{s.chooser.reports(identity(card.ident))}</p>
  {/if}
  {#if !card}
    <label class="check small">
      <input type="checkbox" bind:checked={every} />
      {s.chooser.every}
    </label>
  {/if}
  <input type="search" bind:this={input} bind:value={search} placeholder={s.chooser.search}
    aria-label={s.chooser.search} oninput={() => results.scrollTop = 0} onkeydown={navigate} />
  <div class="choices" bind:this={results}>
    {#if definitions === null}
      <p class="muted" role="status">{s.chooser.loading}</p>
    {:else if !matching.length}
      <p class="muted" role="status">{s.chooser.none}</p>
    {/if}
    {#each matching as { definition, meaning, details } (definition.href)}
      <button class="choice" onclick={() => onchoose(definition)} onkeydown={navigate}>
        <span class="title">{definition.name}</span>
        {#if meaning}<span class="small">{meaning}</span>{/if}
        <span class="muted small">
          {definition.group} · {definition.address}{definition.bus === "CAN" ? "" : ` · ${s.vehicle.buses[definition.bus]}`}
          {#if details}· {details}{/if}
        </span>
        {#if (card || every) && definition.fitted}<span class="tag exact">{s.chooser.fitted}</span>{/if}
      </button>
    {/each}
  </div>
</Dialog>
