<script lang="ts">
  import { locale, s } from "./strings";
  let { compact = false }: { compact?: boolean } = $props();
</script>

<label class:compact class:field={!compact}>
  <span>{s.language}</span>
  <select value={locale.preference.value} onchange={event => locale.select(event.currentTarget.value)}>
    <option value="">{s.systemLanguage}</option>
    {#each locale.options as option (option.tag)}
      <option value={option.tag} lang={option.tag}>{option.name}</option>
    {/each}
  </select>
</label>

<style>
  .compact { display: flex; align-items: center; gap: 0.5rem; font-size: 0.9rem; min-width: 0; }
  .compact select { max-width: 12rem; min-width: 0; }
  @media (max-width: 620px) {
    .compact span { position: absolute; clip-path: inset(50%); }
    .compact select { max-width: 40vw; }
  }
</style>
