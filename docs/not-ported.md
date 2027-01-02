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
  commands. diagally checks the actual adapter regardless of the selected preset to avoid sending a length byte to a Renolink cable.
- **Chip-side ISO-TP** (ddt4all's `opt_caf`), from firmware 4.2 as ddt4all's STPX:
  `AT CAF1`, `STCSEGR 1` and `STCSEGT 1` at CAN init, `STCFCPA <tx>, <rx>` after
  addressing, and one `STPX D:<payload>,R:1` per request, or `STPX L:<length>,R:1`
  then the data when the command exceeds the chip's UART buffer (STN1xxx 0x1FF,
  STN2xxx 0x3FF). This is the default for supported STNs. An explicit host framing option uses `AT CAF0` and sends individual frames with STPX. It waits for flow control before the next block and honours separation times. A failed host-framed request is never replayed with plain framing.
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

### Connection options

- The connection panel saves the serial speed, RTS/CTS, DSR/DTR, prompt timeout, CAN timeout and second-line selection per port. Presets cover standard ELM327, OBDLink, VLinker, VGate, ELS27 V5 and Derlek serial settings. Only ELS27 V5 requests `ATSP6` and `ATSH81` at startup. Defaults preserve automatic speed detection, no flow control and the full CAN timeout. A successful speed change requires a new identity response. The ELM327 handshake also checks the banner and final acknowledgement. The Renolink cable keeps its verified speed and timing.
- An explicitly selected second CAN line requires an identified STN and successful `STP 53`. CAN setup uses `STP 53` or `54` and `STPBR` for the selected speed. A failed setup stops the operation. There is no automatic fallback to a different physical bus. These options have scripted tests only.
- Windows serial connections use writes with a timeout and skip the extra flush, which can block port closure if a link stalls.
- Ethernet accepts a gateway address and optional port in addition to discovery. The timeout covers connection, activation and ordinary replies. The gateway check asks for entity status and diagnostic power over UDP.
- The Command tab shows the last 100 adapter exchanges and error counters. CAN scan markers and named ECU opens are recorded in the session log. Write Mode allows individual adapter status queries. Free-form changes to framing and raw bus traffic remain excluded from this input.

### Development logs

Diagally adds `scan-events.jsonl` beside the unchanged ddt4all traces on real
connections. Each line is a local JSON object. Schema 1 records the UTC finish
time, connection ID and operation. Connection events include the package version
and the Git revision when built with `GITHUB_SHA`. Group reads by connection and
generation. A reconnect can mean a different vehicle. The ID never identifies
a vehicle across connections.

Measured reads include elapsed milliseconds, outcome and selected results.
An `ok` outcome means the worker returned a result. Check individual service
statuses, fault list completeness, identification counts, inspection coverage
and requested versus returned signal IDs for gaps. Discovery records progress,
short alphanumeric project codes, match quality and CAN routes. Cancelled scans
discard their inventory. These records describe worker outcomes, independently
of the screen and saved report history.

Identification includes the time to the first usable result (`first_result_ms`,
null if none) and the time to finish (`total_ms`). Both include the wait for
the worker. A keep-alive that ends the connection records `communication_lost`
against the generation that lost contact.

ELM counters include diagnostic requests, service 01 and UDS F4 attempts,
negative responses, pending timeouts and adapter errors. The `no_data_ms`
counter includes time spent waiting on silent discovery probes. These counts
can include intermediate failures that were recovered. Ethernet has no ELM
counters. To compare recent sample timings on Windows, run this in the log folder.

```powershell
Get-Content -LiteralPath scan-events.jsonl -Tail 500 |
    ConvertFrom-Json |
    Where-Object operation -eq sample |
    Select-Object utc, connection, generation, elapsed_ms, outcome -ExpandProperty adapter
```

The new file omits VIN values, part numbers, fault text, sensor values and raw
traffic. The original traces can contain identifying data. At the next connection
after 20 MiB, the event log rolls over to `scan-events.previous.jsonl`, keeping
one previous file. A log failure does not interrupt diagnostics.

