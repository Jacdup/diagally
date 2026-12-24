<script lang="ts">
  // Mounted once per window so each icon can reference local SVG paint servers.
</script>

<svg width="0" height="0" style="position:absolute" aria-hidden="true">
  <defs>
    <!-- Satin metal, painted panels and recessed displays. -->
    <linearGradient id="alloy" x2=".15" y2="1">
      <stop stop-color="#e2e9ef"/><stop offset=".46" stop-color="#a5b3c1"/><stop offset="1" stop-color="#68798c"/>
    </linearGradient>
    <linearGradient id="graphite" x2="0" y2="1">
      <stop stop-color="#546577"/><stop offset="1" stop-color="#263340"/>
    </linearGradient>
    <linearGradient id="enamel" x2="0" y2="1">
      <stop stop-color="#77abcc"/><stop offset=".44" stop-color="#497fa9"/><stop offset="1" stop-color="#25496a"/>
    </linearGradient>
    <linearGradient id="display" x2=".2" y2="1">
      <stop stop-color="#304251"/><stop offset="1" stop-color="#101c27"/>
    </linearGradient>

    <!-- Vehicle with a low bonnet and daytime running lights. -->
    <g id="vehicle-body">
      <path d="M7 39H16V53H7ZM48 39H57V53H48Z" fill="#202b36"/>
      <path d="M12 27 5 24H2V28L10 30M52 27 59 24H62V28L54 30" fill="url(#graphite)"/>
      <path d="M5 46V35L10 28 16 15Q17 13 21 13H43Q47 13 48 15L54 28 59 35V46L53 49H11Z"
        fill="url(#enamel)" stroke="var(--icon-edge)" stroke-width="1.6"/>
      <path d="M14 27 19 16H45L50 27Z" fill="url(#display)" stroke="#1d2e40" stroke-width="1.4"/>
      <path d="M20 17H36L16 25Z" fill="#728797" opacity=".6"/>
      <path d="M11 29H53L41 34H23Z" fill="#85b1cf"/>
      <path d="M7 33 19 35 22 39 10 38ZM57 33 45 35 42 39 54 38Z" fill="#182939"/>
      <path d="M9 35 18 36 20 38M55 35 46 36 44 38" stroke="#effaff" stroke-width="2" fill="none"/>
      <path d="M23 36H41L38 45H26Z" fill="#101d2b" stroke="#97adbb" stroke-width="1.4"/>
      <path d="M27 39H37M28 42H36" stroke="#536373" stroke-width="1.3"/>
      <path d="M9 42H17L20 46H10ZM55 42H47L44 46H54Z" fill="#152838"/>
      <path d="M14 48H50" stroke="#8295a7" stroke-width="1.6"/>
    </g>
    <g id="icon-vehicle"><use href="#vehicle-body"/></g>
    <g id="icon-diagnostics">
      <use href="#vehicle-body" transform="translate(3.2 2.5) scale(.9)"/>
      <path d="M4 19V8H15M49 8H60V19M4 45V56H15M49 56H60V45" fill="none" stroke="var(--icon-blue)" stroke-width="3.5" stroke-linecap="square"/>
    </g>

    <!-- Control unit in a machined housing, with two rows of contacts. -->
    <g id="controller">
      <rect x="5" y="7" width="54" height="47" rx="4" fill="url(#alloy)" stroke="var(--icon-edge)" stroke-width="2"/>
      <rect x="10" y="12" width="44" height="35" rx="1.5" fill="#245554" stroke="#273f46" stroke-width="2"/>
      <path d="M12 17H17L22 22M12 23H15L20 28M12 39H18L23 34M52 18H46L42 22M52 24H48L42 30M51 39H47L42 34"
        stroke="#79ac9d" stroke-width="1.6" fill="none"/>
      <path d="M26 16V40M32 16V40M38 16V40M19 22H45M19 28H45M19 34H45" stroke="#bdc8c4" stroke-width="2.4"/>
      <rect x="22" y="19" width="20" height="18" rx="1" fill="url(#graphite)" stroke="#10222b" stroke-width="2"/>
      <circle cx="26" cy="23" r="1.5" fill="#b9c6d4"/>
      <path d="M10 45H30V58H10ZM34 45H54V58H34Z" fill="#192733" stroke="#778899" stroke-width="1.6"/>
      <path d="M15 50V54M20 50V54M25 50V54M39 50V54M44 50V54M49 50V54" stroke="#d6b77a" stroke-width="2.5"/>
    </g>
    <g id="icon-ecu"><use href="#controller"/></g>

    <g id="icon-dashboards">
      <circle cx="32" cy="32" r="29" fill="url(#alloy)" stroke="var(--icon-edge)" stroke-width="2"/>
      <circle cx="32" cy="32" r="25" fill="url(#display)" stroke="#24313f" stroke-width="2"/>
      <path d="M15 46A22 22 0 1 1 48 17" fill="none" stroke="#8fa9bc" stroke-width="1.5"/>
      <path d="M50 19A22 22 0 0 1 49 46" stroke="#da6551" stroke-width="3" fill="none"/>
      <path d="M15 45 19 42M10 34H15M12 23 17 25M20 14 23 19M32 10V15M44 14 41 19M52 23 47 25M54 34H49M49 45 45 42"
        stroke="#e4edf4" stroke-width="2.4" stroke-linecap="butt"/>
      <path d="M17 20 19 22M26 12 27 15M38 12 37 15M13 29 15 29M12 39 15 38" stroke="#9fb2be" stroke-width="1.4"/>
      <path d="M26 37 46 17 33 39Z" fill="#ed674a"/>
      <circle cx="32" cy="33" r="4" fill="url(#alloy)" stroke="#152533" stroke-width="1.5"/>
      <rect x="25" y="44" width="14" height="4" rx="1" fill="#799aa9"/>
    </g>

    <g id="instrument">
      <rect x="3" y="8" width="58" height="48" rx="4" fill="url(#graphite)" stroke="var(--icon-edge)" stroke-width="2"/>
      <rect x="7" y="12" width="50" height="40" rx="1.5" fill="url(#display)" stroke="#758799" stroke-width="1.4"/>
    </g>
    <g id="icon-logs">
      <use href="#instrument"/>
      <path d="M18 15V43M32 15V43M46 15V43M10 22H54M10 33H54" stroke="#475e6e" stroke-width="1.2"/>
      <path d="M10 36 18 30 24 32 33 20 40 29 47 24 54 26" fill="none" stroke="#63c7c4" stroke-width="3"/>
      <path d="M11 45H23M28 45H39M44 45H53" stroke="#a2bbca" stroke-width="3" stroke-linecap="butt"/>
    </g>

    <!-- Diagnostics and service tabs. -->
    <g id="icon-settings">
      <path d="M6 14H58M6 32H58M6 50H58" stroke="var(--icon-ink)" stroke-width="4"/>
      <path d="M17 7H25V21H17ZM39 25H47V39H39ZM23 43H31V57H23Z" fill="var(--icon-blue)" stroke="var(--surface)" stroke-width="2"/>
    </g>
    <g id="icon-obd">
      <path d="M21 42H43V55H21Z" fill="var(--icon-ink)"/>
      <path d="M3 11H61L55 45H9Z" fill="url(#graphite)" stroke="var(--icon-edge)" stroke-width="2"/>
      <path d="M9 17H55L51 39H13Z" fill="#142431" stroke="#99adbe" stroke-width="2"/>
      <path d="M15 24H50M17 33H49" stroke="#d3b57b" stroke-width="4" stroke-dasharray="1 7"/>
    </g>
    <g id="icon-readiness">
      <rect x="11" y="10" width="42" height="48" rx="4" fill="var(--icon-panel)" stroke="var(--icon-ink)" stroke-width="4"/>
      <path d="M21 4H43V16H21Z" fill="var(--icon-ink)"/>
      <path d="M21 35 29 43 44 26" fill="none" stroke="var(--good)" stroke-width="5.5"/>
    </g>
    <g id="icon-systems">
      <path d="M32 22V32M14 42V32H50V42" stroke="var(--icon-ink)" stroke-width="4" fill="none"/>
      <rect x="20" y="4" width="24" height="18" rx="2" fill="var(--icon-blue)"/>
      <path d="M4 41H24V58H4ZM40 41H60V58H40Z" fill="var(--icon-ink)"/>
    </g>
    <g id="icon-export" fill="none" stroke-width="5">
      <path d="M7 38V55H57V38" stroke="var(--icon-ink)"/>
      <path d="M32 6V41M18 27 32 41 46 27" stroke="var(--icon-blue)"/>
    </g>
    <g id="icon-tools">
      <path d="M57 20 45 31 33 19 44 7Q28 4 24 18L24 29 7 46Q0 53 8 59 14 63 20 57L38 39Q57 41 57 20Z"
        fill="url(#alloy)" stroke="var(--icon-ink)" stroke-width="3"/>
      <path d="M15 50 30 35" stroke="#42566a" stroke-width="5"/>
    </g>
    <g id="icon-editor">
      <path d="M9 6H42L52 16V57H9Z" fill="var(--icon-panel)" stroke="var(--icon-ink)" stroke-width="4"/>
      <path d="M18 20H36M18 30H29" stroke="var(--icon-ink)" stroke-width="4"/>
      <path d="M25 52 28 42 53 17 61 25 36 50Z" fill="var(--icon-blue)" stroke="var(--surface)" stroke-width="2"/>
    </g>
    <g id="icon-faults">
      <path d="M32 5 61 56H3Z" fill="#d69b3d" stroke="#956727" stroke-width="2.5"/>
      <path d="M32 23V36M32 46V47" stroke="#263441" stroke-width="5.5"/>
    </g>
    <g id="icon-info">
      <circle cx="32" cy="32" r="26" fill="var(--icon-blue)"/>
      <path d="M32 29V46M32 17V18" stroke="var(--surface)" stroke-width="6"/>
    </g>

    <!-- Compact displays and view selectors. -->
    <g id="icon-live">
      <use href="#instrument"/>
      <path d="M11 33H19L25 21 34 43 41 28 46 33H53" stroke="#67cfbf" stroke-width="4" fill="none"/>
    </g>
    <g id="icon-command">
      <use href="#instrument"/>
      <path d="M15 23 25 32 15 41M32 41H47" stroke="#a5d6d0" fill="none" stroke-width="4.5"/>
    </g>
    <g id="icon-digital">
      <use href="#instrument"/>
      <path d="M16 22H21V42M32 22H46V42H32Z" stroke="#b8dbe9" fill="none" stroke-width="4"/>
    </g>
    <g id="icon-monitor">
      <rect x="4" y="7" width="56" height="39" rx="3" fill="url(#graphite)" stroke="var(--icon-ink)" stroke-width="2"/>
      <rect x="9" y="12" width="46" height="29" fill="url(#enamel)"/>
      <path d="M32 47V56M19 56H45" stroke="var(--icon-ink)" stroke-width="4"/>
    </g>
    <g id="icon-layout">
      <rect x="6" y="7" width="52" height="50" rx="3" fill="var(--icon-panel)" stroke="var(--icon-ink)" stroke-width="4"/>
      <path d="M6 23H58M24 23V57" stroke="var(--icon-ink)" stroke-width="4"/>
      <path d="M9 10H55V20H9Z" fill="var(--icon-blue)"/>
    </g>
    <g id="icon-list">
      <path d="M9 14H12M9 32H12M9 50H12" stroke="var(--icon-blue)" stroke-width="7"/>
      <path d="M24 14H55M24 32H55M24 50H55" stroke="var(--icon-ink)" stroke-width="5"/>
    </g>

    <!-- Interfaces and connection speed. -->
    <g id="icon-usb">
      <path d="M32 44V60" stroke="var(--icon-ink)" stroke-width="8"/>
      <path d="M18 4H46V29H18Z" fill="url(#alloy)" stroke="var(--icon-edge)" stroke-width="2"/>
      <path d="M26 12V16M38 12V16" stroke="#2b3947" stroke-width="5" stroke-linecap="square"/>
      <rect x="13" y="24" width="38" height="26" rx="4" fill="url(#graphite)" stroke="var(--icon-edge)" stroke-width="2"/>
      <path d="M23 33H41M23 40H41" stroke="#adc3d4" stroke-width="3"/>
    </g>
    <g id="icon-bluetooth">
      <path d="M15 15 48 45 32 59V5L48 19 15 49" stroke="var(--icon-blue)" stroke-width="5" fill="none"/>
    </g>
    <g id="icon-wifi">
      <path d="M5 22Q32 0 59 22M14 33Q32 18 50 33M23 44Q32 36 41 44" stroke="var(--icon-blue)" stroke-width="5" fill="none"/>
      <circle cx="32" cy="54" r="4.5" fill="var(--icon-ink)"/>
    </g>
    <g id="icon-ethernet">
      <rect x="4" y="8" width="56" height="48" rx="3" fill="url(#alloy)" stroke="var(--icon-edge)" stroke-width="2.5"/>
      <path d="M10 15H54V40H43V48H21V40H10Z" fill="url(#display)"/>
      <path d="M17 17V27M23 17V27M29 17V27M35 17V27M41 17V27M47 17V27" stroke="#d6b780" stroke-width="3"/>
      <path d="M10 48H15" stroke="#286a5e" stroke-width="4"/>
    </g>
    <g id="icon-demo">
      <circle cx="32" cy="32" r="26" fill="var(--icon-panel)" stroke="var(--icon-ink)" stroke-width="4"/>
      <path d="M25 18 47 32 25 46Z" fill="var(--teal)"/>
    </g>
    <g id="icon-auto" fill="none" stroke-width="5">
      <path d="M8 31A24 24 0 0 1 51 17L55 23M55 10V23H42" stroke="var(--icon-blue)"/>
      <path d="M56 33A24 24 0 0 1 13 47L9 41M9 54V41H22" stroke="var(--icon-ink)"/>
    </g>
    <g id="icon-fast">
      <path d="M9 14 27 32 9 50M35 14 53 32 35 50" fill="none" stroke="var(--icon-blue)" stroke-width="6"/>
    </g>
    <g id="icon-slow">
      <path d="M22 14 40 32 22 50" fill="none" stroke="var(--icon-ink)" stroke-width="6"/>
    </g>

    <!-- Preferences. -->
    <g id="icon-ruler" transform="rotate(-35 32 32)">
      <rect x="2" y="20" width="60" height="24" rx="2" fill="url(#alloy)" stroke="var(--icon-edge)" stroke-width="2.5"/>
      <path d="M11 21V33M18 21V27M25 21V33M32 21V27M39 21V33M46 21V27M53 21V33" stroke="#253645" stroke-width="3"/>
    </g>
    <g id="icon-sun">
      <path d="M32 4V10M32 54V60M4 32H10M54 32H60M12 12 16 16M48 48 52 52M12 52 16 48M48 16 52 12" stroke="var(--icon-ink)" stroke-width="4.5"/>
      <circle cx="32" cy="32" r="14" fill="#cf9338"/>
    </g>
    <g id="icon-moon">
      <path d="M34 6A26 26 0 1 0 58 40A24 24 0 0 1 34 6Z" fill="var(--icon-blue)"/>
    </g>

    <!-- Instrument captions inherit the colour of the corresponding gauge. -->
    <g id="icon-signal">
      <path d="M5 33H17L25 13 36 51 45 25 49 33H59" stroke="currentColor" stroke-width="5" fill="none"/>
    </g>
    <g id="icon-battery">
      <path d="M10 9H23V20H10ZM41 9H54V20H41Z" fill="#a0b4c5"/>
      <rect x="4" y="18" width="56" height="36" rx="3" fill="url(#graphite)" stroke="#9fb2c1" stroke-width="2"/>
      <path d="M12 36H24M40 36H52M46 30V42" stroke="currentColor" stroke-width="4"/>
    </g>
    <g id="icon-temperature">
      <path d="M18 35V12A10 10 0 0 1 38 12V35A15 15 0 1 1 18 35Z" fill="none" stroke="#afc0ce" stroke-width="3.5"/>
      <path d="M28 20V46" stroke="currentColor" stroke-width="6"/>
      <circle cx="28" cy="46" r="9" fill="currentColor"/>
      <path d="M45 10H56M45 20H51M45 30H56" stroke="#a5bdd0" stroke-width="3"/>
    </g>
    <g id="icon-fuel">
      <path d="M36 29Q47 28 47 39V47Q47 55 53 55T59 48V22L50 13" fill="none" stroke="#98b2ca" stroke-width="4"/>
      <rect x="8" y="5" width="32" height="51" rx="3" fill="url(#graphite)" stroke="#a5bdcb" stroke-width="3"/>
      <rect x="14" y="12" width="20" height="14" rx="1" fill="currentColor"/>
      <path d="M5 57H44" stroke="#afc7dd" stroke-width="5"/>
    </g>
    <g id="icon-engine">
      <path d="M6 28V45M6 36H15M24 10H43M33 10V19" stroke="#bad0e0" stroke-width="5"/>
      <path d="M14 24H21L26 17H43L48 26H52V32L60 27V49L52 44V53H27L21 47H14Z"
        fill="url(#graphite)" stroke="currentColor" stroke-width="4"/>
      <path d="M25 29H41M25 37H41" stroke="#b4c7d5" stroke-width="3"/>
    </g>
    <g id="icon-air">
      <path d="M6 22H32C53 22 42 -4 29 12M4 33H50C64 33 61 15 52 19M9 44H37C52 44 48 63 34 56"
        stroke="currentColor" stroke-width="5" fill="none"/>
    </g>

    <g id="icon-back"><path d="M39 46 25 32 39 18" fill="none" stroke="currentColor" stroke-width="5"/></g>
    <g id="icon-close"><path d="M18 18 46 46M18 46 46 18" stroke="currentColor" stroke-width="5"/></g>
  </defs>
</svg>
