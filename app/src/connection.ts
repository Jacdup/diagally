import type { Profile } from "./api";

export const presets = {
  auto: [0, false], elm327: [5000, false], obdlink: [2000, true],
  vlinker: [3000, false], vgate: [2000, false], els27: [4000, false], derlek: [5000, false],
} as const;

export function preset(name: keyof typeof presets, ethernet = false): Profile {
  const [prompt_ms, rts_cts] = presets[name];
  return { kind: name, ethernet, tls: false, manual: false, speed: 0, second: false, host_frames: false,
    rts_cts, dsr_dtr: false, prompt_ms, timeout_ms: 0 };
}
