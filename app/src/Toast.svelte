<script lang="ts">
  import { notice } from "./notice.svelte";
  import { s } from "./strings";
  import Icon from "./Icon.svelte";
</script>

{#if notice.message}
  <div class="toast" role="alert">
    <span>{notice.message}</span>
    <button class="icon" onclick={() => (notice.message = "")} aria-label={s.dismiss}>
      <Icon name="close" />
    </button>
  </div>
{/if}