## Adapter omissions

- The custom USB-CAN device and J2534 backends. The Derlek preset configures a serial connection only.
- On a compatible STN the Live screen can switch lines. The selection applies to the adapter until changed. Switching discards the open ECU, confirmed speed, scan, sample generation and fault-clear approvals even on setup failure. Select the ECU again on the new line. There is no automatic switching when a saved layout opens.

## Session omissions (scanning, screens, faults)

- **Scanning:**
  - CAN lines beyond the primary and second STN bus
  - ISO 9141 targets now use the diagnostic address for 5-baud initialization and a `21 80` identification read without a session start. Other identification formats and alternate scan wake-up addresses are still missing.
- **Adapter commands:** unchecked manual commands remain intentionally excluded.
- **Simulation mode:** Demo reads custom request/reply pairs for identification and live values. A manual definition without an identity can supply values without inventing an identity. Demo uses synthetic data instead of bundling vehicle records from ddt4all.

## App omissions

Live uses the supplied layout colours automatically. Settings stores the refresh delay from 100 to 2000 ms. Pick a language in the top right before connecting or in Settings after connecting. The main controls have partial translations in 15 languages. Untranslated text, including most readings, uses English (see [translating.md](translating.md)).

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
- **Finding cars:** identification broadcasts cover the preferred network and link-local interfaces. Enter a host and optional port to override discovery. TLS verifies the supplied hostname using the system trust store and never retries in plain text. Discovery and optional gateway status checks use UDP.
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
- **ISO8** Short service 33 reads are allowed on ISO8. Other protocols retain the Write Mode requirement for service 33.
- **J2534** The PassThru adapter backend added in ddt4all v3.1.8 is outside the current adapter set.
- **Scan results:** a scan also lists ECUs that answer but have no definition in the database. ddt4all only logs them.
- **Shared CAN addresses** On a physical CAN connection, discovery reuses identification for addresses with the same transmit and receive IDs. General reports use the best match once. System checks consider all addresses and definition names for each role, then read one compatible definition per route. The editor and saved scans keep all addresses. Simulated and Ethernet targets remain distinct.
- **Repeat scans** When both session requests got no data at normal timing, a plain ELM with default timing can try that route with a 128 ms wait on the next scan. This requires a known bus speed and a unit already identified on this scan. A slow unit that wakes up may be missed on that pass. The next scan uses normal timing again. Cancellation, changing projects and reconnecting discard the timing hints.
- **Cancellation.** Diagally finishes the current address before stopping discovery and discards the unfinished inventory. Cancelling an Overview scan skips the remaining checks and leaves scan history unchanged.
- **Closest matches:** ECUs a scan didn't identify exactly can be matched by testing. diagally tries every definition in the database for the ECU's address and bus, sending only its reads (21 and 22). It keeps the definition whose reads the ECU answers the largest share of, and stops at one it answers in full. The search can be cancelled: ECUs searched in full keep their match. ddt4all has no such search.
- **CAN scan routes** Diagally keeps the CAN IDs that reached each ECU, including vehicle project overrides, when opening its definition or reconnecting to it. Saved scans include the route when known.
- **CAN speed** Auto starts at 500 kbit/s. Two CAN transmission errors trigger a 250 kbit/s probe. Silence at that point allows another provisional attempt. A matching reply confirms the speed for the connection. Other probe failures discard the provisional speed. Fixed 250 and 500 kbit/s overrides take priority over ECU file metadata, including the 10400 placeholder.
- **Tester present:** if an ECU refuses its definition's tester present as an unsupported sub-function (3E 01 to a UDS ECU), diagally sends the standard 3E 00 from then on. ddt4all keeps sending the refused one, and the ECU's session can lapse.
- **Lost contact** Three consecutive keep-alive failures clear the live inventory and stop further keep-alives. CAN and bus errors count immediately. Silence counts only if the unit previously answered a keep-alive, since some units suppress replies.
- **Changing screens** Live waits for the last read before opening another screen. A mismatched single-identifier read (21 or 22) is retried once, with full reply validation. A failed opening sequence requires an explicit retry. Demo checks sample replies against the requested identifier.
- **Opening screens:** a screen's opening requests ("presend") go out once, when the screen opens. ddt4all sends them on every manual refresh and never in continuous refresh.
- **Buttons:** a button's requests stop at the first one the ECU refuses. ddt4all carries on.
- **Faults refused in the session:** an ECU that refuses a fault read or clear because of its session (codes 7E, 7F) gets it again in the default session (`10 01`). Some UDS ECUs ignore the after-sales session (`10 C0`) and keep their faults to the default one. ddt4all shows the refusal.
- **After reading faults:** screens go back to their own session. ddt4all stays in the after-sales session without noticing (`readDTC` bypasses `currentsession`).
- **ECU files with address 00:** these are CAN message lists, not ECUs, and are refused as ECUs; the CAN sniffer reads them. ddt4all also shows their screens without connecting.

