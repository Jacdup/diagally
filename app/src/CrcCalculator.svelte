<script lang="ts">
  import { api } from "./api";
  import { report } from "./notice.svelte";
  import { s } from "./strings";

  let vin = $state("");
  let crc = $state("");

  $effect(() => {
    const asked = vin;
    api.vinCrc(asked).then((result) => {
      if (asked === vin) crc = result;
    }, report);
  });

  const focus = (node: HTMLElement) => node.focus();
</script>

<label class="field">
  <span>{s.utilities.vin}</span>
  <input class="vin" bind:value={vin} maxlength="17" spellcheck="false" use:focus />
</label>
<p>{s.utilities.crcIs} <output class="crc">{crc}</output></p>
