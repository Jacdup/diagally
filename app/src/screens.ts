// The screens the rail on the left switches between. Another is a row here, its
// name in strings.ts (`screens`), and its component in App.svelte.
import type { IconName } from "./Icon.svelte";

/** What a screen needs before it can be used: a connected adapter, a scan that found ECUs, or nothing. */
export type Needs = "connection" | "scan" | null;

export const screens = [
  { id: "ecu", icon: "ecu", needs: "connection" },
  { id: "diagnostics", icon: "diagnostics", needs: "scan" },
  { id: "dashboards", icon: "dashboards", needs: "connection" },
  { id: "logs", icon: "logs", needs: null },
] as const satisfies readonly { id: string; icon: IconName; needs: Needs }[];

export type ScreenId = (typeof screens)[number]["id"];
