# Translating diagally

Choose a language in the top right before connecting or in **Settings** after connecting. The selection is stored on this device and applies immediately. Choose **System default** to follow the system language again.

The app's text is in English in [`app/src/strings.ts`](../app/src/strings.ts). A translation is one file per language in `app/src/locales`, named for its language tag: `fr.ts`, `de.ts`, `pt-BR.ts`.

```ts
import type { Strings } from "../strings";

export default {
  connect: { connect: "Se connecter" },
  faults: { count: (count: number) => `${count} défauts` },
} satisfies Strings;
```

- **Use the same keys as `strings.ts`.** Any text left out stays in English, so a translation can start small.
- **Text with values is a function:** keep its parameters and put them where the language needs them.
- **Check it:** `npm run check` in `app` rejects a key `strings.ts` doesn't have and a function with the wrong parameters.

diagally uses the first language in the system's list that has a translation: the exact tag first ("pt-BR"), then the language alone ("pt"). If none of them has one, it uses English. A new file needs no other change.

The main navigation, connection, scan, dashboard and recording controls have partial translations in Czech, Dutch, French, German, Hungarian, Italian, Polish, Portuguese, Romanian, Russian, Serbian, Simplified Chinese, Spanish, Turkish and Ukrainian. These translations use the labels in this app. Advanced options, warnings and many reading names still use English.

## What stays in English

- Messages from the Rust side: errors and adapter replies.
- The ECU plugins' windows (`crates/plugins`).
- System definitions (`crates/systems/data`).
- The glossary of abbreviations (`app/src/glossary.ts`).
- Names from the ECU database, which are in the database's own language.
