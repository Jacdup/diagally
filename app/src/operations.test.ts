import test from "node:test";
import assert from "node:assert/strict";
import { get } from "svelte/store";
import { Operations } from "./operations.ts";

test("navigation stays locked through connect and disconnect, including on remount", async () => {
  const ops = new Operations();
  const done = Promise.withResolvers<void>();
  const pending = ops.run(() => done.promise);
  // A newly mounted component immediately sees the active command.
  assert.equal(get(ops.busy), true);
  await assert.rejects(ops.run(async () => assert.fail()), /in progress/);
  done.resolve();
  await pending;
  assert.equal(get(ops.busy), false);
  await ops.run(async () => assert.equal(get(ops.busy), true));
});

test("only the current scan can publish progress, even if old events arrive late", async () => {
  const ops = new Operations();
  type Event = { request: number; done: number };
  const listeners: ((event: Event) => void)[] = [];
  const updates: number[] = [];
  let stopped = 0;
  const listen = async (handle: (e: Event) => void) => {
    listeners.push(handle);
    return () => { stopped++; };
  };
  const update = (e: { done: number }) => updates.push(e.done);
  const first = await ops.withProgress(listen, update, async (id) => {
    listeners[0]({ request: id, done: 1 });
    await assert.rejects(ops.run(async () => assert.fail()), /in progress/);
    return id;
  });
  await assert.rejects(ops.withProgress(listen, update, async (id) => {
    for (const handle of listeners) {
      handle({ request: first, done: 2 });
      handle({ request: id, done: 3 });
    }
    throw Error("scan failed");
  }), /scan failed/);
  assert.deepEqual(updates, [1, 3]);
  assert.equal(stopped, 2);
  assert.equal(get(ops.busy), false);
});

test("a failed subscription releases navigation without starting a scan", async () => {
  const ops = new Operations();
  await assert.rejects(ops.withProgress(
    async () => { throw Error("listener failed"); },
    () => assert.fail(),
    async () => assert.fail(),
  ), /listener failed/);
  assert.equal(get(ops.busy), false);
});
