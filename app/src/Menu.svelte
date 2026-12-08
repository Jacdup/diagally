<script lang="ts">
  import type { Snippet } from "svelte";

  /** A button opening a list of buttons. */
  let {
    label,
    quiet = false,
    disabled = false,
    children,
  }: { label: Snippet; quiet?: boolean; disabled?: boolean; children: Snippet } = $props();

  let open = $state(false);
  let menu: HTMLElement;
  let toggle: HTMLButtonElement;
</script>

<!-- Choosing an item closes the menu, like a click or focus elsewhere. -->
<svelte:window
  onclick={(event) => toggle.contains(event.target as Node) || (open = false)}
  onfocusin={(event) => menu.contains(event.target as Node) || (open = false)}
  onkeydown={(event) => {
    if (!open || event.key !== "Escape") return;
    open = false;
    toggle.focus();
  }}
/>

<div class="menu" bind:this={menu}>
  <button class={["drop", { quiet }]} bind:this={toggle} aria-expanded={open} {disabled} onclick={() => (open = !open)}>
    {@render label()}
  </button>
  {#if open}<div class="menu-list">{@render children()}</div>{/if}
</div>
