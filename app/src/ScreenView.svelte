<script lang="ts">
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api, type Field, type Rect, type RequestValues, type Screen } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let {
    name,
    screen,
    values,
    units,
    choices,
    expert,
    onpressed,
  }: {
    name: string;
    screen: Screen;
    values: Record<string, RequestValues>;
    units: Record<string, string>;
    choices: Record<string, string[]>;
    expert: boolean;
    onpressed: (replies: Record<string, RequestValues>) => void;
  } = $props();

  let mode = $state<"layout" | "list">(localStorage.getItem("screen-mode") === "layout" ? "layout" : "list");
  let inputs = $state<Record<string, string>>({});
  let width = $state(0);
  let busy = $state(false);

  $effect(() => localStorage.setItem("screen-mode", mode));

  // ddt4all draws DDT2000 layouts at 1/8 scale, with text at 1.75 px per point.
  const px = (units: number) => units / 8;
  const fontSize = (points: number) => `${points * 1.75}px`;
  // Fit the pane, but past 75% scroll instead: smaller text is unreadable.
  const scale = $derived(Math.min(1, Math.max(0.75, width / Math.max(1, px(screen.width)))));
  const box = (r: Rect) =>
    `left:${px(r.left)}px;top:${px(r.top)}px;width:${px(r.width)}px;height:${px(r.height)}px`;
  const align = (code: string) => ({ "1": "right", "2": "center" })[code] ?? "left";

  const value = (field: Field) => values[field.request]?.values[field.data] ?? null;
  const problem = (field: Field) => values[field.request]?.problem ?? undefined;
  function shown(field: Field) {
    const read = value(field);
    if (read === null) return s.live.noValue;
    // Text padding such as 00 bytes would show as boxes.
    const visible = read.replace(/[\u0000-\u001f\u007f]/g, "·");
    return units[field.data] ? `${visible} ${units[field.data]}` : visible;
  }

  async function press(index: number) {
    const button = screen.buttons[index];
    for (const message of button.messages) {
      if (!(await ask(message, { title: button.text, kind: "warning" }))) return;
    }
    busy = true;
    try {
      onpressed(await api.pressButton(name, index, $state.snapshot(inputs)));
    } catch (error) {
      report(error);
    } finally {
      busy = false;
    }
  }
</script>

{#snippet input(field: Field)}
  {#if choices[field.data]}
    <select bind:value={inputs[field.data]} disabled={!expert} aria-label={field.data}>
      {#each choices[field.data] as choice (choice)}
        <option>{choice}</option>
      {/each}
    </select>
  {:else}
    <input bind:value={inputs[field.data]} placeholder={shown(field)} disabled={!expert} aria-label={field.data} />
  {/if}
{/snippet}

<div class="screen">
  <div class="screen-head">
    <h2>{name}</h2>
    <div class="segmented" role="group">
      <button class:active={mode === "layout"} onclick={() => (mode = "layout")}>{s.live.layout}</button>
      <button class:active={mode === "list"} onclick={() => (mode = "list")}>{s.live.list}</button>
    </div>
  </div>
  {#if !expert && (screen.inputs.length || screen.buttons.length)}
    <p class="muted small">{s.live.expertOnly}</p>
  {/if}

  {#if mode === "layout"}
    <div class="canvas-wrap" bind:clientWidth={width}>
      <div class="canvas-size" style="width:{px(screen.width) * scale}px;height:{px(screen.height) * scale}px">
      <div class="canvas" style="width:{px(screen.width)}px;height:{px(screen.height)}px;transform:scale({scale})">
        {#each screen.labels as label, i (i)}
          {@const picture = label.text.startsWith("::pic:")}
          <div
            class="label"
            class:frame={picture || !label.text.trim()}
            style="{box(label.rect)};font-size:{fontSize(label.font.size)};font-weight:{label.font.bold
              ? 600
              : 400};text-align:{align(label.alignment)}"
          >
            {picture ? "" : label.text}
          </div>
        {/each}
        {#each screen.displays as field, i (i)}
          <div class="display" style="{box(field.rect)};font-size:{fontSize(field.font.size)}" title={problem(field)}>
            <span class="name" style="width:{px(field.width)}px">{field.data}</span>
            <span class="value" class:missing={value(field) === null}>{shown(field)}</span>
          </div>
        {/each}
        {#each screen.inputs as field, i (i)}
          <div class="display" style="{box(field.rect)};font-size:{fontSize(field.font.size)}">
            <span class="name" style="width:{px(field.width)}px">{field.data}</span>
            {@render input(field)}
          </div>
        {/each}
        {#each screen.buttons as button, index (index)}
          <button
            class="secondary"
            style="{box(button.rect)};font-size:{fontSize(button.font.size)}"
            disabled={!expert || busy}
            onclick={() => press(index)}>{button.text}</button
          >
        {/each}
      </div>
      </div>
    </div>
  {:else}
    <dl class="list">
      {#each screen.displays as field, i (i)}
        <dt>{field.data}</dt>
        <dd class:missing={value(field) === null} title={problem(field)}>{shown(field)}</dd>
      {/each}
      {#each screen.inputs as field, i (i)}
        <dt>{field.data}</dt>
        <dd>{@render input(field)}</dd>
      {/each}
    </dl>
    {#if screen.buttons.length}
      <div class="buttons">
        {#each screen.buttons as button, index (index)}
          <button class="secondary" disabled={!expert || busy} onclick={() => press(index)}>{button.text}</button>
        {/each}
      </div>
    {/if}
  {/if}
</div>
