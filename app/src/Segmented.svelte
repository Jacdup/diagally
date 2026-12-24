<script lang="ts" generics="T extends string">
  import Icon, { type IconName } from "./Icon.svelte";

  /** One choice of a few, all in view. `options` is each value's text. */
  let {
    label,
    options,
    icons,
    value = $bindable(),
    disabled = false,
  }: { label: string; options: Record<T, string>; icons: Record<T, IconName>; value: T; disabled?: boolean } = $props();

  const name = $props.id();
  const choices = $derived(Object.keys(options) as T[]);
</script>

<fieldset class="segmented" role="radiogroup" aria-label={label} {disabled}>
  {#each choices as option (option)}
    <label>
      <input type="radio" {name} value={option} bind:group={value} />
      <Icon name={icons[option]} />{options[option]}
    </label>
  {/each}
</fieldset>
