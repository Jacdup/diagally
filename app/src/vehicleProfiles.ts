import type { reportVin } from "./diagnosticReport";
import catalogue from "./vehicleModels.json" with { type: "json" };

export type Vehicle = { make: string; model: string; name?: string };
export const makes = Object.keys(catalogue);
export function modelsFor(make: string): readonly string[] {
  return Object.hasOwn(catalogue, make) ? catalogue[make as keyof typeof catalogue] : [];
}

function words(text: string) {
  return text.normalize("NFKD").toLowerCase().replace(/\p{M}/gu, "").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
}

export function matches(label: string, search: string) {
  return words(label).replaceAll(" ", "").includes(words(search).replaceAll(" ", ""));
}

export function carLabel(car?: Vehicle) {
  if (!car) return "";
  const model = [car.make, car.model].filter(Boolean).join(" ");
  return car.name && car.name !== model ? [car.name, model].filter(Boolean).join(" · ") : model;
}

type Preferences = Pick<Storage, "getItem" | "setItem" | "removeItem">;
export type VehicleProfile = {
  /** For retaining a temporary choice across screens on this connection only. */
  identity: string;
  key?: string;
  hint?: Vehicle;
  choice?: Vehicle;
  /** A selection made before VIN discovery has not been confirmed for that VIN. */
  unconfirmed?: boolean;
  /** Edits before confirmation stay with this identity on this connection. */
  gauges?: readonly number[];
};

// Offline hints only. A manufacturer prefix alone can't identify a model.
// See the prefix references in docs/vehicle-profiles.md.
const prefixes: [string, string, string][] = [
  ["VF1CB1NDF", "Renault", "Clio"],
  ["VF1CB22DF", "Renault", "Clio"],
  ["UU1HS", "Dacia", "Duster"],
  ["JSAEZC21S", "Suzuki", "Swift"],
  ["VF1", "Renault", ""],
  ["UU1", "Dacia", ""],
  ["JN1", "Nissan", ""],
  ["JSA", "Suzuki", ""],
  ["MA3", "Suzuki", ""],
];

function hintFor(vin: string) {
  const match = prefixes.find(([prefix]) => vin.startsWith(prefix));
  if (match) return { make: match[1], model: match[2] };
}

function savedChoice(storage: Preferences, key: string): Vehicle | undefined {
  try {
    const saved = JSON.parse(storage.getItem(key) ?? "null");
    if (typeof saved?.make === "string" && modelsFor(saved.make).includes(saved.model)) {
      const { make, model, name } = saved;
      return typeof name === "string" && name ? { make, model, name } : { make, model };
    }
  } catch {
    // Corrupt preferences must not prevent a scan.
  }
}

function* carLinks(storage: Storage) {
  for (let i = 0; i < storage.length; i++) {
    const key = storage.key(i);
    if (!key || !/^vehicle:[A-HJ-NPR-Z0-9]{17}$/.test(key)) continue;
    const saved = savedChoice(storage, key);
    if (saved?.name) yield { key, saved };
  }
}

function sameCar(car: Vehicle, saved?: Vehicle) {
  return !!car.name && car.name === saved?.name && car.make === saved.make && car.model === saved.model;
}

/** Without a live VIN, only an unambiguous saved car link can select a history. */
export function linkedVehicleKey(storage: Storage, car?: Vehicle) {
  if (!car?.name) return;
  let match: string | undefined;
  for (const { key, saved } of carLinks(storage)) {
    if (!sameCar(car, saved)) continue;
    if (match) return;
    match = key;
  }
  return match;
}

/** The old shared Demo key and VINs without a unique named link are readable
 * in Settings only. Never assign these records to the current selection. */
export function unlinkedHistories(storage: Storage, keys: string[]) {
  return keys.filter(key => key === "demo" || (/^vehicle:[A-HJ-NPR-Z0-9]{17}$/.test(key)
    && linkedVehicleKey(storage, savedChoice(storage, key)) !== key));
}

/** Keep VIN preferences in sync when a named car is edited offline. Reusing
 * another car's name detaches that name without transferring its VIN or gauges. */
