<script lang="ts">
  import { notice } from "./notice.svelte";
  import { s } from "./strings";
  import Icon from "./Icon.svelte";

  $effect(() => {
    if (!notice.message || notice.error) return;
    const timer = setTimeout(() => { notice.message = ""; }, 5000);
    return () => clearTimeout(timer);
  });
</script>

{#if notice.message}
  <div class="toast" class:error={notice.error} role="alert">
    <span>{notice.message}</span>
    <button class="icon" onclick={() => (notice.message = "")} aria-label={s.dismiss} title={s.dismiss}>
      <Icon name="close" />
    </button>
  </div>
{/if}
