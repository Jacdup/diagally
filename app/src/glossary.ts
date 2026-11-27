/**
 * Plain-English meanings for the abbreviations and French terms in ECU, function
 * and screen names, shown wherever those names appear.
 *
 * To add a meaning, add a line. A key in capitals (and digits or symbols)
 * matches only in capitals, as a whole word: "BCM" explains "BCM95_SW10" but not
 * "Abcm". Any other key matches whatever the case and accents: "Écriture"
 * explains "ECRITURE" and "ecriture". Keys may hold spaces, and a longer key
 * wins over the shorter ones inside it.
 *
 * Sources: ddt4all's ECU name list (projects.json), OBD and UNECE regulations,
 * and Renault workshop manuals. Leave out a meaning that isn't certain: no
 * caption beats a wrong one.
 */
export const glossary: Record<string, string> = {
  // ECUs
  "4WD": "Four-wheel drive",
  "4WS": "Four-wheel steering",
  AAM: "Additional adaptation module",
  AAU: "Audio amplifier unit",
  ABS: "Anti-lock braking system",
  ACC: "Adaptive cruise control",
  ADAS: "Advanced driver assistance systems",
  ADB: "Adaptive driving beam",
  ADP: "Automatic driving position",
  AFS: "Adaptive front lighting",
  ANC: "Active noise control",
  APB: "Automatic parking brake",
  AT: "Automatic transmission",
  ATCU: "Automatic transmission control unit",
  AVM: "Around view monitor",
  BCB: "Battery charger block",
  BCM: "Body control module",
  BMS: "Battery management system",
  BSW: "Blind spot warning",
  BVA: "Automatic gearbox",
  CDM: "Central display module",
  CEPS: "Column electric power steering",
  CGW: "Central gateway",
  CVT: "Continuously variable transmission",
  DCDC: "DC-DC converter",
  DCM: "Data communication module",
  DDCM: "Driver door control module",
  DMC: "Driver monitoring camera",
  ECM: "Engine control module",
  EMS: "Engine management system",
  EPB: "Electric parking brake",
  EPBi: "Integrated electric parking brake",
  EPS: "Electric power steering",
  ESC: "Electronic stability control",
  ESP: "Electronic stability programme",
  EVC: "Electric vehicle controller",
  FCAM: "Front camera",
  FRRAD: "Front radar",
  GBA: "Gearbox actuator",
  GW: "Gateway",
  HFCK: "Hands-free car kit",
  HFM: "Hands-free module",
  HLS: "High beam lighting system",
  HMD: "Head-up display",
  HU: "Head unit",
  HUD: "Head-up display",
  HVAC: "Heating, ventilation and air conditioning",
  IBS: "Intelligent battery sensor",
  IKEY: "Intelligent key",
  IMMO: "Immobiliser",
  INV: "Inverter",
  IPA: "Intelligent parking assist",
  IVI: "In-vehicle infotainment",
  LBC: "Lithium battery controller",
  LDCM: "Left door control module",
  LDW: "Lane departure warning",
  LKS: "Lane keeping system",
  MIU: "Multimedia interface unit",
  OBC: "On-board charger",
  ODS: "Occupant detection system",
  PBD: "Power back door",
  PDCM: "Passenger door control module",
  PEB: "Power electronics box",
  PTC: "Positive temperature coefficient heater",
  RDCM: "Right door control module",
  SCCM: "Steering column control module",
  SCU: "Shift-by-wire control unit",
  "S-GW": "Security gateway",
  SOW: "Side obstacle warning",
  SRS: "Supplemental restraint system (airbags)",
  SSG: "Separated starter generator",
  TCM: "Transmission control module",
  TDB: "Instrument cluster",
  TPMS: "Tyre pressure monitoring system",
  UCH: "Body control module",
  UDM: "Urea dosing module",
  UPC: "Fuse and relay box",
  USM: "Underhood switching module",
  VCM: "Vehicle control module",
  VDC: "Vehicle dynamics control",
  VSP: "Vehicle sound for pedestrians",
  WCGS: "Wireless phone charger",
  eCALL: "Emergency call",

  // Systems and functions
  AEBS: "Advanced emergency braking system",
  COP: "Conformity of production",
  DID: "Data identifier",
  DPF: "Diesel particulate filter",
  DTC: "Diagnostic trouble code",
  EDR: "Event data recorder",
  EGR: "Exhaust gas recirculation",
  EOL: "End of line (factory)",
  EV: "Electric vehicle",
  FAP: "Diesel particulate filter",
  FOTA: "Firmware update over the air",
  GPF: "Gasoline particulate filter",
  HEV: "Hybrid electric vehicle",
  HMI: "Human-machine interface",
  HV: "High voltage",
  "I/O": "Inputs and outputs",
  IO: "Inputs and outputs",
  IUPR: "In-use monitor performance ratio",
  MMI: "Human-machine interface",
  NOX: "Nitrogen oxides",
  OBD: "On-board diagnostics",
  PHEV: "Plug-in hybrid electric vehicle",
  RKE: "Remote keyless entry",
  SCR: "Selective catalytic reduction",
  TSR: "Traffic sign recognition",
  VIN: "Vehicle identification number",

  // French terms in older definitions
  "Aide au parking": "Parking aid",
  Amont: "Upstream",
  Apprentissage: "Learned values",
  Apprentissages: "Learned values",
  Aval: "Downstream",
  "Boîte de vitesses": "Gearbox",
  Boîte: "Gearbox",
  Chaudière: "Auxiliary heater",
  Climatisation: "Air conditioning",
  Commande: "Command",
  Contrôlographe: "Tachograph",
  "Direction assistée": "Power steering",
  "Données fournisseur": "Supplier data",
  Écriture: "Write",
  "Embrayage piloté": "Automated clutch",
  "Frein de parking électrique": "Electric parking brake",
  "Lampes à décharge": "Xenon headlights",
  Lecture: "Read",
  Logiciel: "Software",
  "Mémo siège": "Seat memory",
  Moteur: "Engine",
  Onduleur: "Inverter",
  Paramétrage: "Settings",
  "Pilotage capote": "Convertible roof control",
  "Pression pneus": "Tyre pressure",
  "Régulateur de vitesse": "Cruise control",
  Réinit: "Reset",
  Réinitialisation: "Reset",
  Réécriture: "Rewrite",
  Sonde: "Sensor",
  "Suspension pilotée": "Controlled suspension",
  "Synthèse de la parole": "Speech synthesis",
  "Tableau de bord": "Instrument cluster",
  Trame: "Frame",
  Transpondeur: "Immobiliser",
  "Valeurs mesurées": "Measured values",
  Verrou: "Lock",
};

