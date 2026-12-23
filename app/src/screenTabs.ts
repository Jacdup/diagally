import type { Layout } from "./api";

/** Preserve the database order and include screens with no category. */
export function screenTabs(layout: Layout | null) {
  if (!layout) return [];
  const remaining = new Set(Object.keys(layout.screens));
  const tabs: { category: string; name: string }[] = [];
  for (const [category, names] of Object.entries(layout.categories)) {
    for (const name of names) {
      if (remaining.delete(name)) tabs.push({ category, name });
    }
  }
  for (const name of remaining) tabs.push({ category: "", name });
  return tabs;
}

export function filterTabs(tabs: ReturnType<typeof screenTabs>, layout: Layout | null,
  descriptions: Record<string, string>, search: string) {
  const query = search.trim().toLowerCase();
  if (!query || !layout) return tabs;
  const matches = (text: string) => text.toLowerCase().includes(query);
  const field = ({ data }: { data: string }) => matches(data) || matches(descriptions[data] ?? "");
  return tabs.filter(({ category, name }) => {
    const screen = layout.screens[name];
    return matches(category) || matches(name) || screen.displays.some(field) || screen.inputs.some(field);
  });
}
