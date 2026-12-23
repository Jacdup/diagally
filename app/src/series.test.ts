import test from "node:test";
import assert from "node:assert/strict";
import { livePoints, plot, nearest, moveCursor } from "./series.ts";
import type { TripPoint } from "./api";

test("the focused graph steps between actual readings and stops at the ends", () => {
  const points: TripPoint[] = [[1000, 2, true], [1300, 3, false], [4500, 6, false]];
  assert.equal(moveCursor(points, 2, "ArrowLeft"), 1300);
  assert.equal(moveCursor(points, 1, "ArrowRight"), 4500);
  assert.equal(moveCursor(points, 0, "ArrowDown"), 1000);
  assert.equal(moveCursor(points, 2, "ArrowUp"), 4500);
  assert.equal(moveCursor(points, 1, "Home"), 1000);
  assert.equal(moveCursor(points, 1, "End"), 4500);
  assert.equal(moveCursor(points, 1, "Tab"), undefined);
});

test("plots elapsed time and breaks on missing samples, pauses and separate recordings", () => {
  const points = livePoints([
    {time: 0, values: {94: 2}}, {time: 500, values: {94: 3}},
    {time: 900, values: {}}, {time: 2000, values: {94: 5}},
  ], 94);
  assert.deepEqual(points, [[0,2,true], [500,3,false], [2000,5,true]]);
  const line = plot([...points, [8000,4,false], [8100,3,true]], false);
  assert.equal(line.path.match(/M/g)?.length, 4);
  assert.equal(plot(points, false).x(500), 150);
  assert.equal(nearest(points, 1290), 2);
  assert.equal(nearest(points, 20), 0);
});

test("keeps one reading visible and uses steps for switches", () => {
  const single = plot([[1000, 2, true]], false);
  assert.equal(single.x(1000), 300);
  assert.equal(single.y(2), 100);
  const steps = plot([[0,0,true],[1000,1,false]], true);
  assert.match(steps.path, /H.*V/);
});

test("keeps brief spikes when reducing long recordings to screen resolution", () => {
  const points: TripPoint[] = Array.from({length: 80000}, (_, i) => [i * 1000, i === 30010 ? 42 : 6, false]);
  const chart = plot(points, false);
  assert.equal(chart.high, 42);
  assert.equal(chart.low, 6);
  assert.ok(chart.path.length < 50000);
  assert.match(chart.path, /,6\.0/);
});