const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "");
const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** One pattern for keys in capitals, matched as written; one for the rest. */
function pattern(keys: string[], flags: string) {
  // Longest first, so "Boîte de vitesses" wins over "Boîte".
  const alternatives = keys.sort((a, b) => b.length - a.length).map((key) => escape(plain(key)));
  // Whole words: no letter either side. Digits may follow, as in "BCM95".
  return new RegExp(`(?<!\\p{L})(?:${alternatives.join("|")})(?!\\p{L})`, flags);
}

const capitals = Object.keys(glossary).filter((key) => key === key.toUpperCase());
const others = Object.keys(glossary).filter((key) => key !== key.toUpperCase());
const meaningOf = new Map<string, string>(
  others.map((key) => [plain(key).toLowerCase(), glossary[key]] as const),
);
const patterns = [pattern(capitals, "gu"), pattern(others, "giu")];

/** The meanings of the terms in `name`, in order, without repeats. */
export function meanings(name: string): string[] {
  const text = plain(name);
  const found = patterns
    .flatMap((p) => [...text.matchAll(p)])
    .sort((a, b) => a.index - b.index || b[0].length - a[0].length);
  const result: string[] = [];
  let end = 0;
  for (const match of found) {
    if (match.index < end) continue;
    end = match.index + match[0].length;
    const meaning = glossary[match[0]] ?? meaningOf.get(match[0].toLowerCase());
    // A name that already says it in full needs no caption.
    if (meaning && !result.includes(meaning) && !says(text, meaning)) result.push(meaning);
  }
  return result;
}

const says = (text: string, words: string) =>
  new RegExp(`(?<!\\p{L})${escape(words)}(?!\\p{L})`, "iu").test(text);

/**
 * A readable caption for `name`, or "" when the glossary has nothing to add.
 * Meanings in `known`, say the ECU's when captioning its screens, are left out.
 */
export function explain(name: string, known: string[] = []): string {
  return meanings(name)
    .filter((meaning) => !known.includes(meaning))
    .join(" · ");
}
