# System diagnostics

**Diagnostics** (in the top bar once a scan has found ECUs) checks a whole system of the car, such as air conditioning, across the ECUs taking part in it. It follows the system's control chain from ECU to ECU and gives one verdict: the first checkpoint that fails is where the fault is. It also lists the problems that often lie behind such faults: ECUs carrying another car's VIN, communication and configuration faults, the owning ECU's own fault flags, and definitions that don't fit their ECU.

Only values and faults are read. Nothing is written to the car.

This ports the SystemDiagnostic branch of ddt4all ([Jacdup/ddt4all](https://github.com/Jacdup/ddt4all/tree/SystemDiagnostic), `plugins/system_diag_lib`). The code is the `systems` crate; the app only adds the menu.

## Used car inspection

Open **Diagnostics → System checks → Used car inspection**. **Start check** automatically looks for supported OBD-II and ISO diagnostics to read standard counters, fault codes and vehicle identification. For additional manufacturer-specific readings, scan the car in **ECU Edit** with the appropriate DDT database first. On supported Renault and Nissan models, this can add details such as airbag history and faults from individual control units.

**Start check** takes one snapshot. **Save HTML** and **Print / Save as PDF** use that snapshot without reading the car again.

- **Average trip length** uses a reported average when available. Otherwise the estimate divides the odometer by an explicit total of engine starts from the same unit. Ignition cycles are displayed separately. This assumes one trip per start and can be skewed by a counter reset, rollover or replacement unit. If those readings are missing, a separate estimate uses distance and trips since faults were cleared, both from the same control unit.
- **Airbag deployment** looks for explicit deployment flags, counts or fault descriptions. A circuit fault or a crash count alone does not establish deployment. Negative fields are listed by unit and leave the overall history incomplete.
- **VIN comparison** includes VINs read from the scanned units and live vehicle identification. When they disagree the report lists the VINs and where each was found. A single VIN cannot establish agreement. VINs from approximate matches appear only in unit details as unverified.
- **Fault records** include stored, pending and permanent codes and individual control unit records, including faults no longer active. The same problem can appear in several records. Cleared faults or earlier deployments may no longer be readable.
- **Mileage comparison** lists independent odometers and their spread. A difference can reflect rounding or different update intervals. Conflicting readings from one unit are listed separately and excluded from estimates. Average speed uses mileage and total engine hours from the same unit. Idling and electric driving can affect this estimate.
- **Fault clearing and coverage** show the distance and warm-ups since clearing, completed emissions checks and the number of scanned units with reliable fault lists. Status counts use explicit test results or labels. A stored code alone has unknown activity. A freeze frame shows the operating conditions recorded for its own code. Some units also report occurrence counts and mileage at the first and last occurrences.
- **Accident records** distinguish crash events, seat belt pretensioner activations and airbag deployments. **Control unit history** lists reported manufacturing and programming dates and distance since programming or replacement where available.
- **Vehicle condition** shows the readings the car provides, including overheating events, peak engine speed, misfires, oil degradation, filter loads and regeneration intervals, injector corrections, transmission wear and adaptations, battery health, voltage, charging cycles and cell imbalance.

The built-in [inspection profile](../crates/systems/data/used-car.json) uses `"inspection": true` and empty `ecus` and `checks` lists. It checks all scanned units with definitions. Standard readings supply the odometer and ignition cycle count where available. The inspection also looks for named history readings in the user's definitions. Approximate matches are flagged and excluded from the trip and deployment summary.

## How a live check runs

**Start check** reads every ECU taking part, then works out the checkpoints, the findings and the verdict, and does it again until **Stop**:

- **The first pass** reads each ECU's faults and VIN, and the system's values: all of them for the ECU that owns the system, the related ones for the other ECUs with a role. ECUs without a role are read for their VIN and faults only.
- **Later passes** read only the values the checkpoints test, so the checkpoints follow the car live while you operate the system.

## Adding a system

A system is one JSON file. There are two places for them:

- `crates/systems/data/`: built into diagally. Add a file and rebuild; no code changes.
- The `systems` folder in diagally's configuration folder (on Windows, `%APPDATA%\app.diagally\systems`). The Diagnostics list shows the path. Files there are read each time the list opens. A file with the same `name` as a built-in system replaces it.

[`crates/systems/data/air-conditioning.json`](../crates/systems/data/air-conditioning.json) is a complete example.

### The file

```json
{
  "name": "Air conditioning",
  "instructions": "Start the engine, switch the blower on and press the A/C button.",
  "ecus": [
    { "role": "hvac", "name": "Climate unit", "addresses": ["29"], "names": ["clim"], "owner": true },
    { "role": "engine", "name": "Engine ECU", "addresses": ["7A"], "names": ["injection"] },
    { "role": "body", "name": "Body ECU", "addresses": ["26"], "names": ["uch"], "vin": true }
  ],
  "related": { "words": ["clim", "aircond", "compressor"], "tokens": ["AC", "A/C"], "except": ["turbo"] },
  "checks": [
    {
      "title": "Engine ECU receives the request",
      "receiver": "engine",
      "expect": [
        { "read": [{ "ecu": "engine", "names": ["Air conditioning request", "*_A/C request"] }], "is": "on" }
      ],
      "fail": "The engine ECU does not receive the A/C request.",
      "action": "Check that the engine ECU's software and configuration match this car."
    }
  ]
}
```

**`ecus`**: the roles ECUs take. A scanned ECU takes a role if it is at one of its `addresses` (hex), or failing that if its definition's group or name contains one of its `names` (any case). Each role goes to one ECU.

- `owner`: the system is this ECU's. All its values belong to the system, and its fault flags (values named like `…Diag_OC…`, `…Default`, `…Fault…`) are reported when set.
- `vin`: this ECU's VIN is the car's. The other ECUs' VINs are compared with it; without one, with the VIN most ECUs carry.

**`related`**: which values of the other ECUs with a role belong to the system, and which of their faults concern it.

- `words`: parts of names, in any case, ignoring spaces, `_` and `-`. `aircond` matches "Air conditioning request".
- `tokens`: whole words, case as given. `AC` matches "IH_AC_Request" but not "ACCEL".
- `except`: parts of names that never belong, compared like `words`.

**`checks`**, in order along the system:

- `expect`: what must hold, all of it. Each item reads one value: the first of its `read` signals that the car's ECUs have. A signal names a role (`ecu`) and data names to try in order. `*` at either end of a name stands for any text (`*relay*`, `Engine speed*`), and names match in any case.
- Each item gives one or more tests:
  - `is`: `"on"` or `"off"`
  - `min` and `max`: the value as a number
  - `excludes`: text the value must not contain
- `fail` is said when the check fails, and `action` says what to do.
- `precondition`: a test condition, such as the engine running. Until it holds, the checks after it wait instead of failing.
- `independent`: checked whatever failed before it, and listed with the other problems.
- `receiver`: the role that should have received something. When the check fails and that ECU carries another car's VIN, or reports communication or configuration faults, the verdict blames its software or configuration.

diagally refuses a file whose checks name a role not in `ecus`, or test nothing. The Diagnostics list shows why.

### How values are read

ECUs give values as text, such as list labels ("Compressor Requested"), numbers, or hex for unscaled data.

- **On and off.** `"is"` takes as on: "Requested", "Authorized", "Present", "Clutch ON", "Yes", or a non-zero number. It takes as off: "Not requested", "Absent", "Deactivated", "No …", or 0. A leading raw code, as in "0d - Not configured", is ignored. A value that says neither, such as "Engine fan stopped", can't be judged.
- **Missing values.** A check whose values none of the car's ECUs have shows as *not on this car*, never as failed. Names differ between definitions, so give every variant you know, the most common first.

## Differences from the ddt4all branch

- **Not ported:**
  - the confirmed direct compressor test, which drives an actuator
  - the *Details* window: the full scan, start/stop commands for actuators, configuration writes
  - the HTML report
  - telling apart two definitions loaded for one ECU (diagally keeps one definition per scanned ECU)
- **Different:**
  - Names are matched with `*` wildcards instead of regular expressions, so systems are plain data and need no regex library.
  - Faults are classified by their description only: diagally's fault list holds decoded fields, not raw codes.
  - Faults without status fields count as confirmed.
  - The built-in air conditioning system leaves out the `PTC` token: in body ECUs it matches hundreds of PTC heater calibration values.