**App**
- **Utilities:** ddt4all's plugins are in sections on the *Utilities* tab of *ECU Edit*, each opening in its own window, as ddt4all's do. Closing a macro's window stops it.
- **ECU plugins** (`crates/plugins`, one module each: UCH, airbag and EPS resets, Megane/Scenic II card programming, ZOE water pump counters):
  - They need a connection, and writes need Write Mode, as everywhere in diagally. ddt4all's plugins write without it.
  - Each loads its ECU definition by name from the database, `.json` or DDT2000 `.xml`. The Clio IV EPS definition isn't in DDT2000 data.
  - They work through the adapter like command macros: the ECU open in the main window is connected again after each action.
  - A reset is offered once a check finds data to reset, except airbag resets, which ddt4all allows at any time.
  - Card programming: the PIN goes out in the order it is worked out, as ddt4all sends it, though its data is little-endian. ddt4all marks the plugin untested.
  - ZOE water pump: the pump timer is read only. ddt4all's reset of it writes 0x40000000, not 0, and what 0 is for that signed 32-bit data is unclear.
  - Clio III EPS writes the VIN with its CRC, as in ddt4all v3.1.9.
- **Read before changes.** A successful ordinary read from that address and route enables changes in Write Mode for this connection. A scan, session setup or saved list alone does not count. Manual and closest matches follow the same rule. Diagally sends no extra identity requests. Standard emissions clearing uses only responders that returned stored or pending fault data. Fault confirmations are single-use and expire after five minutes.
- **Command macros:**
  - Only adapter status queries are allowed as raw lines. Standard emissions reads work on supported physical routes. A macro must select a route and have a successful read from that unit on this connection before making changes. Failed setup, blocked changes or lost synchronization stop the macro.
  - The engine is ddt4all's (`plugins/cmd_macros_lib/cmd_engine.py`, from pyren3's `mod_term.py`), with the same commands and quirks.
  - Macros run in Write Mode only, and refuse reprogramming (programming sessions, transfers), like typed commands.
  - `.txt` definitions such as `init.txt` load from the macro's folder and the one above it, and includes are looked up there. ddt4all loads its own bundled library.
  - ddt4all's bundled macros aren't shipped: their origin and terms are unknown. Its folder can be opened as it is.
  - `init_can` and `init_iso` do nothing: `can500`, `slow` and the like set the adapter up as diagally connects to an ECU.
  - Adapter lines (`at …`, `_…`) go to the adapter as typed, after which it is set up again on the next connection.
  - The open ECU is connected again when a macro ends.
  - Open a folder to select a command file or run one named macro. Selecting a macro runs its definition even if its name matches a built-in command such as `can500`. The usual macro recursion checks and jump rules apply. Command files retain their own command precedence. Optional ELM traffic logging appends to `macros.txt` in the log folder.
