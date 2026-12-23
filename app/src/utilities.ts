import type { Component } from "svelte";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { api } from "./api";
import CommandMacros from "./CommandMacros.svelte";
import CanSniffer from "./CanSniffer.svelte";
import CrcCalculator from "./CrcCalculator.svelte";
import { report } from "./notice.svelte";
import PluginPanel from "./PluginPanel.svelte";
import { s } from "./strings";

/** A tool in the Utilities tab, opening in its own window. */
export type Utility = {
  id: string;
  name: string;
  /** The tab's section; none for the general tools at its top. */
  group?: string;
  component: Component<any>;
  props?: Record<string, unknown>;
  width: number;
  height: number;
};

/**
 * The general tools, in display order. A new one is one more entry here;
 * a new ECU plugin is one in crates/plugins.
 */
export const utilities: Utility[] = [
  { id: "crc", name: s.utilities.crc, component: CrcCalculator, width: 420, height: 240 },
  { id: "macros", name: s.utilities.macros, component: CommandMacros, width: 760, height: 560 },
  { id: "sniffer", name: s.utilities.sniffer, component: CanSniffer, width: 640, height: 640 },
];

/** Every utility: the tools, then the ECU plugins, by section. */
export async function allUtilities(): Promise<Utility[]> {
  const plugins = (await api.plugins()).map((plugin) => ({
    ...plugin,
    component: PluginPanel,
    props: { id: plugin.id },
    width: 480,
    height: 560,
  }));
  return [...utilities, ...plugins];
}

/** The utility a window was opened for, from its URL. */
export async function windowUtility() {
  const id = new URLSearchParams(location.search).get("utility");
  return id ? (await allUtilities()).find((utility) => utility.id === id) : undefined;
}

/** `list` in sections, in order. */
export function bySection(list: Utility[]): [string, Utility[]][] {
  const sections = new Map<string, Utility[]>();
  for (const utility of list) {
    const group = utility.group ?? "";
    sections.set(group, [...(sections.get(group) ?? []), utility]);
  }
  return [...sections];
}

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
