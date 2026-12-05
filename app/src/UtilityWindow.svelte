<script lang="ts">
  import type { Utility } from "./utilities";
  import Toast from "./Toast.svelte";

  let { utility }: { utility: Utility } = $props();
</script>

<svelte:head><title>{utility.name}</title></svelte:head>

<main class="utility">
  <utility.component {...utility.props} />
</main>
<Toast />
