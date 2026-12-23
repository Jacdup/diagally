# What diagally doesn't port from ddt4all (yet)

diagally is a port of [ddt4all](https://github.com/cedricp/ddt4all). This file lists
everything it leaves out, and every place it deliberately behaves differently, so
nothing is lost by accident. Function names refer to ddt4all's sources:
`core/elm/elm.py` unless another file is named.

## Adapter: STN extras (OBDLink, VLinker, VGate)

STN-based adapters, OBDLink first among them, are found when the adapter is
opened (`elm/stn.rs`):

- **Detection:** `STI` gives the chip and firmware (`STN1110 v4.2.0`), and `STDI` the
  device (`OBDLink SX r4.2`), which the app shows. ddt4all asks `STI` only of adapter
  types the user says can be STN, because some PIC clones misbehave on unknown
  commands. diagally asks every adapter it opens, since it has no adapter types; a
  plain ELM327 answers `?`.
- **Chip-side ISO-TP** (ddt4all's `opt_caf`), from firmware 4.2 as ddt4all's STPX:
  `AT CAF1`, `STCSEGR 1` and `STCSEGT 1` at CAN init, `STCFCPA <tx>, <rx>` after
  addressing, and one `STPX D:<payload>,R:1` per request, or `STPX L:<length>,R:1`
  then the data when the command exceeds the chip's UART buffer (STN1xxx 0x1FF,
  STN2xxx 0x3FF). ddt4all uses this only on request; its default STN path frames
  requests itself and paces them with STPX (`send_can_cfc`), which diagally doesn't
  port. If the chip refuses any of these commands, diagally goes back to plain
  ELM327 handling for good.
- **Full fault lists:** with STPX, `19 02 <mask>` goes out unchanged, as in ddt4all.

Differences from ddt4all:
- After the protocol is set, diagally sends `AT CAF1` again in chip-side mode.
  ddt4all sends `AT CAF0` there (for clones that reset formatting), which turns the
  chip's ISO-TP off again.
- "Response pending" while the chip does ISO-TP is waited out with
  `STPX D:3E80,R:1`, as on plain ELMs.

### The Renolink cable

The OBDLink SX copy sold for Renolink is a special case (`elm/renolink.rs`). It says
"OBDLink SX r4.3.1" and "STN2120 v2.0.1". Both must match. Two consistent,
complete STI replies are required even for a plain adapter (two question marks).
Unknown old STN profiles are refused. STN1110 before 4.2 uses plain framing.
Monitoring and K-line are disabled on the cable. ddt4all doesn't know
the cable, and can't reach an ECU through it:

- **Header:** the cable forgets the header, the filter and formatting on `AT SP`, so
  diagally sets the protocol before the header and flow control. ddt4all sets the
  header first, so its requests go to `7DF`.
- **Framing:** even with `AT CAF0` the cable adds the length byte to what it sends, and
  runs the frames of a reply together on one line. diagally sends requests without the
  length byte, cuts replies apart by their frame headers, and doesn't count reads or
  do flow control itself. Requests must fit one frame (7 bytes); longer ones, such as
  writing a VIN, are refused. ddt4all frames requests itself, so the ECU reads the
  length byte as the service: on an engine ECU, a 4-byte request would arrive as OBD
  service 04, clear fault codes.
- **Timing:** it garbles commands sent soon after its prompt, so diagally waits 20 ms
  before each. About 1 in 250 was still garbled in testing. CAN setup now requires a
  positive acknowledgement and prompt at each step. A failure requires fresh setup. `AT ST` can't make it wait past
  0.5 s for a reply, so diagally sends `STPTO 1020`.

Not ported:

| Feature | ddt4all | Where it goes in diagally |
|---|---|---|
| **STN basic check.** `STP 53` tests basic STN protocol support (`opt_stn_basic`). ddt4all uses it only for the second CAN line. | `ELM.__init__` | with the second CAN line |
| **Second CAN line.** For STN adapters rewired for another bus: `STP 53` (11-bit) or `STP 54` (29-bit), `STPBR 500000` or `STPBR 250000`. It probes with `0210C0` and falls back to `AT SP` on `CAN ERROR`. Off by default (`opt_can2`). | `set_can_500`, `set_can_250` | `Elm::connect_can` |
| **UART speed switch.** `ST SBR <baud>` after connecting, then reopening the port at that speed. Off by default (`maxspeed`). | `change_device_speed` | after `Elm::open_serial` |

## Adapter: other omissions

- **UART speed switch on ELM327:** `ATBRD 45/23/11/8` for 57600, 115200, 230400 and 500000 baud (`change_device_speed`).
- **Adapter types and per-type serial settings:**
  - ddt4all's adapter types: STD_USB, STD_BT, STD_WIFI, OBDLINK, VLINKER, VGATE, ELS27, DERLEK.
  - It saves settings per port (RTS/CTS, DSR/DTR, timeouts) in `core/elm/device_manager.py` and `options.py`.
  - ELS27 V5 also gets `ATSP6`, `ATSH81` at connect.
  - diagally uses one setting for every adapter: 8N1, no flow control.
- **CAN timeout option:** `cantimeout` sends `AT ST`. diagally keeps `AT ST FF`, the most an ELM327 waits (1.02 s), as ddt4all does by default. ddt4all's 1500 ms while clearing faults (`param_widget.py` `clearDTC`) comes to the same `FF`.
- **Logging:** diagally writes `elm_ddt.txt`, `ecu_ddt.txt` and `screens.txt` in ddt4all's formats, with UTC times, and not in the demo, as ddt4all. It leaves out the `Connect to: [<ECU>]` markers, so `tools/elm_traces.py` cuts no scan cases from diagally's logs
- **Error counters:** frame errors, `BUFFER FULL`, `?`, `NO DATA`, timeouts, RX and CAN errors. diagally only uses frame errors and `BUFFER FULL`, to switch to manual flow control.
- **Custom USB-CAN device** (`core/usbdevice`).
- **DoIP settings:** the gateway's address, port and timeout. diagally finds cars itself. Also the entity status and power mode requests, which ddt4all defines but doesn't send, and TLS connections.

## Session omissions (scanning, screens, faults)

- **Scanning:**
  - other CAN lines (`ecu_scanner.py` `scan`, `canline`)
  - ISO 9141 addresses, which ddt4all doesn't scan either
- **Writing to the adapter:** raw ELM commands (ddt4all's manual command sends them unchecked), and per-request ELM logging in the UI log.
- **Simulation mode:** ddt4all's canned replies (`param_widget.py`, `ecu_scanner.py`).

## App omissions

- **Screen colours:** colours from the layout. diagally uses its own light and dark theme.
- **Refresh settings:** the refresh-rate setting, and the CAN-line choice per screen (`setCanLine`).
- **Translations:** diagally is in English only so far; adding a language is one file (see [translating.md](translating.md)). ddt4all's `.po` files weren't converted, as they cover few of diagally's texts.

## Deliberate differences from ddt4all

**Adapter**
- **Separation time:** ISO-TP separation times F1–F9 mean 100–900 µs, as in ISO 15765-2. ddt4all reads them as 100–900 ms, which is only slower.
- **Speed probing:** the speed last verified on that port is tried first. Each speed is first asked `ATI`: 5 s to answer with a prompt at the first, as the adapter may still be resetting after the last session, and 1.5 s at the others. Only a speed that answers is reset (`ATZ`), with 5 s for it: the Renolink cable takes 4. ddt4all tries the speed the user picks, and resets at every speed, with 5 s for `ATZ` and 0.75 s for `ATI`.
- **Connecting:** no bare carriage return is sent, because that repeats the adapter's last command.
- **Manual flow control:** diagally stops asking for consecutive frames that never come. ddt4all loops forever.
- **Counted reads:** an ELM327 waits for more frames after a reply: about 1 s for each of the first four requests to an ECU, until it has learned how fast that one is. Told how many frames to expect, it answers at once, so diagally counts its reads (sessions, `1A`, `21`, `22`, tester present) as with manual flow control: one frame, then the rest of a longer reply.
  - It starts once an ECU has answered, and stops for good if the adapter can't do it.
  - A reply that doesn't answer the read, as from an ECU that also broadcasts on its reply ID, is asked for again uncounted, as are that ECU's later ones.
  - Writes and fault reads aren't counted, so a late reply isn't missed. The first few to an ECU can take 1 s longer.
  - Multi-frame requests retain the full timeout and require clearance before each block. WAIT is accepted up to three times within the same adapter exchange. Without clearance by the prompt, transmission stops. Writes are never retried on an ambiguous reply.

  ddt4all counts replies with manual flow control only, or from the second time a request is sent (`l1_cache`), which is off by default (`opt_n1c`).
- **"Response pending":** every such notice is ignored when the real reply also came. ddt4all drops only the first. On CAN, when only the notice came, diagally keeps the adapter listening with tester presents that want no reply (`3E 80`) until the real reply comes, or the 5 s deadline expires. A timeout ends the request without resending it. ddt4all returns the notice, and the reply turns up unread during its next tester present. On K-line, where anything sent could collide with the ECU's reply, diagally listens instead with `AT MA`, which sends nothing, and stops it with a space. ELM327s from v2.1 wait by themselves on CAN and KWP2000; clones don't.
- **Adapter recovery.** Setup commands require a positive acknowledgement. A lost
  prompt requires reopening and identifying the adapter before configuring a
  target again. Screen jobs are never replayed after reconnection. Only accepted
  sessions are kept alive.
- **K-line replies:** adapter notes such as `BUS INIT: ...OK` aren't mixed into the reply bytes.
- **Megane III airbag status** Both crash fields must explicitly report a clear state to show that no crash was recorded. Unknown values leave the result undetermined.
- **Reply cache** Every request reaches the ECU. Plugin actions check the reply service and echoed identifier before reporting success.

**Ethernet (DoIP)** (`doip.rs`; ddt4all's `core/doip` is marked experimental and off by default)
- **Finding cars:** a vehicle identification request goes to the network the system prefers for broadcasts and to link-local ones (a cable straight to the car). ddt4all asks one address it is given (192.168.0.12 by default). An address ending in `:13400`, typed as a WiFi adapter's, connects to a gateway too.
- **ECU addresses:** CAN ECUs are reached through the gateway at logical address 0x1000 + their address, and Ethernet ECUs at their address, as DDT2000's vehicle list (`vehicles/projects.xml`) gives them for every car with a DoIP gateway. ddt4all sends a CAN ECU's requests to the Ethernet ECU it reached last.
- **Scanning:** a DoIP car's CAN ECUs are scanned through the gateway along with its Ethernet ECUs. ddt4all scans the Ethernet ones only.
- **Database:** definitions without a protocol are Ethernet ECUs: ddt4all's converter writes no protocol for them, and ddt4all can't open them.
- **Routing activation:** succeeds on response code 10, as in ISO 13400-2. ddt4all reads the code from the wrong byte.
- **Protocol version:** 2 (ISO 13400-2:2012), or the gateway's own if it refuses that one. ddt4all sends 2 only.
- **Replies:** "response pending" notices are waited out, 5 s each, and late replies to an earlier request are skipped. ddt4all returns either as the reply.
- **Keep-alive:** the session start is sent again after 4 s without requests, as on CAN.
- **OBD adapter only:** K-line ECUs, the CAN sniffer and adapter commands in macros.

**Session**
- **Identification** As of ddt4all v3.1.9, both scanners retain full UDS supplier and version fields. The responding address takes priority, with exact casing breaking ties. DoIP logical addresses can match a definition at another address. Approximate matches require the diagnostic version and address, except for DoIP logical addresses.
- **ISO8** Short service 33 reads are allowed on ISO8. Other protocols retain the Expert guard for service 33.
- **J2534** The PassThru adapter backend added in ddt4all v3.1.8 is outside the current adapter set.
- **Scan results:** a scan also lists ECUs that answer but have no definition in the database. ddt4all only logs them.
- **Closest matches:** ECUs a scan didn't identify exactly can be matched by testing. diagally tries every definition in the database for the ECU's address and bus, sending only its reads (21 and 22). It keeps the definition whose reads the ECU answers the largest share of, and stops at one it answers in full. The search can be cancelled: ECUs searched in full keep their match. ddt4all has no such search.
- **CAN scan routes** Diagally keeps the CAN IDs that reached each ECU, including vehicle project overrides, when opening its definition or reconnecting to it. Saved scans include the route when known.
- **CAN speed** Auto starts at 500 kbit/s. Two CAN transmission errors trigger a 250 kbit/s probe. Silence at that point allows another provisional attempt. A matching reply confirms the speed for the connection. Other probe failures discard the provisional speed. Fixed 250 and 500 kbit/s overrides take priority over ECU file metadata, including the 10400 placeholder.
- **Tester present:** if an ECU refuses its definition's tester present as an unsupported sub-function (3E 01 to a UDS ECU), diagally sends the standard 3E 00 from then on. ddt4all keeps sending the refused one, and the ECU's session can lapse.
- **Opening screens:** a screen's opening requests ("presend") go out once, when the screen opens. ddt4all sends them on every manual refresh and never in continuous refresh.
- **Buttons:** a button's requests stop at the first one the ECU refuses. ddt4all carries on.
- **Faults refused in the session:** an ECU that refuses a fault read or clear because of its session (codes 7E, 7F) gets it again in the default session (`10 01`). Some UDS ECUs ignore the after-sales session (`10 C0`) and keep their faults to the default one. ddt4all shows the refusal.
- **After reading faults:** screens go back to their own session. ddt4all stays in the after-sales session without noticing (`readDTC` bypasses `currentsession`).
- **ECU files with address 00:** these are CAN message lists, not ECUs, and are refused as ECUs; the CAN sniffer reads them. ddt4all also shows their screens without connecting.

**App**
- **Utilities:** ddt4all's plugins are in the *Utilities* menu (the wrench in the top bar), in sections, each opening in its own window, as ddt4all's do. Closing a macro's window stops it.
- **ECU plugins** (`crates/plugins`, one module each: UCH, airbag and EPS resets, Megane/Scenic II card programming, ZOE water pump counters):
  - They need a connection, and writes need Expert mode, as everywhere in diagally. ddt4all's plugins write without it.
  - Each loads its ECU definition by name from the database, `.json` or DDT2000 `.xml`. The Clio IV EPS definition isn't in DDT2000 data.
  - They work through the adapter like command macros: the ECU open in the main window is connected again after each action.
  - A reset is offered once a check finds data to reset, except airbag resets, which ddt4all allows at any time.
  - Card programming: the PIN goes out in the order it is worked out, as ddt4all sends it, though its data is little-endian. ddt4all marks the plugin untested.
  - ZOE water pump: the pump timer is read only. ddt4all's reset of it writes 0x40000000, not 0, and what 0 is for that signed 32-bit data is unclear.
  - Clio III EPS writes the VIN with its CRC, as in ddt4all v3.1.9.
- **Command macros:**
  - Harmless identity, voltage and protocol queries preserve the target. Other adapter commands require a new bus initialization before the next diagnostic request. Failed setup or lost synchronization stops the macro.
  - The engine is ddt4all's (`plugins/cmd_macros_lib/cmd_engine.py`, from pyren3's `mod_term.py`), with the same commands and quirks.
  - Macros run in Expert mode only, and refuse reprogramming (programming sessions, transfers), like typed commands.
  - `.txt` definitions such as `init.txt` load from the macro's folder and the one above it, and includes are looked up there. ddt4all loads its own bundled library.
  - ddt4all's bundled macros aren't shipped: their origin and terms are unknown. Its folder can be opened as it is.
  - `init_can` and `init_iso` do nothing: `can500`, `slow` and the like set the adapter up as diagally connects to an ECU.
  - Adapter lines (`at …`, `_…`) go to the adapter as typed, after which it is set up again on the next connection.
  - The open ECU is connected again when a macro ends.
  - Not ported: the folder browser and macro list, running a single named macro, and logging adapter traffic to a separate file. The adapter session log has it all.
- **CAN sniffer** (*Utilities*, ddt4all's `ui/sniffer`, `init_can_sniffer`, `monitor_can_bus`): listens for one frame of a message list and shows its values.
  - 29-bit IDs are listened for as such (`AT SP 7`/`9`, the whole ID in `AT CRA`). ddt4all keeps their last 3 digits as an 11-bit ID.
  - Lists without frames, which only name a bus speed, are left out, and the vehicle's lists come first.
  - 125 kbit/s lists are refused. ddt4all listens to them at 500 kbit/s.
  - Frames shorter than 8 bytes aren't padded with zeros, so values beyond them stay unread. ddt4all pads them.
  - The adapter is busy while it listens: the main window's requests wait until the sniffer stops. Closing its window stops it.
- **Recording:** a Live screen's *Record* button records each reading to a CSV file the user names, in ddt4all's format (`prepare_recording`, `export_record`): `;`-separated, a `Time (ms)` column, then `<data>(<unit>)` per value the screen reads. Rows are written as they come, where ddt4all keeps them in memory until exported. A value with no reading is `N/A` in its own column (ddt4all leaves it out, shifting the row), and fields holding `;`, a quote or a line break are quoted. Leaving the screen ends the recording.
- **Reconnecting:** when the adapter's connection fails (unplugged, say), the app opens it again and reconnects to the open ECU. Reads are retried at once; writes, routines and clears are left for the user to send again. ddt4all reconnects too (`reconnect_elm`).
- **Button notices:** a button's notices can be cancelled. ddt4all only shows them.
- **Values on no screen:** the Live tab's search also finds the values the database's screens leave out, up to 200 per category. Those the ECU can read back get a write box if one request writes just that value. ddt4all lists every request in its "Manual request" window instead. Left out here: writes of several values at once, which would send zeros for boxes left empty, and writes of a fixed value. Output controls (`2F`, `30`) are found as "Control: …", each with a button that returns control to the ECU (the identifier, then `00`), added where the definition has none.
- **Manual commands:** an open ECU's *Command* tab, in Expert mode only, sends a request typed in hex (ddt4all's "Manual command"). It goes through the session like a screen's request:
  - It is sent in the ECU's session; a typed session start becomes that session, which replaces ddt4all's session selector.
  - Anything but a read or a session start asks for confirmation, showing the bytes.
  - Programming sessions (`10 02`, `10 85`) and data transfers (`34` to `37`) are refused: diagally doesn't reprogram ECUs.
- **Text values:** control characters in text values show as `·`.
- **Screens:** shown as a list by default, with ddt4all's fixed layout one click away. In the list, each value has its write box and Send button on its own row. The layout is scaled to fit the window.
- **Empty notices:** a button's empty notices are skipped, as ddt4all does for DDT2000 XML screens. Most notices in real layouts are empty.

**Database**
- **Writes that can't be checked:**
  - Little-endian writes are the reverse of reads, bytes swapped; ddt4all writes multi-byte values in big-endian order, which its own decoder reads back swapped. Little-endian values that span bytes without filling them are refused.
  - Values that don't fit the field are rejected instead of written garbled.
- **Rounding:** typed scaled values are rounded to the nearest step, not truncated.
- **Faults:**
  - Fault fields use normal display values (labels, scaling).
  - Header fields (fault count, availability mask) aren't repeated in every fault.
  - A record length of 0 is reported instead of dividing by zero.
- **Broken sizes:** data with a negative size loads as unusable instead of failing the whole ECU file.
- **DDT2000 index:** built from the header of each ECU file, as ddt4all's converter builds `db.json`, not from `eculist.xml` as its XML mode does: `eculist.xml` leaves out files added later (909 of 3,083 in one archive). Each file is converted to the JSON `ecu.zip` holds exactly as ddt4all's converter does, when it is opened.
- **Malformed DDT2000 files:** a value that won't read (a number that isn't one, a missing rectangle) reads as missing. ddt4all's converter stops with an error.

## ECU database omissions

- **Other database sources:**
  - user-made ECUs (`json/*.json.targets`)
  - converting `vehicles/projects.xml`
  - building `ecu.zip` with its graphics (`core/parameters/helpers.py`)
- **Addressing:** finding an address from a CAN ID (ambiguous in the tables). ddt4all's DoIP address table isn't needed: the database has definitions at all of its addresses, and Ethernet ECUs are scanned at those.
- **Unused fields:**
  - request `minbytes`, `deny_sds`
  - data item `ref`
  - ECU `kw1`/`kw2`
  - device `dtctype`/`devicedata`
  - data `byte`/`binary`/`description`
- **"MoreDTC" follow-up fault reads:** these never worked in ddt4all (`param_widget.py` `readDTC` sends the Python list's text).
- **Editing:** the data editor, screen designer, JSON export, "Create new ECU" and "Identify ECU".
- **Simulation mode:** canned replies.

## Generic CAN diagnostics and dashboards

Diagnostics adds a combined HTML and printable report. It reads the car again using the existing fault and readiness commands and records missing replies alongside the results.
Identification reads use ISO 15031-5 Mode 09 over CAN for VIN and calibration information,
then ISO 14229 identifiers for ECU versions and other identification. The report compares
live VINs from the ECUs and the connected Ethernet gateway. Identification has a limited
read budget. The UDS protocol version uses DID FF00. OEM-specific
diagnostic versions from the DDT scan are outside this section.

These screens extend the database-driven workflow. The diagnostic session owns
the adapter and its confirmed or fixed speed, the scan inventory and each CAN
responder's PID and service capabilities. Commands hold the session exclusively.
Reopening the adapter starts a new discovery generation and invalidates clear
confirmations and the previous sample time.

Discovery checks the first service 01 and UDS F4 bitmaps before following
either bitmap chain. On plain ELM327s, silent CAN probes use a 128 ms timeout.
Once the ECU answers, subsequent requests use normal adapter timing. If the
short discovery pass finds no usable protocol, one pass with normal timing
checks for slower responders before discovery reports failure.

If an address format only yields fault responders, discovery also checks the
other format at the confirmed bitrate for dashboard values. Fault reports
include the responders from both probed formats.
Functional CAN requests with multiple source IDs are still unsupported. Discovery
uses physical requests to 7E0-7E7 or 18DA10F1 and 18DA18F1. The [standard readings](pids.md) on Dashboards and Logs include
values unique to other responders. A source with engine speed is preferred
for shared PIDs. Faults can come from other addresses. Service 01 and
UDS F4 identifiers are checked separately. Conventional services 03, 07 and 0A
are reported individually. The read-only 19 02 0C fallback has no verified SAE
format, emissions filter or permanent status. It cannot authorize a clear.
Only conventional service 04 is enabled for confirmed targets in Expert mode.

If neither bitmap answers, a KWP2000 (ISO 14230) read by status (18 00 FF 00)
checks for fault reporting over CAN. Fault scans also try this read when an ECU
has PIDs but no usable OBD or UDS fault service. Refresh checks for newly awake
ECUs and reuses confirmed KWP routing. A positive reply must contain the advertised
number of two-byte codes and their status bytes. The app shows these raw values
per ECU and never uses them to authorize a clear.

If OBD and UDS offer no dashboard values, Dashboards tries the 21 00 engine
block on a 500 kbit/s KWP engine at 7E0. It recognizes the 146-byte Suzuki
layout tested on the 2024 Swift using the reply length, unused byte ranges and
sensor values. When the signature is inconclusive, the driver can select a
manufacturer. An explicit Suzuki selection still checks the echo, length, RPM
and voltage before accepting the block. Both routes apply to the current
connection only.

The Swift's RPM and voltage were checked on the car. Other fields share
offsets and scales with the [Jimny ECM data block](https://www.bigjimny.com/mediawiki/index.php/ECU_diagnostic_CAN_addresses#ECM_data_block_(21_00)_layout).
All-FF fields are unavailable for that sample. The dashboard still offers every
mapped gauge. Other Suzuki layouts need separate
verification before they can supply gauges.
Generic OBD over K-line, J1850 and DoIP is unsupported.

## Trip stats

Trip recording in Logs runs across screens until stopped or disconnected. It groups daily totals by VIN and exports one car at a time as CSV. Distance and engine runtime come from vehicle counters. App timing and sampled gauge values play no part in totals. Trip Stats saves timestamped samples for selected values and plots them by day. ECU screen recording remains separate.