- **CAN sniffer** (*Utilities*, ddt4all's `ui/sniffer`, `init_can_sniffer`, `monitor_can_bus`): listens for one frame of a message list and shows its values.
  - 29-bit IDs are listened for as such (`AT SP 7`/`9`, the whole ID in `AT CRA`). ddt4all keeps their last 3 digits as an 11-bit ID.
  - Lists without frames, which only name a bus speed, are left out, and the vehicle's lists come first.
  - 125 kbit/s lists are refused. ddt4all listens to them at 500 kbit/s.
  - Frames shorter than 8 bytes aren't padded with zeros, so values beyond them stay unread. ddt4all pads them.
  - The adapter is busy while it listens: the main window's requests wait until the sniffer stops. Closing its window stops it.
- **Recording:** a Live screen's *Record* button records each reading to a CSV file the user names, in ddt4all's format (`prepare_recording`, `export_record`): `;`-separated, a `Time (ms)` column, then `<data>(<unit>)` per value the screen reads. Rows are written as they come, where ddt4all keeps them in memory until exported. A value with no reading is `N/A` in its own column (ddt4all leaves it out, shifting the row), and fields holding `;`, a quote or a line break are quoted. Leaving the screen ends the recording.
- **Reconnecting:** when the adapter's connection fails (unplugged, say), the app opens it again and reconnects to the open ECU. Reads are retried at once; writes, routines and clears are left for the user to send again. ddt4all reconnects too (`reconnect_elm`).
- **Button notices:** a button's notices can be cancelled. ddt4all only shows them.
- **Original settings.** Diagally offers a local JSON backup for configuration writes (`2E` and `3B`). It reads the same identifier with `22` or `21` and uses the selected unit's definition to decode named values. Unnamed records retain their original payload. Missing named values block a requested backup from authorising the change. A button or opening sequence is backed up together. Plugins and macros prompt per write. Display polling skips configuration writes. Routines, temporary controls, resets and fault clears have no configuration backup. There is no automatic restore.
- **Values on no screen:** Live search lists values missing from the original screens and offers single-field writes with readback. In Write Mode, the Command tab also prepares fixed and multi-field writes from the definition. All declared inputs are required. The bytes are previewed before the usual confirmation. Controls (`2F`, `30`) still include a button to return control.
- **Manual commands:** an open ECU's *Command* tab, in Write Mode only, sends a request typed in hex (ddt4all's "Manual command"). It goes through the session like a screen's request:
  - It is sent in the ECU's session; a typed session start becomes that session, which replaces ddt4all's session selector.
  - Anything but a read or a session start asks for confirmation, showing the bytes.
  - Programming sessions (`10 02`, `10 82`, `10 85`) and transfers (`34` to `37`) are refused, including in session templates and screen actions. Fault clearing requires Write Mode. KWP fault reads (`18`) work outside Write Mode.
- **Text values:** control characters in text values show as `·`.
- **Screens:** Live lists all screens as tabs grouped by category, including generated controls and individual values. Search filters tabs by name, category, field or description without changing the active screen. Arrow keys move focus and Enter activates a tab. Each screen shows a list of values by default with the fixed layout one click away.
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

## ECU database and authoring

