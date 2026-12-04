import type { Component } from "svelte";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import CommandMacros from "./CommandMacros.svelte";
import CrcCalculator from "./CrcCalculator.svelte";
import { report } from "./notice.svelte";
import { s } from "./strings";

/** A tool in the Utilities menu, opening in its own window. */
export type Utility = {
  id: string;
  name: string;
  component: Component;
  width: number;
  height: number;
};

/** The Utilities menu, in order. A new utility is one more entry here. */
export const utilities: Utility[] = [
  { id: "crc", name: s.utilities.crc, component: CrcCalculator, width: 420, height: 240 },
  { id: "macros", name: s.utilities.macros, component: CommandMacros, width: 760, height: 560 },
];

/** The utility a window was opened for, from its URL. */
export const windowUtility = () =>
  utilities.find((utility) => utility.id === new URLSearchParams(location.search).get("utility"));

/** Opens `utility` in its own window, or brings it forward if already open. */
export async function openUtility(utility: Utility) {
  const label = `utility-${utility.id}`;
  const open = await WebviewWindow.getByLabel(label);
  if (open) return open.setFocus();
  const window = new WebviewWindow(label, {
    url: `/?utility=${utility.id}`,
    title: utility.name,
    width: utility.width,
    height: utility.height,
  });
  window.once("tauri://error", (event) => report(event.payload));
}
