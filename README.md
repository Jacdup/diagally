# diagally

Diagnostics for Renault and Nissan vehicles through an ELM327-compatible adapter, with a deliberately minimal interface.

**Status:** early development. Not yet tried on a car.

## Run

Needs stable Rust (MSVC toolchain on Windows) and Node.js LTS.

```sh
cd app
npm install
npm run tauri dev
```

Set `DIAGALLY_SIM=1` first to add a simulated vehicle to the adapter list: its ECUs answer from your `ecu.zip`, so you can try diagally without an adapter or a car.

## Test

```sh
cargo test --workspace
```

`crates/diag/tests/real_database.rs` explains the extra checks against a real `ecu.zip` and ddt4all's session logs, which aren't in the repository.

## ECU database

No ECU definitions ship with diagally. Supply your own `ecu.zip`, the same file ddt4all uses.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).

diagally is a Rust rewrite of [ddt4all](https://github.com/cedricp/ddt4all) (GPL-3.0) and ports its protocol and database logic. Parts of ddt4all's ELM327 handling come from the pyren project. What isn't ported yet, and where diagally deliberately differs, is listed in [docs/not-ported.md](docs/not-ported.md).
