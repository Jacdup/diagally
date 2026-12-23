<script lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import { api, type Field, type Rect, type RequestValues, type Screen } from "./api";
  import { confirm, report } from "./notice.svelte";
  import Segmented from "./Segmented.svelte";
  import { s } from "./strings";
  import { layoutColor } from "./presentation";

  let original = $state(localStorage.getItem("layout-colors") === "true");
  $effect(() => localStorage.setItem("layout-colors", String(original)));
  const paint = (color: string) => original ? layoutColor(color) : undefined;

  let {
    name,
    caption,
    screen,
    values,
    units,
    descriptions = {},
    choices,
    expert,
    recording,
    onrecord,
    onpressed,
  }: {
    name: string;
    caption: string;
    screen: Screen;
    values: Record<string, RequestValues>;
    units: Record<string, string>;
    descriptions: Record<string, string>;
    choices: Record<string, string[]>;
    expert: boolean;
    /** Readings recorded so far, or null when not recording. */
    recording: number | null;
    onrecord: () => void;
    onpressed: (replies: Record<string, RequestValues>) => void;
  } = $props();

  let mode = $state<"layout" | "list">(localStorage.getItem("screen-mode") === "layout" ? "layout" : "list");
  let inputs = $state<Record<string, string>>({});
  let width = $state(0);
  let busy = $state(false);

  $effect(() => localStorage.setItem("screen-mode", mode));

  // Write boxes start at the value the ECU reports, as in ddt4all.
  $effect(() => {
    for (const field of screen.inputs) {
      if (inputs[field.data] !== undefined) continue;
      const current = Object.values(values)
        .map((read) => read.values[field.data])
        .find((value) => value != null);
      const options = choices[field.data];
      if (current != null && (!options || options.includes(current))) inputs[field.data] = current;
    }
  });

  // ddt4all draws DDT2000 layouts at 1/8 scale, with text at 1.75 px per point.
  const px = (units: number) => units / 8;
  const fontSize = (points: number) => `${points * 1.75}px`;
  // The whole screen fits the pane, so no write box ends up out of sight.
  const scale = $derived(Math.min(1, width / Math.max(1, px(screen.width))));
  const box = (r: Rect) =>
    `left:${px(r.left)}px;top:${px(r.top)}px;width:${px(r.width)}px;height:${px(r.height)}px`;
  const align = (code: string) => ({ "1": "right", "2": "center" })[code] ?? "left";

  // Smaller labels go on top, as in ddt4all, so pictures don't hide them.
  const area = (r: Rect) => r.width * r.height;
  const labels = $derived([...screen.labels].sort((a, b) => area(b.rect) - area(a.rect)));
  const pictureName = (text: string) => (text.startsWith("::pic:") ? text.slice("::pic:".length) : null);
  // Data URLs by name, once loaded; the frame stays where the database has no such picture.
  const pictures = new SvelteMap<string, string>();
  const asked = new Set<string>();
  $effect(() => {
    if (mode !== "layout") return;
    for (const label of screen.labels) {
      const name = pictureName(label.text);
      if (name === null || asked.has(name)) continue;
      asked.add(name);
      api.picture(name).then((url) => pictures.set(name, url), () => {});
    }
  });

  const value = (field: Field) => values[field.request]?.values[field.data] ?? null;
  const problem = (field: Field) => values[field.request]?.problem ?? undefined;
  function shown(field: Field) {
    const read = value(field);
    if (read === null) return s.live.noValue;
    // Text padding such as 00 bytes would show as boxes.
    const visible = read.replace(/[\u0000-\u001f\u007f]/g, "·");
    return units[field.data] ? `${visible} ${units[field.data]}` : visible;
  }

  /**
   * The list view: one row per data, with its value and, in Expert mode, its
   * write box and the button that sends it. Buttons that send no input follow.
   */
  const list = $derived.by(() => {
    type Row = { data: string; read?: Field; write?: Field; button?: number };
    const rows = new Map<string, Row>();
    for (const field of screen.displays) {
      if (!rows.has(field.data)) rows.set(field.data, { data: field.data, read: field });
    }
    for (const field of screen.inputs) {
      const row = rows.get(field.data) ?? { data: field.data };
      row.write ??= field;
      rows.set(field.data, row);
    }
    const placed = new Set<number>();
    for (const row of rows.values()) {
      const request = row.write?.request;
      if (!request) continue;
      const button = screen.buttons.findIndex(
        (b, index) => !placed.has(index) && b.send.some((send) => send.request === request),
      );
      if (button >= 0) {
        row.button = button;
        placed.add(button);
      }
    }
    const others = screen.buttons.map((_, index) => index).filter((index) => !placed.has(index));
    return { rows: [...rows.values()], others };
  });

  async function press(index: number) {
    const button = screen.buttons[index];
    // Most buttons carry an empty notice; ddt4all skips those too.
    for (const message of button.messages.filter((text) => text.trim())) {
      if (!(await confirm(message, s.proceed, button.text))) return;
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
      {#each choices[field.data] as choice, i (i)}
        <option>{choice}</option>
      {/each}
    </select>
  {:else}
    <input bind:value={inputs[field.data]} placeholder={shown(field)} disabled={!expert} aria-label={field.data} />
  {/if}
{/snippet}

{#snippet button(index: number, data?: string)}
  <!-- An empty box would be sent as zeros. -->
  <button disabled={!expert || busy || (!!data && !inputs[data])} onclick={() => press(index)}>{screen.buttons[index].text}</button>
{/snippet}

<div class="screen">
  <div class="screen-head">
    <div>
      <h2>{name}</h2>
      {#if caption}<p class="muted small">{caption}</p>{/if}
    </div>
    <div class="row">
      {#if screen.displays.length}
        <button class:recording={recording !== null} onclick={onrecord}>
          {recording === null ? s.live.record : s.live.stopRecording(recording)}
        </button>
      {/if}
      {#if mode === "layout" && screen.width}
        <label class="row small"><input type="checkbox" bind:checked={original} />{s.live.colors}</label>
      {/if}
      <Segmented label={s.live.view} options={{ list: s.live.list, layout: s.live.layout }} bind:value={mode} />
    </div>
  </div>
  {#if !expert && (screen.inputs.length || screen.buttons.length)}
    <p class="muted small">{s.live.expertOnly}</p>
  {/if}

  {#if mode === "list" || !screen.width}
    <div class="rows">
      {#each list.rows as row (row.data)}
        <span class="name" title={descriptions[row.data]}>{row.data}</span>
        {#if row.read}
          <span class="read" class:missing={value(row.read) === null} title={problem(row.read)}>{shown(row.read)}</span>
        {/if}
        {#if expert && row.write}
          <span class="write">
            {@render input(row.write)}
            {#if row.button !== undefined}{@render button(row.button, row.data)}{/if}
          </span>
        {/if}
      {/each}
    </div>
    {#if expert && list.others.length}
      <div class="buttons">
        {#each list.others as index (index)}{@render button(index)}{/each}
      </div>
    {/if}
  {:else}
    <div class="canvas-wrap" bind:clientWidth={width}>
      <div class="canvas-size" style="width:{px(screen.width) * scale}px;height:{px(screen.height) * scale}px">
        <div class="canvas" style:background-color={paint(screen.color)} style="width:{px(screen.width)}px;height:{px(screen.height)}px;transform:scale({scale})">
          {#each labels as label, i (i)}
            {@const picture = pictureName(label.text)}
            {#if picture !== null && pictures.has(picture)}
              <img src={pictures.get(picture)} alt="" style={box(label.rect)} />
            {:else}
              <div
                class="label"
                style:background-color={paint(label.color)} style:color={paint(label.font_color)}
                class:frame={picture !== null || !label.text.trim()}
                style="{box(label.rect)};font-size:{fontSize(label.font.size)};font-weight:{label.font.bold
                  ? 600
                  : 400};text-align:{align(label.alignment)}"
              >
                {picture === null ? label.text : ""}
              </div>
            {/if}
          {/each}
          {#each screen.displays as field, i (i)}
            <div class="display" style:background-color={paint(field.color)}
              style="{box(field.rect)};font-size:{fontSize(field.font.size)}" title={problem(field)}>
              <span class="name" title={descriptions[field.data]} style:color={paint(field.font_color)} style="width:{px(field.width)}px">{field.data}</span>
              <span class="value" class:missing={value(field) === null}>{shown(field)}</span>
            </div>
          {/each}
          {#each screen.inputs as field, i (i)}
            <div class="display" style:background-color={paint(field.color)}
              style="{box(field.rect)};font-size:{fontSize(field.font.size)}">
              <span class="name" title={descriptions[field.data]} style:color={paint(field.font_color)} style="width:{px(field.width)}px">{field.data}</span>
              {@render input(field)}
            </div>
          {/each}
          {#each screen.buttons as button, index (index)}
            <button
              style="{box(button.rect)};font-size:{fontSize(button.font.size)}"
              disabled={!expert || busy}
              onclick={() => press(index)}>{button.text}</button
            >
          {/each}
        </div>
      </div>
    </div>
  {/if}
</div>
