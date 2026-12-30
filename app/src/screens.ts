// The screens the rail on the left switches between. Another is a row here, its
// name in strings.ts (`screens`), and its component in App.svelte.
import type { IconName } from "./Icon.svelte";

/** What a screen needs before it can be used: a connected adapter, or nothing. */
export type Needs = "connection" | null;

export const screens = [
  { id: "overview", icon: "vehicle", needs: null },
  { id: "diagnostics", icon: "diagnostics", needs: "connection" },
  { id: "ecu", icon: "ecu", needs: "connection" },
  { id: "dashboards", icon: "dashboards", needs: "connection" },
  { id: "logs", icon: "logs", needs: null },
] as const satisfies readonly { id: string; icon: IconName; needs: Needs }[];

export type ScreenId = (typeof screens)[number]["id"];
