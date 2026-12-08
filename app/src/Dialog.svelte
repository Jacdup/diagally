<script lang="ts">
  import type { Snippet } from "svelte";
  import { s } from "./strings";
  import Toast from "./Toast.svelte";

  let {
    title,
    wide = false,
    onclose,
    children,
  }: { title: string; wide?: boolean; onclose: () => void; children: Snippet } = $props();

  const modal = (node: HTMLDialogElement) => node.showModal();
</script>

<dialog class:wide aria-labelledby="dialog-title" closedby="any" {onclose} use:modal>
  <h2 id="dialog-title">{title}</h2>
  {@render children()}
  <form method="dialog"><button>{s.close}</button></form>
  <!-- The window's own toast is out of reach behind a modal dialog. -->
  <Toast />
</dialog>
