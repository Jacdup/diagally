import type { Ident } from "./api";

export const identity = (ident: Ident) =>
  [ident.supplier_code, ident.soft_version, ident.version].map(part => part.trim()).filter(Boolean).join(" · ");

export function filterDefinitions<T extends { text: string }>(rows: T[], search: string) {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  return words.length ? rows.filter(row => words.every(word => row.text.includes(word))) : rows;
}
