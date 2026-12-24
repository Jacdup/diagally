<script lang="ts" module>
  import type { IconName } from "./icons";
  export type { IconName };
</script>

<script lang="ts">
  let { name }: { name: IconName } = $props();
</script>

<svg
  viewBox="0 0 64 64"
  width="22"
  height="22"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <use href="#icon-{name}" />
</svg>
