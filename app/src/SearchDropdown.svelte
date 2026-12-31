<script lang="ts">
  import type { Snippet } from "svelte";

  let { label, placeholder, search = $bindable(""), disabled = false, children }: {
    label: string;
    placeholder: string;
    search: string;
    disabled?: boolean;
    children: Snippet<[() => void]>;
  } = $props();

  const id = $props.id();
  let trigger: HTMLButtonElement;
  let panel: HTMLDivElement;
  let input: HTMLInputElement;
  let results: HTMLDivElement;
  let open = $state(false);

  function place() {
    const box = trigger.getBoundingClientRect();
    const above = innerHeight - box.bottom < 220 && box.top > innerHeight - box.bottom;
    panel.style.left = Math.max(8, Math.min(box.left, innerWidth - panel.offsetWidth - 8)) + "px";
    panel.style.top = above ? "auto" : box.bottom + 5 + "px";
    panel.style.bottom = above ? innerHeight - box.top + 5 + "px" : "auto";
    panel.style.maxHeight = Math.max(110, Math.min(380, (above ? box.top : innerHeight - box.bottom) - 14)) + "px";
  }

  function close() {
    panel.hidePopover();
    trigger.focus();
  }

  function toggle() {
    // The selection may have unmounted the dropdown before the queued toggle.
    if (!panel) return;
    open = panel.matches(":popover-open");
    if (open) {
      place();
      results.scrollTop = 0;
      input.focus();
    } else search = "";
  }

  function navigate(event: KeyboardEvent) {
    if (!open || !panel.contains(event.target as Node) || event.isComposing) return;
    const enter = event.key === "Enter" && event.target === input;
    if (!enter && event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const options = Array.from(results.querySelectorAll<HTMLButtonElement>("button:enabled"))
      .filter((button) => button.getClientRects().length);
    if (enter) options[0]?.click();
    else {
      const index = options.indexOf(document.activeElement as HTMLButtonElement);
      const next = event.key === "ArrowDown" ? index + 1 : index < 0 ? options.length - 1 : index - 1;
      (options[next] ?? input).focus();
    }
  }

  $effect(() => {
    if (!open) return;
    if (disabled) panel.hidePopover();
    const scroll = (event: Event) => {
      if (!panel.contains(event.target as Node)) place();
    };
    document.addEventListener("scroll", scroll, true);
    return () => document.removeEventListener("scroll", scroll, true);
  });
</script>

<svelte:window onkeydown={navigate} onresize={() => open && place()} />
<button type="button" class="drop" {disabled} bind:this={trigger} popovertarget={id} aria-expanded={open}>{label}</button>
<div {id} popover="auto" bind:this={panel} ontoggle={toggle} class="dropdown">
  <input type="search" {placeholder} aria-label={placeholder} bind:this={input} bind:value={search}
    oninput={() => (results.scrollTop = 0)} />
  <div class="results" bind:this={results}>
    {#if open}{@render children(close)}{/if}
  </div>
</div>

<style>
  .dropdown {
    position: fixed;
    inset: auto;
    margin: 0;
    width: min(26rem, calc(100vw - 16px));
    padding: 0.45rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.18);
    background: var(--surface);
    color: var(--text);
  }
  .dropdown:popover-open { display: flex; flex-direction: column; gap: 0.45rem; }
  input { width: 100%; flex: none; }
  .results { overflow-y: auto; overscroll-behavior: contain; }
  .results :global(button) {
    text-align: left;
    width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
    border-color: transparent;
    background: none;
    padding: 0.55rem 0.65rem;
  }
  .results :global(button:is(:hover, :focus-visible)) {
    background: var(--selected);
    outline-offset: -2px;
  }
</style>
