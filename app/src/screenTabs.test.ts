import test from "node:test";
import assert from "node:assert/strict";
import { filterTabs, screenTabs } from "./screenTabs.ts";
import type { Layout } from "./api";

test("all available screens appear once, in category order, including ungrouped screens", () => {
  const layout = { categories: { Engine: ["B", "Missing", "A"], Other: ["B"], "…direct controls": ["C"] },
    screens: { A: {}, B: {}, C: {}, D: {} } } as Layout;
  assert.deepEqual(screenTabs(layout).map(tab => tab.name), ["B", "A", "C", "D"]);
  assert.deepEqual(screenTabs(null), []);
});

test("search keeps every matching tab and finds inputs, categories and field descriptions", () => {
  const names = Array.from({length: 205}, (_, i) => "Page " + i);
  const layout = { categories: { Engine: names },
    screens: Object.fromEntries(names.map(name => [name, {displays: [], inputs: []}])) } as Layout;
  layout.screens[names[0]].inputs.push({data: "Limit"} as Layout["screens"][string]["inputs"][number]);
  const tabs = screenTabs(layout);
  const find = (query: string) => filterTabs(tabs, layout, { Limit: "Maximum speed" }, query);
  assert.equal(find("page").length, 205);
  assert.equal(find("ENGINE").length, 205);
  assert.deepEqual(find(" limit "), [tabs[0]]);
  assert.deepEqual(find("speed"), [tabs[0]]);
  assert.deepEqual(find("absent"), []);
  assert.equal(find(""), tabs);
});
