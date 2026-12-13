# diagally

Diagnostics for Renault and Nissan vehicles through an ELM327-compatible adapter, or over Ethernet (DoIP) on newer cars, with a deliberately minimal interface.

**Status:** early development. Scans and live reads have been tested on one car with an ELM327 clone and a Renolink cable. See [hardware validation](docs/hardware-validation.md) for limits.

## Run

Needs stable Rust (MSVC toolchain on Windows) and Node.js LTS.

```sh
cd app
npm install
npm run tauri dev
```

`npm run release` starts it the same way from an optimized build: slower to build, but faster to use.

Choose **Demo** as the connection to try diagally without an adapter or a car: a simulated vehicle answers OBD-II, and in ECU Edit as the ECUs in your `ecu.zip`.

## Test

```sh
cargo test --workspace
```

`crates/diag/tests/real_database.rs` explains the extra checks against a real `ecu.zip` and ddt4all's session logs, which aren't in the repository. [docs/hardware-validation.md](docs/hardware-validation.md) is the checklist for trying diagally on a car.

## Diagnostics

**Diagnostics** reads the OBD-II fault codes (stored, pending and permanent) of every emissions ECU, such as the engine and the gearbox, the fault lamp, and which emissions self-tests have run. That needs no ECU database. Open a standard code to see what it means, its likely causes and its symptoms. Clearing the codes needs Expert mode, as it sets the self-tests back to not ready.

Once ECU Edit has scanned the car, Diagnostics also reads every ECU's own faults, as its definition describes them, and checks a whole system, such as air conditioning, across the car's ECUs, naming the first step that fails. Systems are JSON files, so adding one needs no code: see [docs/systems.md](docs/systems.md).

## Dashboards and Logs

**Dashboards** shows gauges of what the engine reports over OBD-II, such as speed, engine speed, temperatures and fuel level. Add a gauge from the values the car supports, or remove one. diagally finds the engine on the car's CAN bus as ISO 15765-4 sets out and reads ISO 15031-5 (SAE J1979) current data; OBD-II over K-line isn't supported.

While Dashboards is open, each day's driving adds up, and **Logs** shows it: distance, driving time, average speed, fuel and economy. Fuel comes from the engine's fuel rate, or from its air flow on petrol engines. The days are kept in `history.json` in the app's data folder (`%APPDATA%\app.diagally` on Windows).

## Translations

diagally follows the system's language where it has a translation, and English otherwise. Adding a language is one file: see [docs/translating.md](docs/translating.md).

## ECU database

No ECU definitions ship with diagally. ECU Edit and system checks need them; OBD-II (Diagnostics' fault codes, Dashboards and Logs) doesn't. Choose them in ECU Edit: ddt4all's `ecu.zip`, or DDT2000's data (its folder, or a zip of it), whose `ecus` folder of XML files diagally reads as ddt4all converts it. To choose the folder, pick `ecus/eculist.xml` in it.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).

diagally is a Rust rewrite of [ddt4all](https://github.com/cedricp/ddt4all) (GPL-3.0) and ports its protocol and database logic. Parts of ddt4all's ELM327 handling come from the [pyren](https://gitlab.com/py_ren/pyren) project, which states no licence: as of December 2026 neither of its branches has a licence file or statement, and GitLab records none for it. Its terms for that code need settling before a release. What isn't ported yet, and where diagally deliberately differs, is listed in [docs/not-ported.md](docs/not-ported.md).

OBD-II code data: [obdex](https://github.com/foerbsnavi/obdex) (CC0-1.0), in `app/public/obd-codes.json`; `tools/gen_obd_codes.py` updates it.
