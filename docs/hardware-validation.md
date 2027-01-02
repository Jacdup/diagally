# Hardware validation

Use this record to see which combinations have run on a vehicle and which checks still need a reference comparison.

## Tested so far

**Partial results as of 2026-12-31.** A recorded check means someone ran it. No run below has a documented comparison of discovery, faults and live readings against a reference tool on the same equipment. The application version and operating system were not recorded for any of these observations.

### Known vehicle and adapter pairs

Both [Duster runs](https://github.com/Jacdup/diagally/blob/4ef1ffc53aa69d9644ded2f9097fd546970a4592/docs/hardware-validation.md#tested-so-far) took place in December 2026 on 500 kbit/s CAN with 11-bit IDs. Step numbers refer to the [checklist](#for-each-adapter).

| Vehicle | Adapter and transport | Checks and observations | Gaps |
| --- | --- | --- | --- |
| 2021 Dacia Duster | ELM327 v1.5 clone, host connection unknown | Steps 1–7. Connected, scanned, opened units, kept live screens running, read and cleared faults and opened Info. Counted reads and Write Mode changes were also tried. | Unit count and missed replies unknown. No recorded result for steps 8–11. |
| 2021 Dacia Duster | Renolink USB cable at 1 Mbaud, an OBDLink SX copy | Steps 1–5. Connected, scanned, opened units, ran live screens and read faults. **8 of 9 units found.** The ABS replied, but a garbled setup command caused the reply to be misread. | One missed identification. A full nine-unit scan and steps 6–11 remain unverified. |

### Observations without a known pairing

The [owner's reports](https://github.com/Jacdup/diagally/commit/37fd45b4d4bcbd6045502ce00436875d60a796e6) establish that testing took place. The vehicle years, host connections and adapter models are unknown unless listed. The [Suzuki notes](not-ported.md#generic-can-diagnostics-and-dashboards) distinguish checks on a car from replayed data.

| Vehicle or adapter | Evidence | Still unverified |
| --- | --- | --- |
| Suzuki Swift | Engine speed and voltage were checked on the car. | Agreement with a reference tool, other readings and faults. |
| Suzuki Baleno | Owner reported testing. The longer engine data block was replayed separately. | Individual readings on the car and fault results. |
| Kia Picanto | Owner reported testing. | Checks run and outcomes. |
| Mercedes-Benz | Owner reported testing. | Model, checks run and outcomes. |
| Renault | Earlier project notes mention testing. | Models, checks run and outcomes. |
| Bluetooth adapter | Owner reported testing over Bluetooth. | Adapter model, vehicle, checks run and outcomes. |

### Timing and missed replies

No vehicle-specific scan duration or refresh latency can be established from the available records. The [Renolink timing notes](https://github.com/Jacdup/diagally/commit/0bd744ce613e5a9ed8c1b933b652cf674d39d9f4) report about 0.7 s for an ABS session change. That measures one operation. The [cable notes](not-ported.md#the-renolink-cable) also record occasional garbled commands after adding a 20 ms pause.

Three intervals in the local adapter log had both Renolink banners and a protocol close request. From the first CAN setup after opening the adapter to that request, they lasted 61.5 s, 26.3 s and 41.3 s. The first included one missing prompt. The logs lack explicit scan starts and build and vehicle labels, so these intervals may include other work. They cannot establish a scan time, a missed ECU count or a successful ABS retest. The screen log records initial readings and button actions, too few to measure continuous refreshes.

### Coverage still to verify

- Wi-Fi adapters.
- K-line, 29-bit CAN and 250 kbit/s. No ECU answered these probes on the Duster.
- DoIP.
- Genuine OBDLink and other STN adapters. The Renolink result applies only to the copy.

### Duster retest

1. Use the same 2021 Duster and Renolink USB cable. Confirm both device and chip identifiers [below](#obdlink-and-other-stn-adapters). Keep Write Mode off. Record the build, OS and vehicle conditions before scanning.
2. Run a cold scan and a repeat scan. Check all nine expected units by name, including ABS. Record any setup failure, missing prompt, late response or missed identification separately. A count alone cannot confirm that ABS was identified.
3. Follow step 8 on a read-only screen. Check that the old readings disappear, reconnect, rescan and confirm a fresh ABS reading. Record the error shown and whether recovery required restarting the app or cycling adapter power.
4. Compare the same units, fault statuses and selected live readings using a tool verified for this exact cable. **Do not use ddt4all with the Renolink copy.** Its [framing differs](not-ported.md#the-renolink-cable) and a read can be interpreted as a fault clear. If no suitable tool is available, leave the same-equipment comparison open. Record a comparison using a different adapter separately.

The scripted test `a_garbled_renolink_filter_blocks_the_session_request` checks that failed filter setup stops further requests. Physical cable recovery and ABS identification still require this retest.

## You need

- Diagally and a reference tool on the same computer. Use ddt4all only where its adapter framing is verified. See the [Renolink exception](#duster-retest).
- The adapter under test. Record each USB, Wi-Fi or Bluetooth connection separately.
- A car with CAN. If you can, also an older car with an ECU on K-line, and a newer one with a DoIP gateway.
- Your `ecu.zip`.

Only one program can use the adapter at a time. Disconnect and close each program before opening the next.

Keep the ignition on throughout. For long sessions, put a charger on the battery.

## For each adapter

1. **Preserve existing logs.** Find the folder in Settings. With the app closed, move `elm_ddt.txt`, `ecu_ddt.txt` and `screens.txt` to a private backup. Do the same for the reference tool's logs.
2. **Run the read-only checks.** Leave Write Mode off and skip step 6. Repeat steps 2, 3, 5 and 7 with the verified reference tool using the same vehicle, adapter, conditions and units.
3. **Keep each run separate.** Save the logs privately with the [run record](#run-record). Restore the original files after testing.

| # | Step | Passes when |
|---|---|---|
| 1 | Connect. | The adapter's name shows, for example "ELM327 v1.5". |
| 2 | Scan in ECU Edit and time the scan. | Both tools find the same units. Compare definitions where both tools use the same database. |
| 3 | Open three ECUs (engine, BCM or UCH, and one more). Read a few screens in List mode. | Compare selected readings in the same units under stable conditions. Record differences and any rounding. |
| 4 | Stay on one screen for a minute. | Values keep updating with no errors. This tests the keep-alive. |
| 5 | Read faults. | The codes and statuses agree per unit. A missing response stays unknown. |
| 6 | Historical fault-clear check. Skip for read-only validation. | Record as skipped. |
| 7 | Open Info. | The identification matches the reference tool's. Keep identifiers private. |
| 8 | Unplug the adapter while a screen is open, then connect again. | The error is readable, and connecting again works. |
| 9 | With an ECU open, view Dashboards for a minute, then go back to ECU Edit. | Compare available readings with the car's gauges. Back in ECU Edit, the screen reads again. |
| 10 | Connect, and open Diagnostics before ECU Edit, so no database is open. | Compare each available service, the lamp and readiness with a generic scanner. Record missing addresses separately. Enhanced UDS replies may cover other systems. |
| 11 | Scan in ECU Edit and open an ECU, then open Diagnostics' ECU faults tab, then go back to the ECU. | Every ECU's faults match those its Faults tab shows. Back in ECU Edit, the ECU's screens read as before. |

### Counted reads

On a plain ELM327, diagally tells the adapter how many reply frames to expect, which saves about 1 s on each of the first requests to an ECU. In step 2, check that the scan finds every ECU it found before. On a Megane II or Scenic II, open the UCH, which also broadcasts on its reply ID, and check its values.

### K-line

K-line is disabled on the Renolink cable. With a supported adapter and a K-line ECU, scan, then do steps 3, 5 and 7 on that ECU. A successful hardware connection remains unverified.

### Comparing releases

Repeat the same read-only scan and live screen on the same car and port with the
previous release and the candidate. Test the ELM327 clone and Renolink separately.
Check the complete ECU list and compare known readings with the verified reference tool.
Record missed targets and timeouts separately. Measure each target from setup through its final
identification reply, and each screen refresh from the first request through the
last displayed value. Report sample counts, median and 95th percentile for each
adapter and build. Keep cold starts separate from repeated reads.

Record 29-bit, 250 kbit/s and genuine STN results separately. Scripted exchanges
cannot establish hardware compatibility. Keep vehicle data private and use only
invented values in regression tests.

### CAN at 250 kbit/s

On a known 250 kbit/s vehicle, verify the fixed **250 kbit/s** selection and automatic detection separately. For an 11-bit bus, look in `elm_ddt.txt` for `AT SP 8` after the first `CAN ERROR`. Set the reference tool to the same speed.

### OBDLink and other STN adapters

From firmware 4.2 the adapter's chip handles multi-frame replies. Step 1 shows the device and chip, for example "OBDLink SX r4.2 (STN1110 v4.2.0)". Check the full fault list at step 5. Older STN1110 firmware uses plain framing. Diagally refuses unrecognized older profiles.

The OBDLink SX copy sold for Renolink shows "OBDLink SX r4.3.1 (STN2120 v2.0.1)" in step 1. Requests over 7 bytes are refused. Follow the [cable-specific instructions](#duster-retest).

With a plain ELM327, check that step 1 still works. diagally now asks every adapter whether it is STN-based, and a plain clone must answer both STI probes with a question mark and a prompt.

### Ethernet (DoIP)

Cars with a DoIP gateway, such as the Megane E-Tech and the Austral, can be reached over Ethernet with no adapter: an OBD-to-Ethernet cable that switches the car's Ethernet on (ISO 13400-4, often sold as an "ENET" cable).

1. Plug the cable in, switch the ignition on, and choose **Ethernet**. The car shows with its VIN.
2. Run the applicable read-only steps. Step 1 shows "DoIP gateway" and its address. Include units tagged "Ethernet" in the comparison.

If no car shows, choose **Look again** after a minute. Without a DHCP server, the computer and the car each pick a link-local address (169.254.x.x) first. If needed, enter the gateway address under **Ethernet**.

Record any cross-check through an OBD adapter as a different transport. Over Ethernet, use `ecu_ddt.txt` for the requests. There is no ELM adapter traffic.

## Run record

Copy one table per vehicle, adapter, build and tool. Use **unknown** for missing evidence, **skipped** for omitted checks and **unverified** for comparisons without a suitable reference.

| Field | What to record |
| --- | --- |
| Run | Date, vehicle make, model and year, engine state and test conditions |
| Setup | Adapter model and firmware, transport, serial speed, vehicle bus, speed and address width |
| Software | OS and version, app version and revision, reference tool and version, database version if used |
| Discovery | Cold or repeat, time from starting Scan to the final list, units expected and found, missed replies, timeouts and setup errors |
| Comparison | Unit names, agreement on identification, fault codes and statuses, selected live values with units in both tools |
| Timing | Refresh delay setting, measurement method, sample count, median and 95th percentile for each timed check |
| Recovery | Disconnect point, error shown, reconnect result, first fresh reading and subsequent rescan |
| Verdict | Outcome by step, differences, limitations and next check |

Use **Live → Record** for a private CSV of completed readings. Differences in the time column measure spacing between samples, including the configured refresh delay. Report that separately from request-to-display latency. Leave latency unknown if the start and display times were not observed.

Share only a summary. Keep raw logs, recordings, vehicle identifiers, part numbers and database contents out of Git and public issues.