- Open a directory containing `json/*.json.targets` or the JSON files directly. Each target list refers to its sibling definition and optional layout. The legacy `diagnotic_version` spelling is accepted. Multiple addresses or protocols in one list produce separate entries sharing a layout. Extra CAN addresses require a scanned route or their own edited IDs.
- DDT2000 import converts vehicle names, CAN addressing overrides, 29-bit preferences and Ethernet identifiers from `vehicles/projects.xml`. CAN scans skip explicitly excluded addresses and use the built-in project table when presence is unknown. Reverse lookup lists every matching address for a request or reply ID.
- The definition editor creates and edits copies, adds identities and read fields, arranges labels, displays, inputs and buttons by dragging or keyboard, and exposes the complete JSON for advanced changes. Export creates new sibling files. Archive conversion with nested GIF graphics is available in the core library. The app uses one picker for archives, DDT2000 lists and user target lists. A source file is never replaced. See [database tools](database-tools.md).
- The data editor exposes request `minbytes` and `deny_sds`, item `ref`, ECU `kw1`/`kw2`, device `dtctype`/`devicedata`, and data `byte`/`binary`/`description`. Live checks minimum reply lengths and searches and displays field descriptions. The editor retains the other flags as metadata. They do not override diagnostic sessions, adapter initialization or display formats.
- Count-based fault reads with a `MoreDTC` input fetch missing records using a byte set to FF. Missing or repeated pages and incomplete results after 50 continuations fail explicitly. No pagination is inferred for UDS service 19.


## Generic CAN diagnostics and dashboards

Trip recordings are stored locally in `vehicle-trips.json` in the app data folder.
Older estimates in `history.json` are excluded from Trip history and CSV exports.

Diagnostics adds a combined HTML and printable report. Overview and Diagnostics reuse the current connection’s completed scan for five minutes, including missing replies. When only individual readings are available, export reads the missing or expired sections. Opening the report never renews the age of a reading. The report uses in-memory results even when saving history is off.
The used car inspection adds a single-pass system profile with a printable and HTML summary of trip length, airbag history, VIN differences and fault records.
It reads the odometer (A6), ignition counter (Mode 09, 08 or 0B) and paired distance and trip counters since fault clearing (31 and D6) where supported. The system reader supplements these with explicitly named readings from the user's definitions. Coverage depends on the installed units and the history they retain.
The inspection compares independent A6 readings, counts warm-ups (30), uses total engine runtime (7F), and reads supply voltage, regeneration intervals, traction battery health, cell voltages and distance since programming (42, 8B, B2/BE, B9, C7). Mode 02 frame zero supplies operating conditions for its recorded code. Scanned units using service 22 can also supply manufacturing and programming dates (F18B and F199). Dates accept year-first ASCII or packed decimal with two-digit years interpreted as 1980–2079. Named readings and fault fields supplement the standard values. The report shows measured differences and leaves cause and severity to the inspector.
Identification reads use ISO 15031-5 Mode 09 over CAN for VIN and calibration information,
then ISO 14229 identifiers for ECU versions and other identification. The report compares
live VINs from the ECUs and the connected Ethernet gateway. Identification starts
reads for up to three seconds. If a reply is still pending after four seconds,
the report uses the fields already received. A VIN from this partial result
is shown as unconfirmed and cannot select a saved vehicle or key scan history.
A retry discards earlier results
in case the vehicle changed. The UDS protocol version uses DID FF00. OEM-specific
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
Discovery uses physical requests to 7E0-7E7 or 18DA10F1 and 18DA18F1.
When neither format provides gauges, it tries service 01 on 7DF with
the receive filter fixed to 7E8. Only single-frame readings are requested,
one PID at a time. The adapter disables automatic flow control and skips
STN pairing on 7DF. The host rejects segmented replies and never sends
a continuation or tester present on this route. This route never supplies
fault or clear targets.
Functional requests with multiple source IDs are still unsupported. The [standard readings](pids.md) on Dashboards and Logs include
values unique to other responders. A source with engine speed is preferred
for shared PIDs. Faults can come from other addresses. Service 01 and
UDS F4 identifiers are checked separately. Conventional services 03, 07 and 0A
are reported individually. When both current-data methods advertise a PID,
a successful UDS fallback becomes the first choice for that PID on that ECU
for this connection. If UDS stops answering, the same sample tries service 01
again. No sensor value is carried over. The read-only 19 02 0C fallback has no verified SAE
format, emissions filter or permanent status. It cannot authorize a clear.
Only conventional service 04 is enabled for confirmed targets in Write Mode.

