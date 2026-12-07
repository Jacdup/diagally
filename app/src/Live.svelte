<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, type EcuView, type RequestValues } from "./api";
  import { notice, report } from "./notice.svelte";
  import { explain, meanings } from "./glossary";
  import { s } from "./strings";
  import ScreenView from "./ScreenView.svelte";

  let { ecu, expert }: { ecu: EcuView; expert: boolean } = $props();

  const categories = $derived(Object.entries(ecu.layout?.categories ?? {}));
  // What the ECU's own caption says needn't be repeated on each of its screens.
  const known = $derived(meanings(`${ecu.card.group} ${ecu.card.name}`));
  let current = $state("");
  let search = $state("");
  /** Whether screen `name`, or a value on it, is what's searched for. */
  function found(name: string) {
    const screen = ecu.layout?.screens[name];
    const fields = [...(screen?.displays ?? []), ...(screen?.inputs ?? [])].map((field) => field.data);
    return [name, ...fields].some((text) => text.toLowerCase().includes(search.trim().toLowerCase()));
  }
  let values = $state<Record<string, RequestValues>>({});
  /** The open screen's recording to a CSV file, and its readings so far. */
  let recording = $state<{ path: string; readings: number } | null>(null);

  $effect(() => {
    if (!current) current = categories[0]?.[1][0] ?? "";
  });

  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  // Reads the open screen over and over while it is shown. After an error,
  // such as the adapter unplugged, it says so once and keeps trying.
  $effect(() => {
    const screen = current;
    if (!screen) return;
    let shown = true;
    values = {};
    (async () => {
      let failing = false;
      const attempt = async (step: () => Promise<void>) => {
        try {
          await step();
          failing = false;
          return true;
        } catch (error) {
          if (shown && !failing) report(error);
          failing = true;
          await pause(1000);
          return false;
        }
      };
      while (shown && !(await attempt(() => api.openScreen(screen)))) {}
      while (shown) {
        await attempt(async () => {
          // A screen with nothing to read would let the ECU's session, and any control held, lapse.
          if (!ecu.layout?.screens[screen].displays.length) await api.testerPresent();
          const read = await api.readScreen(screen);
          if (!shown) return;
          values = read;
          if (recording) recording.readings++;
        });
        await pause(250);
      }
    })();
    return () => {
      shown = false;
      // Leaving the screen ends its recording.
      stop();
    };
  });

  /** Starts recording the open screen, to a file the user names; or stops. */
  async function record() {
    if (recording) return stop();
    const screen = current;
    const stamp = new Date().toLocaleString("sv").slice(0, 16).replace(":", "-");
    const name = `${ecu.card.name} - ${screen} ${stamp}`.replace(/[\\/:*?"<>|]/g, "-");
    const path = await save({
      title: s.live.saveRecording,
      defaultPath: `${name}.csv`,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (!path || screen !== current) return;
    try {
      await api.startRecording(screen, path);
      recording = { path, readings: 0 };
    } catch (error) {
      report(error);
    }
  }

  async function stop() {
    const done = recording;
    if (!done) return;
    recording = null;
    try {
      notice.message = s.live.recorded(await api.stopRecording(), done.path);
    } catch (error) {
      report(error);
    }
  }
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
      <input type="search" bind:value={search} placeholder={s.live.search} aria-label={s.live.search} />
      {#each categories as [category, all] (category)}
        <!-- Values on no screen ("…") run to thousands: only searches list them. -->
        {@const screens = search.trim() ? all.filter(found).slice(0, 200) : category.startsWith("…") ? [] : all}
        {#if screens.length}
        <details open>
          <summary>{category}{@render caption(category)}</summary>
          {#each screens as name, i (i)}
            <button class:active={name === current} onclick={() => (current = name)}>{name}{@render caption(name)}</button>
          {/each}
        </details>
        {/if}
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
        recording={recording?.readings ?? null}
        onrecord={record}
        onpressed={(replies) => (values = { ...values, ...replies })}
      />
      {/key}
    {/if}
  </div>
{/if}
