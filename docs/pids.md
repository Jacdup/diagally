# Standard live readings

The catalogue covers 211 current-data PIDs and 700 selectable measurements and
states. The wire IDs run from 01 through DC except the support bitmaps, AD,
CA and DB. There are no definitions here for DD through FF. The Swift and Baleno profiles
have separate local measurements. The list has been checked against the public
sources below. Completeness against the current licensed SAE Digital Annex
has not been verified.

## Scope

- [ISO 15031-5 and SAE J1979](https://saemobilus.sae.org/standards/j1979_202505-e-e-diagnostic-test-modes)
  define current-data reads. The app uses service 01 and the corresponding
  F4xx identifiers with service 22 under [ISO 27145](https://www.iso.org/standard/46276.html),
  ISO 14229 and SAE J1979-2. Both paths use the same decoder.
- ISO 15765-2 and ISO 15765-4 carry the requests on CAN. When physical discovery yields no gauges,
  service 01 can also use 7DF for single-frame readings from 7E8. Generic reads over
  ISO 14230-4 K-line, SAE J1850 and DoIP are outside this implementation.
  KWP2000 fault reads and Suzuki dashboard profiles remain separate.
- [SAE J2012](https://saemobilus.sae.org/standards/supplements) defines trouble
  codes. A freeze-frame cause is displayed as a trouble code. Stored fault
  lists, other freeze-frame services, test results, vehicle identification
  and manufacturer-specific data identifiers are separate from current data.
  [SAE J1062](https://webstore.ansi.org/standards/sae/sae10622019) concerns
  snowmobile passenger handgrips.

## Discovery and recording

Each responding control unit advertises its own support bitmaps. Prefer the
engine for shared PIDs. Bind each PID to one source for the connection so a
temporary read failure cannot switch the odometer to a different unit.
Individual fields use a 16-bit app key. The low byte is the PID and the high
byte identifies the field in catalogue order. Only the low byte goes on the
wire. The first field keeps the old gauge key. Preserve these assignments
when updating the catalogue.

Discovery checks records with optional fields for presence flags and lengths.
A failed optional probe leaves the fields available for a later read.
Transient unavailable flags and sentinel values suppress individual samples.
Only the selected readings and active trip counters are polled after discovery.
The connected Trip Stats table shows current readings and keeps up to five
minutes of preview samples while open. During recording, the app saves selected
values at each successful read, typically once per second in the background
and more frequently with gauges open. Recorded days show the latest reading.
CSV exports include daily numeric lows, highs and latest values.

Each car and local day has a separate file in `vehicle-trips.samples` next to
`vehicle-trips.json`. Each line holds a timestamp in Unix milliseconds, a
recording start flag and a map of selected values in their original units.
The summary file records how many bytes were committed. Graphs leave breaks
between recordings, across missing readings and after gaps of five seconds.
Deleting a day removes its samples. Older summaries remain readable without
a graph until new samples are recorded. Demo data stays in memory.

## Data and attribution

The generated catalogue and English measurement labels adapt the
[OBDb SAEJ1979 signal set](https://github.com/OBDb/SAEJ1979/blob/8d89d2f648d95a7ffc24d590ba15c3d71f0d14a6/signalsets/v3/default.json)
by OBDb contributors. The data and adaptations are available under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), without
warranty. See the [source licence](https://github.com/OBDb/SAEJ1979/blob/8d89d2f648d95a7ffc24d590ba15c3d71f0d14a6/LICENSE).
The generator selects service 01, maps units and support bits, shortens labels,
preserves gauge ranges, distinguishes ignition types, adds optional banks,
corrects injection timing and record widths, and fills in 6F, 7D, 87, 98, 99
and A9. Additional references include the [public PID table](https://en.wikipedia.org/wiki/OBD-II_PIDs)
and [J1979 tables B91 and B114](https://www.autonerdz.com/yabbfiles/Attachments/1979v3.pdf).

From the project root, run `node tools/gen_pids.mjs path/to/default.json`
with the linked file, then `cargo fmt --all`. The input digest is pinned to
make catalogue changes explicit. Builds use checked-in data and require no
downloads. Review new layouts against the [SAE Digital Annex](https://saemobilus.sae.org/standards/supplements)
before extending coverage. Use synthetic payloads for tests.