If neither bitmap answers, a KWP2000 (ISO 14230) read by status (18 00 FF 00)
checks for fault reporting over CAN. Fault scans also try this read when an ECU
has PIDs but no usable OBD or UDS fault service. Refresh checks for newly awake
ECUs and reuses confirmed KWP routing. A positive reply must contain the advertised
number of two-byte codes and their status bytes. The app shows these raw values
per ECU and never uses them to authorize a clear.

If standard OBD and UDS offer no dashboard values, Dashboards tries the
21 00 engine block on a 500 kbit/s KWP engine at 7E0. A single Suzuki
profile detects 146-byte and 210-byte layouts using the reply echo, unused
regions and sensor ranges. Selecting Suzuki manually relaxes the signature
check. Length, echo, RPM and voltage checks still apply. A change in block
length during polling invalidates that sample.

The two layouts share 16 gauge definitions. The [Jimny engine data reference](https://www.bigjimny.com/mediawiki/index.php/ECU_diagnostic_CAN_addresses#ECM_data_block_(21_00)_layout)
documents these sensor positions in the longer block. The shorter block's
RPM and voltage were checked on a Swift. Longer blocks have been replayed
from a Baleno, but the individual readings still need live verification.
An all-FF field is unavailable for that sample and can appear later.

The profile also checks groups 21 01, 03, 04, 05, 06, 51, 82 and 85.
Manual selection can use 21 01 when 21 00 is unavailable. Each connection
keeps its own list of supported readings. A group is polled once per sample
only when a chosen field needs it.

For those groups the decoder accepts only the exact field spans in the
referenced definitions (28, 6, 11, 6, 10, 30, 4 and 2 bytes respectively,
excluding the two-byte echo). Shorter and longer layouts are ignored.
These widths come from the full field definitions, including fields not
displayed in diagally. They still need confirmation with vehicle captures.
Group 01 must have plausible RPM and voltage at discovery. Later FF fields
are omitted individually. A recognized group keeps its gauges selectable
even when their first sample is unavailable. For a shared gauge, discovery
prefers a source with a reading. If neither has a reading, the main block
supplies later samples.
The fault lamp and timers in 21 06 are dashboard readings only. They
never authorize a clear or populate a diagnostic readiness report.
Field references include
[OBDium 2.0](https://github.com/provrb/obdium/tree/v2.0.0) and
[OBDb's Suzuki Baleno definitions](https://github.com/OBDb/Suzuki-Baleno/blob/main/signalsets/v3/default.json)
(CC BY-SA 4.0), adapted to diagally's gauge IDs and units.

Generic OBD over K-line, J1850 and DoIP is unsupported.

## Vehicle profiles

Diagally adds [local vehicle profiles](vehicle-profiles.md) and dashboard choices keyed by a confirmed VIN. The ribbon manages saved cars, their scans and a searchable offline catalogue. The ECU database supplies scan projects. Opening a saved scan restores its project, while a fresh database selection starts with all vehicles and offers a matching project.

Diagally also [compares dated Overview scans](user-guide.md#compare-scans). The webview stores faults, coverage and self-tests in IndexedDB by confirmed live VIN. Offline history requires a selected saved car linked to exactly one VIN. Forgetting a profile hides its history and leaves the scans intact. Demo groups scans by the selected name, make and model. Settings offers a read-only view of unlinked VINs and older shared Demo entries. Historical results never populate the live session.

Individual fault comparisons require matching fingerprints of the live discovery identity, route, line and fault definition. A truncated reply preserves readable records but cannot establish that a previous fault has disappeared.

## Trip stats

Trip recording in Logs runs across screens until stopped or disconnected. It groups daily totals by VIN and exports one car at a time as CSV. Distance and engine runtime come from vehicle counters. App timing and sampled gauge values play no part in totals. Trip history saves timestamped samples for selected values and plots them by day. Each car has its own table. Date filters, sorting and hidden columns only affect the display. ECU screen recording remains separate.
