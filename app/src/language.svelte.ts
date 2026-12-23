import { merge, resolveLanguage, type Translation } from "./i18n";

/** Keep mounted screens, connection state and ongoing recordings intact. */
export function createLanguage<T extends object>(english: T, translations: Record<string, Translation<T>>) {
  const available = ["en", ...Object.keys(translations)];
  const options = available.map(tag => ({
    tag, name: new Intl.DisplayNames([tag], { type: "language" }).of(tag) ?? tag,
  }));
  const key = "language";
  const preference = $state({ value: "" });
  const strings = $state({ ...english });

  function apply(saved: string | null) {
    const { value, language } = resolveLanguage(saved, navigator.languages, available);
    preference.value = value;
    document.documentElement.lang = language;
    Object.assign(strings, merge(english, translations[language]));
  }

  function select(value: string) {
    if (value) localStorage.setItem(key, value);
    else localStorage.removeItem(key);
    apply(value);
  }

  apply(localStorage.getItem(key));
  window.addEventListener("storage", event => {
    if (event.key === key || event.key === null) apply(event.newValue);
  });
  window.addEventListener("languagechange", () => apply(localStorage.getItem(key)));
  return { options, preference, strings, select };
}
