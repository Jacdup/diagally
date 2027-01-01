import test from "node:test";
import assert from "node:assert/strict";
import { reportVin } from "./diagnosticReport.ts";
import { makes, modelsFor, matches, carLabel, identify, confirmProfile, linkedVehicleKey, unlinkedHistories, updateCarLinks, suggestedProject, gaugeKey, chooseGauges, dashboardProfile } from "./vehicleProfiles.ts";
import { suggestedReadings, savedGauges } from "./dashboards.ts";

const first = "UU1HSTEST00000001";
const second = "UU1HSTEST00000002";
const live = (vin: string | null, gateway_vin: string | null = null) =>
  reportVin({ obd: [{ ecu: "a", vin }], uds: [], gateway_vin });
const storage = () => {
  const entries = new Map<string, string>();
  return {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => entries.set(key, value),
    removeItem: (key: string) => entries.delete(key),
    get length() { return entries.size; },
    key: (index: number) => [...entries.keys()][index] ?? null,
    entries,
  };
};

test("a suggestion never becomes a selection until confirmed, and a correction wins on return", () => {
  const saved = storage();
  const car = identify(live(first, first), false, saved);
  assert.deepEqual(car.hint, { make: "Dacia", model: "Duster" });
  assert.equal(car.choice, undefined);
  assert.equal(gaugeKey(car), undefined);
  assert.equal(saved.entries.size, 0);
  const chosen = confirmProfile(car, car.hint, saved);
  assert.deepEqual(identify(live(first), false, saved).choice, car.hint);
  const correction = { make: "Renault", model: "Duster" };
  confirmProfile(chosen, correction, saved);
  const returning = identify(live(null, first), false, saved);
  assert.deepEqual(returning.choice, correction);
  assert.equal(gaugeKey(chosen), gaugeKey(returning));
  confirmProfile(returning, undefined, saved);
  assert.equal(identify(live(first), false, saved).choice, undefined);
});

test("two cars on one adapter never inherit each other's profile or dashboard", () => {
  const saved = storage();
  const car = confirmProfile(identify(live(first), false, saved), { make: "Suzuki", model: "Swift" }, saved);
  const other = identify(live(second), false, saved, car);
  assert.equal(other.choice, undefined);
  const chosen = confirmProfile(other, { make: "Renault", model: "Clio" }, saved);
  assert.notEqual(gaugeKey(car), gaugeKey(chosen));
  assert.deepEqual(identify(live(first), false, saved, chosen).choice, car.choice);
});

test("first dashboard discovery replaces a temporary choice and rediscovery checks the new car", async () => {
  const saved = storage();
  const car = confirmProfile(identify(live(first), false, saved), { make: "Suzuki", model: "Swift" }, saved);
  const other = confirmProfile(identify(live(second), false, saved), { make: "Renault", model: "Clio" }, saved);
  const manual = confirmProfile(identify(live(null), false, saved), { make: "Nissan", model: "Magnite" }, saved);
  const discover = (previous, last, generation, read) =>
    dashboardProfile(previous, last, generation, false, saved, read);
  assert.deepEqual(await discover(manual, undefined, 1, async () => live(null)), manual);
  const found = await discover(manual, undefined, 1, async () => live(first));
  assert.deepEqual(found, car);
  assert.equal(await discover(found, 1, 1, () => assert.fail("repeated lookup")), found);
  assert.deepEqual(await discover(found, 1, 2, async () => live(second)), other);
  assert.equal((await discover(found, 1, 2, async () => undefined)).choice, undefined);
  assert.equal((await discover(manual, 1, 2, async () => live(null))).choice, undefined);
});

test("two temporary connections and Demo keep gauge edits in memory and leave defaults intact", () => {
  const saved = storage();
  saved.setItem("gauges", "[12]");
  const selection = profile => profile.gauges ?? savedGauges(saved.getItem(gaugeKey(profile) ?? "gauges"));
  for (const [demo, reading, id] of [
    [false, live(null), 5], [false, live(null), 7], [false, live(first, second), 8], [true, live(first), 9],
  ]) {
    const temporary = identify(reading, demo, saved);
    assert.deepEqual(selection(temporary), [12]);
    const changed = chooseGauges(temporary, [id], saved);
    assert.deepEqual(selection(identify(reading, demo, saved, changed)), [id]);
    assert.deepEqual(selection(identify(reading, !demo, saved, changed)), [12]);
  }
  assert.deepEqual([...saved.entries], [["gauges", "[12]"]]);
  const unconfirmed = chooseGauges(identify(live(first), false, saved), [17], saved);
  assert.deepEqual(selection(identify(live(first), false, saved)), [12]);
  const car = confirmProfile(unconfirmed, unconfirmed.hint, saved);
  assert.deepEqual(selection(identify(live(first), false, saved)), [17]);
  chooseGauges(car, [66], saved);
  assert.deepEqual(selection(identify(live(first), false, saved)), [66]);
  assert.deepEqual(selection(identify(live(second), false, saved)), [12]);
  assert.equal(saved.getItem("gauges"), "[12]");
});