export function updateCarLinks(storage: Storage, car: Required<Vehicle>, previous?: string) {
  for (const { key, saved } of carLinks(storage)) {
    if (saved.name === previous) storage.setItem(key, JSON.stringify(car));
    else if (saved.name === car.name) {
      storage.setItem(key, JSON.stringify({ make: saved.make, model: saved.model }));
    }
  }
}

/** Only a complete, agreed live VIN can look up a returning car. There is
 * deliberately no fallback to an adapter, a saved scan or a project. */
export function identify(
  { value, conflicts }: ReturnType<typeof reportVin>, demo: boolean, storage: Preferences, previous?: VehicleProfile,
): VehicleProfile {
  const identity = demo ? "demo" : conflicts.length
    ? JSON.stringify(conflicts.map(row => row.vin).sort()) : value ?? "";
  const same = previous?.identity === identity ? previous : undefined;
  const pending = previous?.identity === "pending" ? previous.choice : undefined;
  if (!demo && !conflicts.length && value && /^[A-HJ-NPR-Z0-9]{17}$/.test(value) && !/^(.)\1+$/.test(value)) {
    const key = "vehicle:" + value;
    const manual = pending ?? (previous?.identity === "" || same?.unconfirmed ? previous?.choice : undefined);
    let confirmed = same?.unconfirmed ? undefined : same?.choice ?? savedChoice(storage, key);
    // Discovery may finish after the owner opens a different saved car.
    if (manual && (pending || manual.name) && !sameCar(manual, confirmed)) confirmed = undefined;
    const profile: VehicleProfile = {
      identity, key, hint: hintFor(value), choice: confirmed ?? manual, gauges: confirmed ? undefined : same?.gauges,
    };
    if (!confirmed && manual) profile.unconfirmed = true;
    return profile;
  }
  return { identity, choice: same?.choice ?? pending, gauges: same?.gauges };
}

/** Discovery may be the first opportunity to read a VIN. Across generations
 * even identical missing numbers belong to separate connections. */
export async function dashboardProfile(
  previous: VehicleProfile | undefined, last: number | undefined, generation: number,
  demo: boolean, storage: Preferences, read: () => Promise<ReturnType<typeof reportVin> | undefined>,
) {
  if (last === generation && previous) return previous;
  const vin = demo ? undefined : await read();
  return identify(vin ?? { value: null, conflicts: [] }, demo, storage, last === undefined ? previous : undefined);
}

export function confirmProfile(profile: VehicleProfile, choice: Vehicle | undefined, storage: Preferences): VehicleProfile {
  if (choice && !modelsFor(choice.make).includes(choice.model)) throw new RangeError("Invalid vehicle");
  if (profile.key) {
    if (choice) {
      storage.setItem(profile.key, JSON.stringify(choice));
      if (profile.gauges) storage.setItem(profile.key + ":gauges", JSON.stringify(profile.gauges));
    } else if (!profile.unconfirmed) {
      storage.removeItem(profile.key);
      storage.removeItem(profile.key + ":gauges");
    }
  }
  const confirmed = { ...profile, choice, gauges: choice && !profile.key ? profile.gauges : undefined };
  delete confirmed.unconfirmed;
  return confirmed;
}

export function gaugeKey(profile?: VehicleProfile) {
  return profile?.choice && profile.key && !profile.unconfirmed ? profile.key + ":gauges" : undefined;
}

export function chooseGauges(profile: VehicleProfile, gauges: readonly number[], storage: Preferences): VehicleProfile {
  const key = gaugeKey(profile);
  if (!key) return { ...profile, gauges };
  storage.setItem(key, JSON.stringify(gauges));
  return profile;
}

/** Project names may include a generation or trim after the model. Don't
 * pick between variants, or match a model that is just a word prefix. */
export function suggestedProject(vehicle: Vehicle | undefined, projects: [string, string][]) {
  if (!vehicle?.make || !vehicle.model) return;
  const make = words(vehicle.make);
  const model = words(vehicle.model);
  if (!make || !model) return;
  const matches = projects.filter(([, name]) => (words(name) + " ").startsWith(make + " " + model + " "));
  if (matches.length === 1) return matches[0];
}
