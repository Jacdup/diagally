<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, type EcuView, type RequestValues } from "./api";
  import { confirm, report, say } from "./notice.svelte";
  import { explain, meanings } from "./glossary";
  import { s } from "./strings";
  import SearchDropdown from "./SearchDropdown.svelte";
  import ScreenView from "./ScreenView.svelte";
  import { screenDelay } from "./screenDelay";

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
    const query = search.trim().toLowerCase();
    return [name, ...fields].some((text) => text.toLowerCase().includes(query)
      || ecu.descriptions?.[text]?.toLowerCase().includes(query));
  }
  /** The categories with the screens listed. Values on no screen ("…") run to thousands: only searches list them. */
  const listed = $derived(
    categories
      .map(([category, all]) => {
        const screens = search.trim() ? all.filter(found).slice(0, 200) : category.startsWith("…") ? [] : all;
        return [category, screens] as const;
      })
      .filter(([, screens]) => screens.length),
  );
  let values = $state<Record<string, RequestValues>>({});
  /** The open screen's recording to a CSV file, and its readings so far. */
  let recording = $state<{ path: string; readings: number } | null>(null);

  $effect(() => {
    if (!current) current = categories[0]?.[1][0] ?? "";
  });

  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  // Let an in-flight read settle before opening the next screen. Never repeat
  // a screen's startup actions automatically, since they can include writes.
  let pending = Promise.resolve(false);
  let retry = $state(0);
  let failed = $state(false);
  $effect(() => {
    const screen = current;
    void retry;
    failed = false;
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
      await pending;
      if (!shown) return;
      pending = attempt(() => api.openScreen(screen));
      if (!await pending) {
        if (shown) failed = true;
        return;
      }
      while (shown) {
        pending = attempt(async () => {
          // A screen with nothing to read would let the ECU's session, and any control held, lapse.
          if (!ecu.layout?.screens[screen].displays.length) await api.testerPresent();
          if (!shown) return;
          const read = await api.readScreen(screen);
          if (!shown) return;
          values = read;
          if (recording) recording.readings++;
        });
        await pending;
        await pause($screenDelay);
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

  let switching = $state(false);
  async function switchLine() {
    if (switching || recording || ecu.second_line == null) return;
    switching = true;
    const second = !ecu.second_line;
    try {
      if (!await confirm(s.live.switchLine, second ? s.live.secondary : s.live.primary)) return;
      await api.switchCanLine(ecu.generation, second);
      say(s.live.switched);
    } catch {
      report(s.live.failedLine);
    } finally {
      switching = false;
    }
  }

  function show(screen: string) {
    current = screen;
    document.querySelector("main")?.scrollTo(0, 0);
  }

  async function stop() {
    const done = recording;
    if (!done) return;
    recording = null;
    try {
      say(s.live.recorded(await api.stopRecording(), done.path));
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
    <SearchDropdown label={s.live.screens} placeholder={s.live.search} bind:search>
      {#snippet children(close)}
        <nav class="screens" aria-label={s.live.screens}>
          {#each listed as [category, screens] (category)}
            <details open>
              <summary>{category}{@render caption(category)}</summary>
              {#each screens as name, i (i)}
                <button aria-current={name === current} onclick={() => { close(); show(name); }}>{name}{@render caption(name)}</button>
              {/each}
            </details>
          {:else}
            <p class="muted small" role="status">{s.live.noneFound}</p>
          {/each}
        </nav>
      {/snippet}
    </SearchDropdown>
    {#if ecu.protocol === "CAN" && ecu.second_line != null}
      <button disabled={switching || !!recording} onclick={switchLine}>
        {ecu.second_line ? s.live.primary : s.live.secondary}
      </button>
    {/if}
    {#if failed}
      <button onclick={() => retry++}>{s.live.reopen}</button>
    {:else if ecu.layout.screens[current]}
      {#key current}
      <ScreenView
        name={current}
        caption={explain(current, known)}
        screen={ecu.layout.screens[current]}
        {values}
        units={ecu.units}
        descriptions={ecu.descriptions}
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
