<script lang="ts">
  import { s } from "./strings";

  let { label, cancel, stopping = false, done, total }: {
    label: string;
    cancel: () => void;
    stopping?: boolean;
    done?: number;
    total?: number;
  } = $props();

  // The action that started the scan is now disabled. Keep Cancel in reach.
  function focusCancel(button: HTMLButtonElement) {
    button.focus({ preventScroll: true });
    button.scrollIntoView({ block: "nearest" });
  }
</script>

<div class="progress">
  <progress aria-label={label} max={total || 1} value={total ? done : undefined}></progress>
  <span role="status">{stopping ? s.vehicle.cancelling : label}</span>
  <button use:focusCancel disabled={stopping} onclick={cancel}>{s.cancel}</button>
</div>
