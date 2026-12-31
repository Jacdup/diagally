import test from "node:test";
import assert from "node:assert/strict";
import { reportVin } from "./diagnosticReport.ts";
import { identify, confirmProfile, suggestedProject, gaugeKey, chooseGauges, dashboardProfile } from "./vehicleProfiles.ts";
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
  const car = confirmProfile(identify(live(first), false, saved), { make: "One", model: "A" }, saved);
  const other = identify(live(second), false, saved, car);
  assert.equal(other.choice, undefined);
  const chosen = confirmProfile(other, { make: "Two", model: "B" }, saved);
  assert.notEqual(gaugeKey(car), gaugeKey(chosen));
  assert.deepEqual(identify(live(first), false, saved, chosen).choice, car.choice);
});

test("first dashboard discovery replaces a temporary choice and rediscovery checks the new car", async () => {
  const saved = storage();
  const car = confirmProfile(identify(live(first), false, saved), { make: "One", model: "A" }, saved);
  const other = confirmProfile(identify(live(second), false, saved), { make: "Two", model: "B" }, saved);
  const manual = confirmProfile(identify(live(null), false, saved), { make: "Local", model: "" }, saved);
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
  const car = confirmProfile(identify(live(first), false, saved), { make: "One", model: "A" }, saved);
  for (const reading of [live(null), live("VF1"), live("00000000000000000"), live(first, second), live(first)]) {
    const demo = reading.value === first;
    const uncertain = identify(reading, demo, saved, car);
    assert.equal(uncertain.choice, undefined);
    assert.equal(uncertain.hint, undefined);
    const manual = confirmProfile(uncertain, { make: "Two", model: "B" }, saved);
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
  confirmProfile(car, { make: "Test", model: "Small" }, saved);
  for (const invalid of ["{", "null", '{"make":"X","model":42}', '{"make":"","model":"A"}']) {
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
