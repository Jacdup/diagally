# diagally

Diagnostics for Renault and Nissan vehicles through an ELM327-compatible adapter, with a deliberately minimal interface.

**Status:** early development. Nothing is usable yet.

## Build

Needs stable Rust (MSVC toolchain on Windows).

```sh
cargo test --workspace
```

## ECU database

No ECU definitions ship with diagally. Supply your own `ecu.zip`, the same file ddt4all uses.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).

diagally is a Rust rewrite of [ddt4all](https://github.com/cedricp/ddt4all) (GPL-3.0) and ports its protocol and database logic. Parts of ddt4all's ELM327 handling come from the pyren project. What isn't ported yet, and where diagally deliberately differs, is listed in [docs/not-ported.md](docs/not-ported.md).
