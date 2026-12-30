# Hardware validation

Use this checklist to compare diagally with ddt4all on real vehicles. Record the adapter, vehicle, build and checks performed together so readers can tell which combinations were tested.

## Tested so far

The owner confirmed testing on a **Suzuki Swift**, **Suzuki Baleno**, **Kia Picanto** and **Mercedes-Benz** (model unspecified), and with a **Bluetooth adapter**. The adapter model, vehicle pairings and individual check results are still to be recorded. Earlier project notes also list Renault vehicles without a model breakdown.

### 2021 Dacia Duster

The following checks ran in December 2026 on CAN at 500 kbit/s with 11-bit IDs. Comparison results against ddt4all are still to be recorded.

| Adapter | Ran | Not yet |
|---|---|---|
| ELM327 v1.5 clone | Steps 1 to 7: scans, long sessions on live screens, faults read and cleared. Also counted reads, and writes in Write Mode. | Step 8 |
| Renolink cable, USB at 1 Mbaud: a copy of the OBDLink SX, which says "OBDLink SX r4.3.1 (STN2120 v2.0.1)" | Steps 1 to 5. The scan found 8 of the car's 9 ECUs: the ABS answered, but the cable had garbled a set-up command, so its reply was misread. | Steps 6 to 8, and a scan that finds all 9 |

### Coverage still to verify

- Wi-Fi adapters.
- K-line, 29-bit CAN and 250 kbit/s. No ECU answered these probes on the Duster.
- DoIP.
- A genuine OBDLink, or any other STN adapter.

## You need

- diagally from this repository (`cd app`, `npm run tauri dev`), and ddt4all, on the same computer.
- An ELM327 on USB and one on WiFi. Add Bluetooth if you have one.
- A car with CAN. If you can, also an older car with an ECU on K-line, and a newer one with a DoIP gateway.
- Your `ecu.zip`.

Only one program can use the adapter at a time. Close ddt4all before connecting diagally, and the other way round.

Keep the ignition on throughout. For long sessions, put a charger on the battery.

## For each adapter

1. **Clear the logs.** In diagally, Settings shows the folder where adapter sessions are logged. Delete `elm_ddt.txt`, `ecu_ddt.txt` and `screens.txt` there, and the same files in ddt4all's `logs` folder.
2. **Run the steps below** in diagally. Then repeat steps 2, 3, 5 and 7 in ddt4all on the same ECUs.
3. **Keep the six log files** in a folder named after the adapter, for example `usb/` or `wifi/`.

| # | Step | Passes when |
|---|---|---|
| 1 | Connect. | The adapter's name shows, for example "ELM327 v1.5". |
| 2 | Scan the car. | ddt4all finds the same ECUs and matches them to the same definitions. |
| 3 | Open three ECUs (engine, BCM or UCH, and one more). Read a few screens in List mode. | The values match ddt4all's on the same screens: `screens.txt` holds each screen's first reading. |
| 4 | Stay on one screen for a minute. | Values keep updating with no errors. This tests the keep-alive. |
| 5 | Read faults. | The codes and statuses match ddt4all's. |
| 6 | Clear faults on an ECU whose stored faults are harmless, then read them again. | The faults clear. Faults that are still present come back. |
| 7 | Open Info. | The identification matches ddt4all's. |
| 8 | Unplug the adapter while a screen is open, then connect again. | The error is readable, and connecting again works. |
| 9 | With an ECU open in ECU Edit and the engine running, open Dashboards for a minute, then go back to ECU Edit. | Speed and engine speed follow the car's own gauges, and Logs shows the drive. Back in ECU Edit, the screen reads again. |
| 10 | Connect, and open Diagnostics before ECU Edit, so no database is open. | Compare each available service, the lamp and readiness with a generic scanner. Record missing addresses separately. Enhanced UDS replies may cover other systems. |
| 11 | Scan in ECU Edit and open an ECU, then open Diagnostics' ECU faults tab, then go back to the ECU. | Every ECU's faults match those its Faults tab shows. Back in ECU Edit, the ECU's screens read as before. |

Don't write values in Write Mode during this run.

### Counted reads

On a plain ELM327, diagally tells the adapter how many reply frames to expect, which saves about 1 s on each of the first requests to an ECU. In step 2, check that the scan finds every ECU it found before. On a Megane II or Scenic II, open the UCH, which also broadcasts on its reply ID, and check its values.

### K-line

K-line is disabled on the Renolink cable. With a supported adapter and a K-line ECU, scan, then do steps 3, 5 and 7 on that ECU. diagally's K-line connect sequence has never run on hardware, so its logs matter most, especially if it fails.

### Comparing releases

Repeat the same read-only scan and live screen on the same car and port with the
previous release and the candidate. Test the ELM327 clone and Renolink separately.
Check the complete ECU list and compare known readings with ddt4all. Record missed
targets and timeouts separately. Measure each target from setup through its final
identification reply, and each screen refresh from the first request through the
last displayed value. Report sample counts, median and 95th percentile for each
adapter and build. Keep cold starts separate from repeated reads.

Record 29-bit, 250 kbit/s and genuine STN results separately. Scripted exchanges
cannot establish hardware compatibility. Keep vehicle data private and use only
invented values in regression tests.

### CAN at 250 kbit/s

A Laguna II, Vel Satis or Espace IV may have its CAN bus at 250 kbit/s, which diagally finds by itself. On a known 250 kbit/s vehicle, verify the fixed **250 kbit/s** selection and automatic detection separately, and with ddt4all on "CAN Line 1@250K". Look in `elm_ddt.txt` for `AT SP 8` soon after the first `CAN ERROR`.

### OBDLink and other STN adapters

diagally drives these differently. From firmware 4.2 the adapter's chip does the multi-frame work: step 1 shows the device and chip, for example "OBDLink SX r4.2 (STN1110 v4.2.0)", and step 5 reads the full fault list rather than the filtered one. Do every step, and send the logs back even if all pass: no such chip has run yet. Older STN1110 firmware uses plain framing. Unrecognized older profiles are refused.

The OBDLink SX copy sold for Renolink shows "OBDLink SX r4.3.1 (STN2120 v2.0.1)" in step 1. Requests over 7 bytes, such as writing a VIN, are refused.

With a plain ELM327, check that step 1 still works. diagally now asks every adapter whether it is STN-based, and a plain clone must answer both STI probes with a question mark and a prompt.

### Ethernet (DoIP)

Cars with a DoIP gateway, such as the Megane E-Tech and the Austral, can be reached over Ethernet with no adapter: an OBD-to-Ethernet cable that switches the car's Ethernet on (ISO 13400-4, often sold as an "ENET" cable).

1. Plug the cable in, switch the ignition on, and choose **Ethernet**. The car shows with its VIN.
2. Do every step. Step 1 shows "DoIP gateway" and its address. Steps 2 to 7 also cover the ECUs on Ethernet, which are tagged "Ethernet".

If no car shows, choose **Look again** after a minute: with no DHCP server, the computer and the car each pick a link-local address (169.254.x.x) first. If it still doesn't, find the car's address in your network settings and type it in WiFi's address field, followed by `:13400`.

ddt4all's DoIP is experimental, so compare with ddt4all on the same car through an OBD adapter. Only `ecu_ddt.txt` is written over Ethernet: there is no adapter to log.

## What to send back

- The log folder for each adapter.
- Notes for each adapter and car: whether each step passed. For a value that doesn't match, give the ECU, the screen and both values.

The logs contain your car's VIN, so keep them private. `tools/elm_traces.py` turns the logs into replay tests and leaves out the requests that carry a VIN.
