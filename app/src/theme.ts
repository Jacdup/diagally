import { writable } from "svelte/store";
import { resolveTheme } from "./presentation";

type Theme = ReturnType<typeof resolveTheme>["value"];
const system = matchMedia("(prefers-color-scheme: dark)");
const preference = writable<Theme>("system");

// Each window follows the same preference, including open utilities.
function apply() {
  const { value, scheme } = resolveTheme(localStorage.getItem("theme"), system.matches);
  document.documentElement.dataset.theme = scheme;
  preference.set(value);
}

apply();
system.addEventListener("change", apply);
window.addEventListener("storage", (event) => {
  if (event.key === "theme" || event.key === null) apply();
});

export const theme = {
  subscribe: preference.subscribe,
  set(value: Theme) {
    localStorage.setItem("theme", value);
    apply();
  },
};
