import type { reportVin } from "./diagnosticReport";

type Vehicle = { make: string; model: string };
type Preferences = Pick<Storage, "getItem" | "setItem" | "removeItem">;
export type VehicleProfile = {
  /** For retaining a temporary choice across screens on this connection only. */
  identity: string;
  key?: string;
  hint?: Vehicle;
  choice?: Vehicle;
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
    if (typeof saved?.make === "string" && saved.make.trim() && typeof saved.model === "string") {
      return { make: saved.make, model: saved.model };
    }
  } catch {
    // Corrupt preferences must not prevent a scan.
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
  if (!demo && !conflicts.length && value && /^[A-HJ-NPR-Z0-9]{17}$/.test(value) && !/^(.)\1+$/.test(value)) {
    const key = "vehicle:" + value;
    const choice = savedChoice(storage, key);
    return { identity, key, hint: hintFor(value), choice, gauges: choice ? undefined : same?.gauges };
  }
  return { identity, choice: same?.choice, gauges: same?.gauges };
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
  if (profile.key) {
    if (choice) {
      storage.setItem(profile.key, JSON.stringify(choice));
      if (profile.gauges) storage.setItem(profile.key + ":gauges", JSON.stringify(profile.gauges));
    } else {
      storage.removeItem(profile.key);
      storage.removeItem(profile.key + ":gauges");
    }
  }
  return { ...profile, choice, gauges: choice && !profile.key ? profile.gauges : undefined };
}

export function gaugeKey(profile?: VehicleProfile) {
  return profile?.choice && profile.key ? profile.key + ":gauges" : undefined;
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
  const words = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  const make = words(vehicle.make);
  const model = words(vehicle.model);
  if (!make || !model) return;
  const matches = projects.filter(([, name]) => (words(name) + " ").startsWith(make + " " + model + " "));
  if (matches.length === 1) return matches[0];
}
