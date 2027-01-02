# <img src="app/public/diagally-logo.svg" width="377" alt="Diagally — Car Diagnostics &amp; Health">

[![Build](https://github.com/jacdup/diagally/actions/workflows/ci.yml/badge.svg)](https://github.com/jacdup/diagally/actions/workflows/ci.yml)
[![Sponsor](https://img.shields.io/badge/💖%20Sponsor-Support%20me-ea4aaa)](https://github.com/sponsors/jacdup)
[![License](https://img.shields.io/badge/License-GPL%203.0-green.svg)](https://opensource.org/licenses/GPL-3.0)

Desktop diagnostics for Renault, Nissan and compatible Dacia vehicles. Read fault codes, check engine self-tests and record live data.

**[Illustrated user guide](docs/user-guide.md)** · [Build instructions](docs/build.md) · [Hardware tests](docs/hardware-validation.md)

## Get started

Download the app ZIP for your platform from **Assets** on the [latest GitHub release](https://github.com/Jacdup/diagally/releases/latest).

- **Windows x64** — Extract the Windows ZIP and open `diagally.exe`.
- **Ubuntu 24.04 x64** — Extract the Linux ZIP and install the `.deb` package.
- **Source ZIP** — Install the [prerequisites](docs/build.md#prerequisites) and extract the ZIP. Double-click **Build and run.cmd** on Windows or run `npm start` from the extracted folder. `npm run build` builds without launching.

Try **Demo → Connect → Scan** without a car. With [an adapter](docs/user-guide.md#connect-a-car), select the connection and port or address, keep the automatic settings and choose **Connect → Scan**.

## Features

| Screen | What you can do |
| --- | --- |
| Diagnostics | Read faults and readiness, check systems and export HTML or PDF reports |
| Dashboards | Choose [live readings](docs/pids.md) for gauges and graphs |
| Logs | Record trips, review daily graphs by car and export CSV files |
| ECU Edit | Inspect control units and change supported settings in **Write Mode** |

Standard OBD-II features require CAN. Vehicle-specific scans and system checks require [your own ECU database](docs/user-guide.md#check-individual-control-units).

<img width="946" height="522" alt="image" src="https://github.com/user-attachments/assets/2fdab3c8-d517-40cc-a272-747e37f04a31" />
<img width="941" height="533" alt="image" src="https://github.com/user-attachments/assets/6935114a-7739-44ee-85f9-87972940958c" />


## Compatibility

**Adapters** — ELM327-compatible USB, Bluetooth serial or Wi-Fi. Serial presets include OBDLink, VLinker, VGate, ELS27 V5 and Derlek. Ethernet uses DoIP.

**Hardware tests** — On a 2021 Dacia Duster, an ELM327 v1.5 clone ran scans, live readings and fault checks. A Renolink USB cable found 8 of 9 control units and missed the ABS result. A repeat scan and disconnect recovery remain unverified.

The [compatibility table](docs/hardware-validation.md#tested-so-far) separates these runs from reports for the Suzuki Swift and Baleno, Kia Picanto, Mercedes-Benz, Renault and a Bluetooth adapter. The adapter pairings for those reports are unknown. Wi-Fi, Ethernet and genuine OBDLink hardware remain unverified.

| [Selected ISO features](docs/not-ported.md) | Standards |
| --- | --- |
| OBD-II over CAN | ISO 15031-5, ISO 15765-2, ISO 15765-4 |
| UDS and live readings | ISO 14229-1, ISO 27145 |
| K-line and KWP2000 | ISO 9141-2, ISO 14230 including ISO 14230-3 |
| Diagnostics over IP | ISO 13400-2 |

Early development · [Code licence (GPL-3.0-or-later)](LICENSE) · [Credits, data licences and open questions](NOTICE.md) · [Release checklist](docs/release-plan.md)
