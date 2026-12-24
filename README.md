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

In **Diagnostics**, choose **Scan** to read stored, pending and permanent emissions codes where each ECU supports them. The results show which services answered. The **Readiness** tab keeps the latest self-test results from either scan for this connection. Choose **Scan** there to check self-tests separately or **Read again** to refresh them. No ECU database is needed. Standard codes include explanations, likely causes and symptoms. Write Mode can clear conventional OBD emissions codes on the listed ECUs after confirmation. This resets self-tests. Permanent codes remain until their tests pass.

Discovery checks physical CAN addresses 7E0 through 7E7 or 18DA10F1 and 18DA18F1. Other ECUs can be missed. Where conventional fault services are unavailable, a separate read-only UDS list shows raw three-byte codes and status. These faults can include non-emissions systems. Their SAE format and permanent status are unknown.

Choose **Export** in **Diagnostics** to preview a dated report with fresh fault and readiness results, the VIN, and available ECU identification. Scan the car in ECU faults or ECU Edit first to include additional ECUs and their decoded faults. Choose **Save HTML** for a standalone file or **Print / Save as PDF** and select a PDF printer.

**ECU faults** shares the database, vehicle and scan with **ECU Edit**. Scan from either screen to read faults for each matched ECU. In Write Mode, **Clear faults** is available for exact matches from a live scan. Each confirmation is valid once for five minutes after reading that ECU. Choose **Read again** to renew it. Both fault tabs keep successful readings across screen changes during the connection. Choose **Read again** for current results.

**System checks** checks a whole system, such as air conditioning, across the car's ECUs, naming the first step that fails. Systems are JSON files, so adding one needs no code: see [docs/systems.md](docs/systems.md).

## Dashboards and Logs

**Dashboards** and **Logs > Trip Stats** share the [standard readings](docs/pids.md)
available on the connected car. Open **Add value**, search by name and choose a
reading. Each screen remembers its own list. In Trip Stats, click a reading
in **Now** for a live graph of the last five minutes on this screen. Start
recording to save samples across screens. Expand a connection or VIN to see
recorded days. Click a day's latest reading for its graph. CSV exports include
all days for that car, even when collapsed.

**Dashboards** shows gauges of what the engine reports over OBD-II, such as speed, engine speed, temperatures and fuel level. Add a gauge from the values the car supports, or remove one. ECU Edit, Diagnostics and Dashboards share the confirmed CAN speed. Generic OBD requires CAN. K-line and DoIP are unsupported for these OBD requests.

In **Logs > Trip Stats**, choose **Start Recording** to collect readings across screens. The top bar shows when recording is active. Choose **Stop Recording** to finish. Trips are grouped by VIN and local day. Missing or conflicting VINs keep each connection separate. Use **Export CSV** for one car or **Delete** to remove a day. Demo stays in memory. Real drives are saved in `vehicle-trips.json` in the app data folder. Older estimates remain in `history.json` and are excluded from the table and CSV. Distance comes from changes in the odometer or the distance since fault codes were cleared. Average speed divides that distance by the change in engine runtime, including idle time. Short trips are limited by the car's counter resolution. Missing or reset counters leave the affected totals unavailable.

## Translations

diagally follows the system's language where it has a translation, and English otherwise. Adding a language is one file: see [docs/translating.md](docs/translating.md).

## ECU database

No ECU definitions ship with diagally. ECU Edit and system checks need them; OBD-II (Diagnostics' fault codes, Dashboards and Logs) doesn't. Choose them in ECU Edit or ECU faults: ddt4all's `ecu.zip`, or DDT2000's data (its folder, or a zip of it), whose `ecus` folder of XML files diagally reads as ddt4all converts it. To choose the folder, pick `ecus/eculist.xml` in it.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).

diagally is a Rust rewrite of [ddt4all](https://github.com/cedricp/ddt4all) (GPL-3.0) and ports its protocol and database logic. Parts of ddt4all's ELM327 handling come from the [pyren](https://gitlab.com/py_ren/pyren) project, which states no licence: as of December 2026 neither of its branches has a licence file or statement, and GitLab records none for it. Its terms for that code need settling before a release. What isn't ported yet, and where diagally deliberately differs, is listed in [docs/not-ported.md](docs/not-ported.md).

OBD-II code data: [obdex](https://github.com/foerbsnavi/obdex) (CC0-1.0), in `app/public/obd-codes.json`; `tools/gen_obd_codes.py` updates it.
