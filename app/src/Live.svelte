<script lang="ts">
  import { api, type EcuView, type RequestValues } from "./api";
  import { report } from "./notice.svelte";
  import { explain, meanings } from "./glossary";
  import { s } from "./strings";
  import ScreenView from "./ScreenView.svelte";

  let { ecu, expert }: { ecu: EcuView; expert: boolean } = $props();

  const categories = $derived(Object.entries(ecu.layout?.categories ?? {}));
  // What the ECU's own caption says needn't be repeated on each of its screens.
  const known = $derived(meanings(`${ecu.card.group} ${ecu.card.name}`));
  let current = $state("");
  let values = $state<Record<string, RequestValues>>({});

  $effect(() => {
    if (!current) current = categories[0]?.[1][0] ?? "";
  });

  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  // Reads the open screen over and over while it is shown.
  $effect(() => {
    const screen = current;
    if (!screen) return;
    let shown = true;
    values = {};
    (async () => {
      try {
        await api.openScreen(screen);
        while (shown) {
          const read = await api.readScreen(screen);
          if (shown) values = read;
          await pause(250);
        }
      } catch (error) {
        if (shown) report(error);
      }
    })();
    return () => {
      shown = false;
    };
  });
</script>

{#snippet caption(name: string)}
  {@const text = explain(name, known)}
  {#if text}<span class="caption">{text}</span>{/if}
{/snippet}

{#if !ecu.layout || categories.length === 0}
  <p class="muted">{s.live.noScreens}</p>
{:else}
  <div class="live">
    <nav class="screens" aria-label={s.live.screens}>
      {#each categories as [category, screens] (category)}
        <details open>
          <summary>{category}{@render caption(category)}</summary>
          {#each screens as name, i (i)}
            <button class:active={name === current} onclick={() => (current = name)}>{name}{@render caption(name)}</button>
          {/each}
        </details>
      {/each}
    </nav>
    {#if ecu.layout.screens[current]}
      {#key current}
      <ScreenView
        name={current}
        caption={explain(current, known)}
        screen={ecu.layout.screens[current]}
        {values}
        units={ecu.units}
        choices={ecu.choices}
        {expert}
        onpressed={(replies) => (values = { ...values, ...replies })}
      />
      {/key}
    {/if}
  </div>
{/if}
