<script lang="ts">
  // Mounted once per window so each icon can reference local SVG paint servers.
</script>

<svg width="0" height="0" style="position:absolute" aria-hidden="true">
  <defs>
    <linearGradient id="metal" x2=".45" y2="1">
      <stop stop-color="#627a96"/><stop offset=".18" stop-color="#f8fcff"/>
      <stop offset=".38" stop-color="#b6c8d9"/><stop offset=".6" stop-color="#768ca7"/>
      <stop offset=".84" stop-color="#e2edf5"/><stop offset="1" stop-color="#7089a2"/>
    </linearGradient>
    <linearGradient id="steel" x2=".35" y2="1">
      <stop stop-color="#71869b"/><stop offset=".45" stop-color="#394b62"/><stop offset="1" stop-color="#111c30"/>
    </linearGradient>
    <linearGradient id="glass" x2=".3" y2="1">
      <stop stop-color="#d9fbff"/><stop offset=".32" stop-color="#83d3fa"/>
      <stop offset=".57" stop-color="#3e91d2"/><stop offset="1" stop-color="#134180"/>
    </linearGradient>
    <linearGradient id="blue" x2=".22" y2="1">
      <stop stop-color="#76dfff"/><stop offset=".42" stop-color="#248cea"/><stop offset="1" stop-color="#113ba0"/>
    </linearGradient>
    <linearGradient id="red" x2=".08" y2="1">
      <stop stop-color="#ffb39a"/><stop offset=".22" stop-color="#ff523c"/>
      <stop offset=".55" stop-color="#ec211d"/><stop offset="1" stop-color="#94061f"/>
    </linearGradient>
    <linearGradient id="gold" x2=".25" y2="1">
      <stop stop-color="#fffbb4"/><stop offset=".42" stop-color="#ffd12e"/><stop offset="1" stop-color="#f17a08"/>
    </linearGradient>
    <linearGradient id="green" x2=".25" y2="1">
      <stop stop-color="#c8ff98"/><stop offset=".4" stop-color="#4cce62"/><stop offset="1" stop-color="#057b54"/>
    </linearGradient>
    <linearGradient id="paper" x2=".3" y2="1">
      <stop stop-color="#fff"/><stop offset=".7" stop-color="#e8f5ff"/><stop offset="1" stop-color="#a4bdd7"/>
    </linearGradient>
    <radialGradient id="dial" cx=".45" cy=".64" r=".6">
      <stop stop-color="#455e77"/><stop offset=".7" stop-color="#15273d"/><stop offset="1" stop-color="#07101b"/>
    </radialGradient>
    <linearGradient id="shine" x2="0" y2="1">
      <stop stop-color="white" stop-opacity=".75"/><stop offset="1" stop-color="white" stop-opacity=".04"/>
    </linearGradient>

    <!-- Front fascia, tinted windscreen and inspection lens. -->
    <g id="car">
      <ellipse cx="32" cy="52" rx="30" ry="4" fill="#071427" opacity=".28"/>
      <rect x="6" y="36" width="10" height="18" rx="3" fill="url(#steel)" stroke="#0e1621"/>
      <rect x="48" y="36" width="10" height="18" rx="3" fill="url(#steel)" stroke="#0e1621"/>
      <path d="M12 28 9 23Q0 21 2 26L9 29M52 28 55 23Q64 21 62 26L55 29" fill="url(#red)" stroke="#821428" stroke-width="1.5"/>
      <path d="M6 48Q4 45 5 34L10 27 16 14Q18 9 32 9T48 14L54 27 59 34Q60 45 58 48L48 50H16Z" fill="url(#red)" stroke="#80162c" stroke-width="1.6"/>
      <path d="M14 26 19 15Q32 12 45 15L50 26Q32 24 14 26Z" fill="url(#steel)" stroke="#192337" stroke-width="1.8"/>
      <path d="M19 16Q32 13 44 16L46 20 16 24Z" fill="#b9eaff" opacity=".65"/>
      <path d="M21 15 28 14 20 23 16 24Z" fill="white" opacity=".48"/>
      <path d="M9 30Q32 24 55 30L44 35H20Z" fill="url(#shine)"/>
      <path d="M8 33 20 36 22 40 10 39Q7 38 8 33ZM56 33 44 36 42 40 54 39Q57 38 56 33Z" fill="url(#paper)" stroke="#782032" stroke-width="1.4"/>
      <path d="M9 34 18 36M46 36 55 34" stroke="white" stroke-width="2"/>
      <path d="M20 37H44L40 46H24Z" fill="#152232" stroke="url(#metal)" stroke-width="1.7"/>
      <path d="M25 40H39M26 43H38" stroke="#617386" stroke-width="1.5"/>
      <path d="M8 44H15L18 47H9ZM56 44H49L46 47H55Z" fill="#490d21"/>
      <path d="M17 49H47" stroke="#d5dfec" stroke-width="2"/>
    </g>
    <g id="lens">
      <path d="M47 46 60 59" stroke="#152334" stroke-width="9"/>
      <path d="M50 49 60 59" stroke="#ff9416" stroke-width="6"/>
      <path d="M51 48 60 57" stroke="#ffe3a6" stroke-width="2"/>
      <circle cx="39" cy="38" r="15" fill="url(#metal)" stroke="#162b46" stroke-width="2"/>
      <circle cx="39" cy="38" r="11" fill="url(#glass)" stroke="#3c617d" stroke-width="1.5"/>
      <path d="M31 39Q32 31 40 30" fill="none" stroke="white" stroke-width="3"/>
    </g>
    <g id="icon-diagnostics">
      <use href="#car" transform="translate(-1 -1) scale(.94)"/>
      <use href="#lens"/>
    </g>
    <g id="icon-vehicle"><use href="#car"/></g>

    <!-- Aluminium controller with exposed board, connector and pencil. -->
    <g id="pencil" transform="rotate(40 32 32)">
      <path d="M25 4H39V52L32 63 25 52Z" fill="#ffd7a1" stroke="#5d361b" stroke-width="2"/>
      <path d="M26 14H38V52H26Z" fill="#ffab0a"/>
      <path d="M26 14H30V52H26Z" fill="#ffe779"/>
      <path d="M35 14H38V52H35Z" fill="#d7620a"/>
      <path d="M25 7Q25 3 29 3H35Q39 3 39 7V12H25Z" fill="url(#red)" stroke="#792437" stroke-width="2"/>
      <path d="M25 11H39V17H25Z" fill="url(#metal)" stroke="#465563"/>
      <path d="M28 57H36L32 63Z" fill="#152639"/>
    </g>
    <g id="icon-ecu">
      <g transform="rotate(-10 31 30)">
        <path d="M6 14H53V52H6Z" fill="url(#steel)" stroke="#162537" stroke-width="2"/>
        <rect x="5" y="10" width="49" height="38" rx="4" fill="url(#metal)" stroke="#34485e" stroke-width="2"/>
        <rect x="11" y="16" width="37" height="26" rx="2" fill="#097560" stroke="#1d4453" stroke-width="2"/>
        <path d="M13 22H18L24 28M14 35H20L27 29M34 26 41 19H46M36 32H44L47 35" fill="none" stroke="#75dca2" stroke-width="2"/>
        <path d="M24 19V39M29 19V39M34 19V39M19 24H39M19 29H39M19 34H39" stroke="#ffdf81" stroke-width="2.5"/>
        <rect x="21" y="21" width="16" height="16" rx="2" fill="url(#steel)" stroke="#102033" stroke-width="2"/>
        <circle cx="25" cy="25" r="1.3" fill="white"/>
        <rect x="10" y="44" width="31" height="12" rx="2" fill="#142135" stroke="#607a92" stroke-width="2"/>
        <path d="M15 48V53M20 48V53M25 48V53M30 48V53M35 48V53" stroke="#ffcf67" stroke-width="2.5"/>
      </g>
      <use href="#pencil" transform="translate(23 14) scale(.76)"/>
    </g>
    <g id="icon-editor"><use href="#pencil"/></g>

    <!-- The chrome outer bevel and the recessed dark instrument face. -->
    <g id="bezel">
      <circle cx="32" cy="33" r="30" fill="url(#steel)" stroke="#15253b" stroke-width="1.5"/>
      <circle cx="32" cy="31" r="29" fill="url(#metal)" stroke="#e4f1ff" stroke-width="1.4"/>
      <circle cx="32" cy="31" r="24" fill="url(#dial)" stroke="#455366" stroke-width="2"/>
    </g>
    <g id="icon-dashboards">
      <use href="#bezel"/>
      <path d="M16 44A21 21 0 1 1 51 22" stroke="#6bdeff" stroke-width="2.6" fill="none"/>
      <path d="M50 20Q57 32 48 44" stroke="#ff5027" stroke-width="3.5" fill="none"/>
      <path d="M15 41 19 39M12 32H17M15 22 19 24M22 14 24 18M32 11V16M42 14 40 18M49 22 45 24M52 32H48M49 41 45 39" stroke="#fff" stroke-width="2.4"/>
      <rect x="24" y="43" width="16" height="6" rx="1.5" fill="#071420" stroke="#748c9d"/>
      <path d="M28 45V47M32 45V47M36 45V47" stroke="#82f9ff" stroke-width="2"/>
      <path d="M27 34 46 17 33 39Z" fill="#ff4728" stroke="#a71c09"/>
      <path d="M30 33 45 18" stroke="#ffad62" stroke-width="1.6"/>
      <circle cx="32" cy="33" r="5" fill="url(#metal)" stroke="#0d1d31" stroke-width="1.8"/>
      <path d="M11 29C13 6 40 2 51 21Q27 15 11 29Z" fill="url(#shine)" opacity=".55"/>
    </g>

    <!-- Bound trip log with a trace and a bookmark. -->
    <g id="icon-logs" transform="rotate(-7 32 32)">
      <rect x="9" y="6" width="46" height="53" rx="5" fill="url(#steel)" stroke="#14273e" stroke-width="2"/>
      <rect x="11" y="5" width="43" height="50" rx="4" fill="url(#paper)" stroke="#55718c" stroke-width="1.5"/>
      <rect x="8" y="3" width="46" height="48" rx="4" fill="url(#blue)" stroke="#133574" stroke-width="2"/>
      <path d="M16 5V50" stroke="#0c468c" stroke-width="3"/>
      <path d="M18 5V50" stroke="#9be4ff" stroke-width="1.2"/>
      <path d="M9 10Q11 5 13 5H51L10 22Z" fill="url(#shine)" opacity=".6"/>
      <path d="M39 54H49V63L44 60 39 63Z" fill="url(#red)" stroke="#95142a"/>
      <rect x="21" y="14" width="30" height="26" rx="3" fill="url(#dial)" stroke="#bee8ff" stroke-width="2"/>
      <path d="M24 29H29L33 21 38 34 42 26H48" stroke="#71fb9c" stroke-width="3" fill="none"/>
      <path d="M6 14H12M6 25H12M6 36H12" stroke="url(#metal)" stroke-width="4"/>
    </g>

    <!-- Tools and fault inspections. -->
    <g id="gear">
      <path d="M26 3H38L40 11 46 14 54 10 60 21 53 27V35L60 41 54 52 46 48 40 51 38 60H26L24 51 18 48 10 52 4 41 11 35V27L4 21 10 10 18 14 24 11Z"
        fill="url(#metal)" stroke="#3b526a" stroke-width="3"/>
      <circle cx="32" cy="31" r="15" fill="url(#steel)" stroke="white" stroke-width="2"/>
      <circle cx="32" cy="31" r="10" fill="url(#glass)" stroke="#15366c" stroke-width="2"/>
    </g>
    <g id="icon-settings"><use href="#gear"/></g>
    <g id="icon-systems">
      <use href="#gear" transform="scale(.85)"/>
      <path d="M32 44 42 54 59 31" fill="none" stroke="#04563f" stroke-width="12"/>
      <path d="M32 42 42 52 59 29" fill="none" stroke="url(#green)" stroke-width="8"/>
    </g>
    <g id="icon-obd">
      <path d="M22 39H42V53L37 57H27L22 53Z" fill="url(#steel)" stroke="#152039" stroke-width="2"/>
      <path d="M3 12H61L54 45H10Z" fill="url(#metal)" stroke="#1e344d" stroke-width="3"/>
      <path d="M8 17H56L51 38H13Z" fill="#112137" stroke="#597180" stroke-width="2"/>
      <path d="M15 23H48M18 32H46" stroke="#ffcf66" stroke-width="5" stroke-dasharray="1 7"/>
      <path d="M14 27H50" stroke="#869bae" stroke-width="2"/>
    </g>
    <g id="icon-readiness">
      <rect x="10" y="9" width="44" height="51" rx="5" fill="url(#paper)" stroke="#4a5c76" stroke-width="3"/>
      <rect x="20" y="4" width="24" height="13" rx="4" fill="url(#metal)" stroke="#415774" stroke-width="3"/>
      <path d="M18 36 29 47 48 24" stroke="#046945" stroke-width="10" fill="none"/>
      <path d="M18 34 29 45 48 22" stroke="url(#green)" stroke-width="7" fill="none"/>
    </g>
    <g id="icon-export">
      <path d="M8 35H56L61 44V56H3V44Z" fill="url(#metal)" stroke="#3a5266" stroke-width="3"/>
      <path d="M9 46H55" stroke="#17283d" stroke-width="5"/>
      <path d="M24 4H40V23H53L32 45 11 23H24Z" fill="url(#blue)" stroke="#174488" stroke-width="3"/>
      <path d="M28 9V28H22" stroke="#c6faff" fill="none" stroke-width="3"/>
    </g>
    <g id="icon-tools">
      <path d="M5 11 12 4 23 14 24 20 54 50 50 54 20 24 14 23Z" fill="url(#metal)" stroke="#3b5065" stroke-width="3"/>
      <path d="M35 43 44 34 59 49Q63 54 58 59T49 59Z" fill="url(#red)" stroke="#852539" stroke-width="3"/>
      <path d="M47 4Q30 2 30 22L5 47Q-1 54 6 60 12 64 18 57L42 32Q61 34 60 16L49 23 41 15Z"
        fill="url(#metal)" stroke="#314760" stroke-width="3"/>
      <circle cx="11" cy="53" r="4" fill="#21364e"/>
      <path d="M14 45 32 27" stroke="white" stroke-width="2"/>
    </g>
    <g id="icon-faults">
      <path d="M27 8Q32 0 37 8L60 50Q64 58 55 58H9Q0 58 4 50Z" fill="url(#gold)" stroke="#97510a" stroke-width="3"/>
      <path d="M11 49 31 12" stroke="#fff9ac" stroke-width="3"/>
      <path d="M28 22H36L35 39H29Z" fill="#292335"/>
      <circle cx="32" cy="48" r="4" fill="#292335"/>
    </g>
    <g id="icon-info">
      <circle cx="32" cy="32" r="29" fill="url(#blue)" stroke="#164988" stroke-width="3"/>
      <path d="M8 30Q12 5 36 7 50 10 55 21Z" fill="url(#shine)"/>
      <circle cx="32" cy="18" r="5" fill="white"/>
      <path d="M26 30H33V49M25 49H40" stroke="white" fill="none" stroke-width="6"/>
    </g>

    <!-- Small displays share a brushed frame. -->
    <g id="display-frame">
      <rect x="2" y="8" width="60" height="48" rx="6" fill="url(#metal)" stroke="#3a4e64" stroke-width="2"/>
      <rect x="7" y="13" width="50" height="38" rx="3" fill="url(#dial)"/>
      <path d="M8 16Q8 14 12 14H55L8 33Z" fill="url(#shine)" opacity=".45"/>
    </g>
    <g id="trace">
      <path d="M5 33H17L25 13 36 51 45 25 49 33H59" stroke="currentColor" stroke-width="6" fill="none"/>
    </g>
    <g id="icon-signal"><use href="#trace"/></g>
    <g id="icon-live">
      <use href="#display-frame"/>
      <use href="#trace" transform="translate(7 7) scale(.78)" color="#48ffa2"/>
    </g>
    <g id="icon-command">
      <use href="#display-frame"/>
      <path d="M16 23 26 32 16 41M32 41H46" stroke="#6dffa4" fill="none" stroke-width="5"/>
    </g>
    <g id="icon-digital">
      <use href="#display-frame"/>
      <path d="M16 22H21V42M32 22H46V42H32Z" stroke="#78eeff" fill="none" stroke-width="5"/>
    </g>
    <g id="icon-monitor">
      <path d="M27 39H37L40 54H49V59H15V54H24Z" fill="url(#metal)" stroke="#3a516c" stroke-width="2"/>
      <rect x="3" y="6" width="58" height="40" rx="4" fill="url(#steel)" stroke="#344861" stroke-width="2"/>
      <rect x="8" y="11" width="48" height="29" rx="1" fill="url(#glass)"/>
      <path d="M9 12H48L9 29Z" fill="url(#shine)"/>
    </g>
    <g id="icon-layout">
      <use href="#display-frame"/>
      <rect x="10" y="16" width="44" height="9" fill="url(#blue)"/>
      <rect x="10" y="29" width="14" height="19" fill="url(#paper)"/>
      <rect x="28" y="29" width="26" height="19" fill="url(#glass)"/>
    </g>
    <g id="icon-list">
      <rect x="9" y="5" width="46" height="54" rx="4" fill="url(#paper)" stroke="#425e7a" stroke-width="3"/>
      <path d="M19 18H20M19 32H20M19 46H20" stroke="#127aca" stroke-width="7"/>
      <path d="M30 18H46M30 32H46M30 46H46" stroke="#4b6783" stroke-width="5"/>
    </g>

    <!-- Adapter choices. -->
    <g id="icon-usb" transform="rotate(36 32 32)">
      <path d="M28 47H36V65H28Z" fill="#283748"/>
      <path d="M19 4H45V30H19Z" fill="url(#metal)" stroke="#384e69" stroke-width="3"/>
      <path d="M26 12V17M38 12V17" stroke="#263951" stroke-width="5"/>
      <rect x="14" y="25" width="36" height="26" rx="5" fill="url(#steel)" stroke="#1d3346" stroke-width="3"/>
      <path d="M22 33H42M22 40H42" stroke="#a3c4dd" stroke-width="3"/>
    </g>
    <g id="icon-bluetooth">
      <rect x="10" y="2" width="44" height="60" rx="22" fill="url(#blue)" stroke="#164a9a" stroke-width="2"/>
      <path d="M14 26Q17 6 32 6 45 6 49 18Z" fill="url(#shine)"/>
      <path d="M20 20 43 43 32 53V11L43 21 20 44" stroke="white" stroke-width="5" fill="none"/>
    </g>
    <g id="icon-wifi">
      <path d="M7 22Q32 1 57 22M16 34Q32 20 48 34M25 45Q32 39 39 45" stroke="#114183" stroke-width="10" fill="none"/>
      <path d="M7 20Q32 -1 57 20M16 32Q32 18 48 32M25 43Q32 37 39 43" stroke="url(#glass)" stroke-width="7" fill="none"/>
      <circle cx="32" cy="55" r="6" fill="url(#blue)" stroke="#163665" stroke-width="2"/>
    </g>
    <g id="icon-ethernet">
      <rect x="3" y="8" width="58" height="49" rx="5" fill="url(#metal)" stroke="#40556a" stroke-width="3"/>
      <path d="M10 16H54V41H43V49H21V41H10Z" fill="url(#dial)" stroke="#516172" stroke-width="2"/>
      <path d="M17 19V30M23 19V30M29 19V30M35 19V30M41 19V30M47 19V30" stroke="#ffcc54" stroke-width="3"/>
      <path d="M10 49H15" stroke="#008953" stroke-width="5"/>
      <path d="M49 49H54" stroke="#ffa51d" stroke-width="5"/>
    </g>
    <g id="icon-demo">
      <circle cx="32" cy="32" r="28" fill="url(#green)" stroke="#076746" stroke-width="3"/>
      <path d="M9 30Q17 0 45 11L54 21Z" fill="url(#shine)"/>
      <path d="M25 17 48 32 25 47Z" fill="white" stroke="#e8fff2" stroke-width="2"/>
    </g>
    <g id="icon-auto">
      <use href="#bezel"/>
      <path d="M18 45 30 18H34L46 45M24 36H40" stroke="#8ef6f0" stroke-width="6" fill="none"/>
    </g>
    <g id="icon-fast">
      <path d="M3 10H16L32 32 16 54H3L19 32ZM30 10H43L60 32 43 54H30L46 32Z" fill="url(#blue)" stroke="#114e90" stroke-width="3"/>
    </g>
    <g id="icon-slow">
      <path d="M16 10H32L49 32 32 54H16L32 32Z" fill="url(#glass)" stroke="#27466e" stroke-width="3"/>
    </g>

    <!-- Settings and sensor faces. -->
    <g id="icon-ruler" transform="rotate(-35 32 32)">
      <rect x="2" y="18" width="60" height="28" rx="2" fill="url(#gold)" stroke="#8e520b" stroke-width="3"/>
      <path d="M11 19V33M18 19V26M25 19V33M32 19V26M39 19V33M46 19V26M53 19V33" stroke="#653b12" stroke-width="3"/>
    </g>
    <g id="icon-sun">
      <path d="M32 4V10M32 54V60M4 32H10M54 32H60M12 12 16 16M48 48 52 52M12 52 16 48M48 16 52 12" stroke="#f6990e" stroke-width="6"/>
      <circle cx="32" cy="32" r="16" fill="url(#gold)" stroke="#dc7800" stroke-width="3"/>
    </g>
    <g id="icon-moon">
      <path d="M34 4A28 28 0 1 0 60 41Q44 46 35 34T34 4Z" fill="url(#paper)" stroke="#6677b3" stroke-width="3"/>
      <path d="M48 5 51 15 60 18 51 21 48 31 45 21 36 18 45 15Z" fill="url(#gold)" stroke="#d9820d" stroke-width="1.5"/>
    </g>
    <g id="icon-battery">
      <path d="M10 9H23V20H10ZM41 9H54V20H41Z" fill="url(#metal)" stroke="#344562" stroke-width="2"/>
      <rect x="3" y="17" width="58" height="39" rx="4" fill="url(#steel)" stroke="#758ea8" stroke-width="2"/>
      <path d="M4 18H60V27H4Z" fill="url(#red)"/>
      <path d="M12 40H24M40 40H52M46 34V46" stroke="#fff" stroke-width="4"/>
    </g>
    <g id="icon-temperature">
      <path d="M18 35V12A10 10 0 0 1 38 12V35A15 15 0 1 1 18 35Z" fill="url(#paper)" stroke="#536d83" stroke-width="3"/>
      <path d="M28 20V46" stroke="#eb3426" stroke-width="8"/>
      <circle cx="28" cy="46" r="10" fill="url(#red)"/>
      <path d="M45 10H56M45 20H51M45 30H56" stroke="#a5bdd0" stroke-width="4"/>
    </g>
    <g id="icon-fuel">
      <path d="M36 29Q47 28 47 39V47Q47 55 53 55T59 48V22L50 13" fill="none" stroke="#98b2ca" stroke-width="5"/>
      <rect x="8" y="5" width="34" height="52" rx="5" fill="url(#green)" stroke="#185f43" stroke-width="3"/>
      <rect x="14" y="11" width="22" height="16" rx="2" fill="url(#dial)" stroke="#c6e7ed" stroke-width="2"/>
      <path d="M5 58H45" stroke="#afc7dd" stroke-width="6"/>
    </g>
    <g id="icon-engine">
      <path d="M6 28V45M6 36H15M24 10H43M33 10V19" stroke="#bad0e0" stroke-width="6"/>
      <path d="M14 24H21L26 17H43L48 26H52V32L60 27V49L52 44V53H27L21 47H14Z" fill="url(#gold)" stroke="#9c5508" stroke-width="3"/>
      <path d="M24 29H42M24 36H42" stroke="#945708" stroke-width="3"/>
    </g>
    <g id="icon-air">
      <path d="M6 22H32C53 22 42 -4 29 12M4 33H50C64 33 61 15 52 19M9 44H37C52 44 48 63 34 56"
        stroke="url(#glass)" stroke-width="7" fill="none"/>
    </g>

    <!-- Keep these small actions legible against their parent control. -->
    <g id="icon-back"><path d="M39 46 25 32 39 18" fill="none" stroke="currentColor" stroke-width="5"/></g>
    <g id="icon-close"><path d="M18 18 46 46M18 46 46 18" stroke="currentColor" stroke-width="5"/></g>
  </defs>
</svg>
