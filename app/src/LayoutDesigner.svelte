<script lang="ts">
  import { objects, position, type Design, type Rect } from "./authoring";
  import { s } from "./strings";

  let { layout }: { layout: Design } = $props();
  const t = $derived(s.editor);
  const items = $derived(objects(layout));
  const coordinates = ["left", "top", "width", "height"] as const;
  let selected = $state(0);
  const current = $derived(items[selected]?.rect);
  let canvas = $state<HTMLDivElement>();
  let drag: { id: number; x: number; y: number; left: number; top: number } | undefined;

  function pick(event: PointerEvent & { currentTarget: HTMLButtonElement }, index: number) {
    if (!event.isPrimary || event.button !== 0) return;
    selected = index;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag = { id: event.pointerId, x: event.clientX, y: event.clientY, ...items[index].rect };
  }

  function move(event: PointerEvent) {
    if (!drag || drag.id !== event.pointerId || !current || !canvas) return;
    const bounds = canvas.getBoundingClientRect();
    position(layout, current, {
      left: drag.left + (event.clientX - drag.x) * layout.width / bounds.width,
      top: drag.top + (event.clientY - drag.y) * layout.height / bounds.height,
    });
  }

  function nudge(event: KeyboardEvent, rect: Rect) {
    const x = Number(event.key === "ArrowRight") - Number(event.key === "ArrowLeft");
    const y = Number(event.key === "ArrowDown") - Number(event.key === "ArrowUp");
    if (!x && !y) return;
    event.preventDefault();
    position(layout, rect, { left: rect.left + 8 * x, top: rect.top + 8 * y });
  }
</script>

{#if items.length}
  <p class="muted small">{t.move}</p>
  <div class="preview" bind:this={canvas} style:aspect-ratio={layout.width + " / " + layout.height}
    style:max-width={32 * layout.width / layout.height + "rem"}>
    {#each items as item, i}
      {@const rect = item.rect}
      <button type="button" class:chosen={i === selected} aria-pressed={i === selected}
        style:left={rect.left / layout.width * 100 + "%"} style:top={rect.top / layout.height * 100 + "%"}
        style:width={rect.width / layout.width * 100 + "%"} style:height={rect.height / layout.height * 100 + "%"}
        onpointerdown={e => pick(e, i)} onpointermove={move}
        onlostpointercapture={() => drag = undefined} onkeydown={e => nudge(e, rect)}
        onfocus={() => selected = i} onclick={() => selected = i}>
        {item.text || t.objects[item.kind]}
      </button>
    {/each}
  </div>
  <div class="geometry">
    <label>{t.item}
      <select bind:value={selected}>
        {#each items as item, i}<option value={i}>{i + 1} · {t.objects[item.kind]} · {item.text}</option>{/each}
      </select>
    </label>
    {#if current}
      {#each coordinates as key}
        <label>{t[key]}<input type="number" step="0.125" value={current[key] / 8}
          onchange={e => {
            position(layout, current, { [key]: e.currentTarget.valueAsNumber * 8 });
            e.currentTarget.value = String(current[key] / 8);
          }} /></label>
      {/each}
    {/if}
  </div>
{/if}

<style>
  .preview { position: relative; background: var(--sunken); overflow: hidden; margin-inline: auto; }
  .preview button { position: absolute; display: block; padding: 0; min-height: 0; min-width: 0; font-size: 0.8rem;
    overflow: hidden; white-space: nowrap; text-overflow: ellipsis; touch-action: none; cursor: grab; }
  .preview button:active { cursor: grabbing; }
  .chosen { outline: 2px solid currentColor; outline-offset: -2px; z-index: 1; }
  .geometry { display: flex; flex-wrap: wrap; gap: 0.5rem; margin-block: 0.5rem; }
  label { display: grid; flex: 1 1 5rem; gap: 0.25rem; font-size: 0.9rem; min-width: 0; }
  label:first-child { flex-basis: 12rem; }
  input, select { min-width: 0; width: 100%; }
</style>