test("missing, placeholder, conflicting and Demo identities never access a saved choice", () => {
  const saved = storage();
  const car = confirmProfile(identify(live(first), false, saved), { make: "Suzuki", model: "Swift" }, saved);
  for (const reading of [live(null), live("VF1"), live("00000000000000000"), live(first, second), live(first)]) {
    const demo = reading.value === first;
    const uncertain = identify(reading, demo, saved, car);
    assert.equal(uncertain.choice, undefined);
    assert.equal(uncertain.hint, undefined);
    const manual = confirmProfile(uncertain, { make: "Renault", model: "Clio" }, saved);
    assert.deepEqual(identify(reading, demo, saved, manual).choice, manual.choice);
    assert.equal(identify(reading, demo, saved).choice, undefined);
    if (reading.value || reading.conflicts.length) {
      assert.equal(identify(live(null), false, saved, manual).choice, undefined);
    }
  }
  assert.equal(saved.entries.size, 1);
  assert.deepEqual(identify(live(first), false, saved).choice, car.choice);
});

test("a make alone does not imply a model and invalid saved data is ignored", () => {
  const saved = storage();
  const reading = live("VF1TEST0000000001");
  const car = identify(reading, false, saved);
  assert.deepEqual(car.hint, { make: "Renault", model: "" });
  confirmProfile(car, { make: "Renault", model: "Clio" }, saved);
  for (const invalid of ["{", "null", '{"make":"X","model":42}', '{"make":"","model":"A"}', '{"make":"Renault","model":"Swift"}']) {
    saved.setItem([...saved.entries.keys()][0], invalid);
    assert.equal(identify(reading, false, saved).choice, undefined);
  }
});

test("only a unique project matching the whole make and model is suggested", () => {
  const profile = { make: "Test", model: "Mini" };
  const projects = [["a", "Other Mini"], ["b", "Test Minibus"], ["c", "TEST Mini (II)"]];
  assert.deepEqual(suggestedProject(profile, projects), projects[2]);
  assert.equal(suggestedProject(profile, [...projects, ["d", "Test Mini I"]]), undefined);
  assert.equal(suggestedProject({ ...profile, model: "" }, projects), undefined);
  assert.equal(suggestedProject(undefined, projects), undefined);
});

test("suggested readings use only supported signals and omit gauges already visible", () => {
  const available = [{ id: 5 }, { id: 12 }, { id: 66 }, { id: 17 }];
  assert.deepEqual(suggestedReadings(available, [12]), [{ id: 5 }, { id: 66 }, { id: 17 }]);
  assert.deepEqual(suggestedReadings([], []), []);
});

test("search covers regional cars and vans, ignoring accents, punctuation and case", () => {
  assert.ok(makes.length > 350);
  assert.ok(makes.flatMap(modelsFor).length > 6400);
  assert.ok(modelsFor("Renault").includes("Trafic"));
  assert.ok(modelsFor("Suzuki").includes("S-Presso"));
  assert.ok(modelsFor("Nissan").includes("NP200"));
  assert.deepEqual(modelsFor("constructor"), []);
  assert.ok(matches("Mégane", " MEGANE "));
  assert.ok(matches("X-Trail", "x trail"));
  assert.deepEqual(suggestedProject({ make: "Renault", model: "Mégane" }, [["x", "Renault Megane II"]]), ["x", "Renault Megane II"]);
});

test("named choices survive navigation and a confirmed VIN but never leak to a different VIN", () => {
  const saved = storage();
  const choice = { name: "Blue", make: "Suzuki", model: "Swift" };
  const car = confirmProfile(identify(live(first), false, saved), choice, saved);
  assert.equal(carLabel(car.choice), "Blue · Suzuki Swift");
  assert.deepEqual(identify(live(first), false, saved).choice, choice);
  assert.equal(identify(live(second), false, saved, car).choice, undefined);
  assert.throws(() => confirmProfile(car, { ...choice, make: "Nissan" }, saved));
  assert.deepEqual(identify(live(first), false, saved).choice, choice);
});

