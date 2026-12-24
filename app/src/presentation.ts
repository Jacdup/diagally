export const delays = [100, 250, 500, 1000, 2000];

export function refreshDelay(value?: string | null) {
  return delays.includes(Number(value)) ? Number(value) : 250;
}

export function layoutColor(value: string) {
  if (/^#[a-f\d]{6}$/i.test(value)) return value;
  const rgb = /^rgb\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*\)$/i.exec(value);
  return rgb && rgb.slice(1).every((n) => Number(n) <= 255) ? value : undefined;
}

export function resolveTheme(saved: string | null, systemDark: boolean) {
  const value = saved === "light" || saved === "dark" ? saved : "system";
  const scheme = value === "system" ? (systemDark ? "dark" : "light") : value;
  return { value, scheme } as const;
}
