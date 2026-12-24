// Picking a language and filling a translation's gaps with the English text.

/** A translation of `T`: any of its strings, with the same parameters. */
export type Translation<T> = {
  [K in keyof T]?: T[K] extends (...args: never[]) => unknown
    ? T[K]
    : T[K] extends object
      ? Translation<T[K]>
      : string;
};

/**
 * The first of the user's languages (`wanted`, best first) that one in `have`
 * serves: the same tag, else its language alone ("pt-BR" takes "pt-BR", then
 * "pt"). Case doesn't matter.
 */
export function pick(wanted: readonly string[], have: readonly string[]): string | undefined {
  for (const tag of wanted.map((tag) => tag.toLowerCase())) {
    const found =
      have.find((own) => own.toLowerCase() === tag) ??
      have.find((own) => own.toLowerCase() === tag.split("-")[0]);
    if (found) return found;
  }
  return undefined;
}

/** An unavailable saved language falls back to the system preference. */
export function resolveLanguage(saved: string | null, wanted: readonly string[], available: readonly string[]) {
  const value = saved && available.includes(saved) ? saved : "";
  return { value, language: value || pick(wanted, available) || "en" };
}

/** `base` with what `over` translates. */
export function merge<T extends object>(base: T, over: Translation<T> | undefined): T {
  if (!over) return base;
  const merged: Record<string, unknown> = { ...(base as Record<string, unknown>) };
  for (const [key, value] of Object.entries(over)) {
    const own = merged[key];
    const nested = typeof own === "object" && own !== null && typeof value === "object";
    merged[key] = nested ? merge(own, value as Translation<typeof own>) : value;
  }
  return merged as T;
}