test("choosing before connecting survives first discovery without writing preferences for an unknown VIN", () => {
  const saved = storage();
  const choice = { name: "Blue", make: "Suzuki", model: "Swift" };
  const connected = identify(live(null), false, saved, { identity: "pending", choice });
  const discovered = identify(live(first), false, saved, connected);
  assert.deepEqual(discovered.choice, choice);
  assert.equal(gaugeKey(discovered), undefined);
  const temporary = chooseGauges(discovered, [17], saved);
  assert.equal(saved.entries.size, 0);
  assert.deepEqual(identify(live(first), false, saved, temporary), temporary);
  assert.equal(identify(live(second), false, saved, temporary).choice, undefined);
  const confirmed = confirmProfile(temporary, choice, saved);
  assert.equal(saved.getItem(gaugeKey(confirmed)), "[17]");
});

test("offline history needs one confirmed VIN for the selected saved car", () => {
  const saved = storage();
  const blue = { name: "Blue", make: "Suzuki", model: "Swift" };
  const red = { ...blue, name: "Red" };
  const a = confirmProfile(identify(live(first), false, saved), blue, saved);
  const b = confirmProfile(identify(live(second), false, saved), red, saved);
  assert.equal(linkedVehicleKey(saved, undefined), undefined);
  assert.equal(linkedVehicleKey(saved, { make: blue.make, model: blue.model }), undefined);
  assert.equal(linkedVehicleKey(saved, { ...blue, model: "Jimny" }), undefined);
  assert.equal(linkedVehicleKey(saved, blue), a.key);
  assert.equal(linkedVehicleKey(saved, red), b.key);
  assert.equal(identify(live(first), false, saved, { identity: "pending", choice: blue }).unconfirmed, undefined);
  const waiting = identify(live(null), false, saved, { identity: "pending", choice: red });
  const mismatch = identify(live(first), false, saved, waiting);
  assert.deepEqual(mismatch.choice, red);
  assert.equal(mismatch.unconfirmed, true);
  confirmProfile(b, blue, saved);
  assert.equal(linkedVehicleKey(saved, blue), undefined);
  assert.equal(linkedVehicleKey(saved, red), undefined);
  confirmProfile(a, undefined, saved);
  assert.equal(linkedVehicleKey(saved, blue), b.key);
});

test("unlinked history includes old VINs and shared Demo without moving scans to a selected car", () => {
  const saved = storage();
  const a = "vehicle:" + first, b = "vehicle:" + second;
  const keys = ["demo", a, b, 'demo:["Blue","Suzuki","Swift"]'];
  assert.deepEqual(unlinkedHistories(saved, keys), ["demo", a, b]);
  saved.setItem(a, JSON.stringify({ make: "Suzuki", model: "Swift" }));
  const named = JSON.stringify({ name: "Blue", make: "Suzuki", model: "Swift" });
  saved.setItem(b, named);
  assert.deepEqual(unlinkedHistories(saved, keys), ["demo", a]);
  saved.setItem(a, named);
  assert.deepEqual(unlinkedHistories(saved, keys), ["demo", a, b]);
  assert.equal(saved.getItem(b), named);
});

test("an offline rename follows its VIN without transferring another car's preferences", () => {
  const saved = storage();
  const car = { name: "Old", make: "Suzuki", model: "Swift" };
  const other = { make: "Nissan", model: "Magnite" };
  confirmProfile(identify(live(first), false, saved), car, saved);
  const secondCar = confirmProfile(identify(live(second), false, saved), { ...other, name: "Blue" }, saved);
  chooseGauges(secondCar, [17], saved);
  const renamed = { ...car, name: "Blue" };
  updateCarLinks(saved, renamed, "Old");
  assert.equal(linkedVehicleKey(saved, car), undefined);
  assert.equal(linkedVehicleKey(saved, renamed), "vehicle:" + first);
  assert.deepEqual(identify(live(first), false, saved).choice, renamed);
  assert.deepEqual(identify(live(second), false, saved).choice, other);
  assert.equal(saved.getItem(gaugeKey(secondCar)), "[17]");
});

test("opening and dismissing a different car never erases the confirmed VIN's gauges", () => {
  const saved = storage();
  const car = { name: "Red", make: "Suzuki", model: "Swift" };
  const confirmed = confirmProfile(identify(live(first), false, saved), car, saved);
  chooseGauges(confirmed, [17], saved);
  const other = { ...car, name: "Green" };
  const opened = identify(live(first), false, saved, { identity: "pending", choice: other });
  assert.deepEqual(opened.choice, other);
  assert.equal(gaugeKey(opened), undefined);
  confirmProfile(opened, undefined, saved);
  assert.deepEqual(identify(live(first), false, saved).choice, car);
  assert.equal(saved.getItem(gaugeKey(confirmed)), "[17]");
});
