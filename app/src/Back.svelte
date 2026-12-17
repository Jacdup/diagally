<script lang="ts">
  import { operating } from "./operations";
  import Icon from "./Icon.svelte";
  import { s } from "./strings";

  /** A sub-page's heading: Back to the page it came from, and its name. */
  let { title, onback }: { title: string; onback: () => void } = $props();
</script>

<div class="page-head">
  <button disabled={$operating} class="back" onclick={onback}><Icon name="back" />{s.back}</button>
  <strong class="page" {title}>{title}</strong>
</div>
