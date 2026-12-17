import assert from "node:assert/strict";
import test from "node:test";
import { interrupted, sample, visibleSample } from "./live.ts";
import { meanings } from "./obdCodes.ts";

test("failed polls invalidate gauges until recovery", () => {
  const reading = { values: { 13: 40 }, demo: false, generation: 1, problem: null, missing: [] };
  const good = sample(reading, 50);
  const lost = interrupted(interrupted(good, "offline"), "offline");
  assert.deepEqual(lost, { reading: null, last: 50, error: "offline" });
  const fresh = sample({ ...reading, generation: 2, values: {}, missing: [13] }, 150);
  assert.equal(fresh.error, "");
  assert.deepEqual(fresh.reading?.missing, [13]);
});

test("a failed catalogue fetch can be retried", async (t) => {
  let attempts = 0;
  t.mock.method(globalThis, "fetch", async () =>
    ++attempts === 1 ? new Response(null, { status: 500 }) : Response.json({}));
  await assert.rejects(meanings(), /500/);
  assert.deepEqual(await meanings(), {});
  await meanings();
  assert.equal(attempts, 2);
});

test("a pending poll cannot keep the previous gauges live", () => {
  const first = sample({ values: { 13: 40 }, demo: false, generation: 1, problem: null, missing: [] }, 100);
  const pending = Promise.withResolvers<typeof first>();
  let live = first;
  void pending.promise.then((fresh) => (live = fresh));
  assert.equal(visibleSample(live, 5099).reading?.values[13], 40);
  assert.deepEqual(visibleSample(live, 5100), { reading: null, last: 100, error: "" });
});
