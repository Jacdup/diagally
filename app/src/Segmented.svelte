<script lang="ts" generics="T extends string">
  /** One choice of a few, all in view. `options` is each value's text. */
  let {
    label,
    options,
    value = $bindable(),
    disabled = false,
  }: { label: string; options: Record<T, string>; value: T; disabled?: boolean } = $props();

  const name = $props.id();
</script>

<fieldset class="segmented" role="radiogroup" aria-label={label} {disabled}>
  {#each Object.entries<string>(options) as [option, text] (option)}
    <label><input type="radio" {name} value={option} bind:group={value} />{text}</label>
  {/each}
</fieldset>
