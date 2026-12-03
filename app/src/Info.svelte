<script lang="ts">
  import type { EcuView } from "./api";
  import { explain } from "./glossary";
  import { matchText, s } from "./strings";

  let { ecu }: { ecu: EcuView } = $props();

  const rows = $derived([
    [s.info.name, ecu.card.name],
    [s.info.group, ecu.card.group],
    [s.info.meaning, explain(`${ecu.card.group} ${ecu.card.name}`)],
    [s.info.address, ecu.card.address],
    [s.info.protocol, ecu.protocol],
    [s.info.match, matchText(ecu.card)],
    [s.info.diagnosticVersion, ecu.card.ident.diagnostic_version],
    [s.info.supplier, ecu.card.ident.supplier_code.trim()],
    [s.info.software, ecu.card.ident.soft_version.trim()],
    [s.info.version, ecu.card.ident.version.trim()],
  ].filter(([label, value]) => label !== s.info.meaning || value));
</script>

<dl class="list info">
  {#each rows as [label, value] (label)}
    <dt>{label}</dt>
    <dd>{value}</dd>
  {/each}
</dl>
