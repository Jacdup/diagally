<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, type EcuView, type RequestValues } from "./api";
  import { confirm, report, say } from "./notice.svelte";
  import { explain, meanings } from "./glossary";
  import { s } from "./strings";
  import { filterTabs, screenTabs } from "./screenTabs";
  import ScreenView from "./ScreenView.svelte";
  import { screenDelay } from "./screenDelay";

  let { ecu, expert }: { ecu: EcuView; expert: boolean } = $props();

  const id = $props.id();
  const tabs = $derived(screenTabs(ecu.layout));
  // What the ECU's own caption says needn't be repeated on each of its screens.
  const known = $derived(meanings(`${ecu.card.group} ${ecu.card.name}`));
  let current = $state("");
  let search = $state("");
  const listed = $derived(filterTabs(tabs, ecu.layout, ecu.descriptions, search));
  const active = $derived(listed.findIndex(tab => tab.name === current));
  let tablist = $state<HTMLDivElement>();

  // Moving focus must not run another screen's startup requests.
  function navigate(event: KeyboardEvent, index: number) {
    const count = listed.length;
    const next = { ArrowUp: (index + count - 1) % count, ArrowDown: (index + 1) % count,
      Home: 0, End: count - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    tablist?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[next]?.focus();
  }

  let values = $state<Record<string, RequestValues>>({});
  /** The open screen's recording to a CSV file, and its readings so far. */
  let recording = $state<{ path: string; readings: number } | null>(null);

  $effect(() => {
    if (!current) current = tabs[0]?.name ?? "";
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
    document.getElementById(id + "-panel")?.scrollIntoView({ block: "nearest" });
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

{#if !ecu.layout || !tabs.length}
  <p class="muted">{s.live.noScreens}</p>
{:else}
  <div class="live">
    <div class="screen-picker">
      <input type="search" aria-label={s.live.search} placeholder={s.live.search} bind:value={search}
        oninput={() => tablist?.scrollTo(0, 0)}
        onkeydown={event => {
          if (event.key === "Enter" && listed.length) show(listed[0].name);
          if (event.key === "ArrowDown") {
            event.preventDefault();
            tablist?.querySelector<HTMLButtonElement>('[role="tab"]')?.focus();
          }
        }} />
      <div class="screens" bind:this={tablist} role="tablist" aria-label={s.live.screens} aria-orientation="vertical">
        {#each listed as tab, i (tab.name)}
          {#if tab.category && tab.category !== listed[i-1]?.category}
            <div class="category">{tab.category}{@render caption(tab.category)}</div>
          {/if}
          <button role="tab" id={id + "-tab-" + i} aria-controls={id + "-panel"}
            aria-selected={i === active} tabindex={i === Math.max(0, active) ? 0 : -1}
            onkeydown={event => navigate(event, i)} onclick={() => show(tab.name)}>
            {tab.name}{@render caption(tab.name)}
          </button>
        {/each}
      </div>
      {#if !listed.length}<p class="muted small" role="status">{s.live.noneFound}</p>{/if}
    </div>
    <div role="tabpanel" id={id + "-panel"} aria-label={current} tabindex="0">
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
  </div>
{/if}
