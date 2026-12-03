# What diagally doesn't port from ddt4all (yet)

diagally is a port of [ddt4all](https://github.com/cedricp/ddt4all). This file lists
everything it leaves out, and every place it deliberately behaves differently, so
nothing is lost by accident. Function names refer to ddt4all's sources:
`core/elm/elm.py` unless another file is named.

## Adapter: STN extras (OBDLink, VLinker, VGate) — to add

These need STN-based adapters, which are common and much faster than plain ELM327
clones. diagally currently drives every adapter as a plain ELM327, which STN chips
also understand.

| Feature | ddt4all | Where it goes in diagally |
|---|---|---|
| **STN detection.** `STI` gives the chip and firmware (`STN1110 v4.2.0`); `STP 53` tests basic STN support. ddt4all only probes on adapter types that can be STN, because some PIC clones misbehave on unknown commands. | `ELM.__init__` | `Elm::init` |
| **UART buffer size**, from the chip: STN1xxx 0x1FF bytes, STN2xxx 0x3FF. Needed by the large-request path below. | `ELM.__init__` (`elm_uart_buffer_size`) | `Elm` field |
| **STPX transmission.** With firmware ≥ 4.20, requests go out as `STPX D:<frames>,R:<n>`. The chip paces consecutive frames by the ECU's flow control, sending a whole block per command. Used instead of `send_can` whenever available. | `send_can_cfc` (`opt_stpx_full`) | an alternative to `Elm::can_request_auto` |
| **Chip-side ISO-TP** (option `opt_caf`, recommended for wireless OBDLink): <br>• **CAN init:** `AT CAF1`, `STCSEGR 1`, `STCSEGT 1` instead of the second `AT CAF0`. <br>• **After addressing:** `STCFCPA <tx>, <rx>`. <br>• **Requests:** `STPX D:<payload>,R:1`. When the command exceeds the UART buffer, `STPX L:<len>,R:1` is sent first, then the data after `DATA>`. | `init_can`, `set_can_addr`, `send_can_cfc_caf` | `Elm::connect_can` (marked there), a third request path |
| **Full fault lists.** With STPX, ddt4all sends `19 02 <mask>` unchanged. Without it, it rewrites the mask to AF because the full list overflows an ELM327 (seen in a real log: `BUFFER FULL` on a 195-byte list). | `send_cmd` | `Elm::mask_fault_reads` |
| **Second CAN line.** For STN adapters rewired for another bus: `STP 53` (11-bit) or `STP 54` (29-bit), `STPBR 500000` or `STPBR 250000`. It probes with `0210C0` and falls back to `AT SP` on `CAN ERROR`. | `set_can_500`, `set_can_250` (`opt_can2`) | `Elm::connect_can` |
| **UART speed switch.** `ST SBR <baud>` after connecting, then reopening the port at that speed. | `change_device_speed` | after `Elm::open_serial` |

## Adapter: other omissions

- **UART speed switch on ELM327:** `ATBRD 45/23/11/8` for 57600, 115200, 230400 and 500000 baud (`change_device_speed`).
- **Adapter types and per-type serial settings:**
  - ddt4all's adapter types: STD_USB, STD_BT, STD_WIFI, OBDLINK, VLINKER, VGATE, ELS27, DERLEK.
  - It saves settings per port (RTS/CTS, DSR/DTR, timeouts) in `core/elm/device_manager.py` and `options.py`.
  - ELS27 V5 also gets `ATSP6`, `ATSH81` at connect.
  - diagally uses one setting for every adapter: 8N1, no flow control.
- **Reply-count cache:** ddt4all can append the expected number of reply frames to a request, so the adapter answers without waiting out its timeout (`l1_cache`). It is off by default (`opt_n1c`).
- **Double bit-rate detection:** when an ECU's bit rate is uncertain, ddt4all tries 250k, sends `0210C0`, and switches to 500k on `CAN ERROR` (`set_can_addr`, `brp`). It can also force the CAN line by choice (`canline`). diagally takes the rate from the ECU file.
- **CAN timeout:**
  - The user option `cantimeout` sends `AT ST`.
  - `set_can_timeout` stretches the timeout, e.g. to 1500 ms while clearing faults (`param_widget.py` `clearDTC`).
- **Pacing and caching:**
  - Per-request delays (`serviceDelay`) and bus-load gaps (`cmd`).
  - Replies cached within one screen refresh (`request`, `rsp_cache`).
- **Logging:** diagally writes `elm_ddt.txt` and `ecu_ddt.txt` in ddt4all's formats, with UTC times. It leaves out:
  - the screen log
  - adapter init (`ATZ`, `ATI`), which runs before the log is attached
  - the `Connect to: [<ECU>]` markers, so `tools/elm_traces.py` cuts no scan cases from diagally's logs
- **Error counters:** frame errors, `BUFFER FULL`, `?`, `NO DATA`, timeouts, RX and CAN errors. diagally only uses frame errors and `BUFFER FULL`, to switch to manual flow control.
- **Closing:** ddt4all sends `ATZ` when it closes the adapter (`ELM.__del__`), and has `ATPC` (`close_protocol`).
- **Not in milestone 1:**
  - CAN sniffer (`init_can_sniffer`, `monitor_can_bus` with `ATMA`)
  - DoIP (`core/doip`)
  - the custom USB-CAN device (`core/usbdevice`)

## Session omissions (scanning, screens, faults)

- **Scanning:**
  - other CAN lines and scanning at 250k (`ecu_scanner.py` `scan`, `canline`)
  - DoIP scanning (`scan_doip`)
  - `ATPC` at the end of a scan
  - ISO 9141 addresses, which ddt4all doesn't scan either
- **Writing to the adapter:** the manual command line, and per-request ELM logging in the UI log.
- **Recording:** recording values over time (`prepare_recording`, `export_record`) and the screen log (`screens.txt`).
- **Simulation mode:** ddt4all's canned replies (`param_widget.py`, `ecu_scanner.py`).

## App omissions

- **Pictures in screens:** labels whose text is `::pic:<file>`, drawn from the database's `graphics/` (`ui/displaymod/label_widget.py`). diagally shows an empty frame.
- **Screen colours:** colours from the layout. diagally uses its own light and dark theme.
- **Refresh settings:** the refresh-rate setting, and the CAN-line choice per screen (`setCanLine`).

## Deliberate differences from ddt4all

**Adapter**
- **Separation time:** ISO-TP separation times F1–F9 mean 100–900 µs, as in ISO 15765-2. ddt4all reads them as 100–900 ms, which is only slower.
- **Speed probing:** speeds the user didn't pick get 1.5 s to answer. ddt4all gives 5 s for `ATZ` and 0.75 s for `ATI`.
- **Connecting:** no bare carriage return is sent, because that repeats the adapter's last command.
- **Manual flow control:** diagally stops asking for consecutive frames that never come. ddt4all loops forever.
- **"Response pending":** every such notice is ignored when the real reply also came. ddt4all drops only the first. On CAN, when only the notice came, diagally keeps the adapter listening with tester presents that want no reply (`3E 80`) until the real reply comes, or the ECU stays silent for 5 s. ddt4all returns the notice, and the reply turns up unread during its next tester present.
- **K-line replies:** adapter notes such as `BUS INIT: ...OK` aren't mixed into the reply bytes.

**Session**
- **Scan results:** a scan also lists ECUs that answer but have no definition in the database. ddt4all only logs them.
- **Closest matches:** ECUs a scan didn't identify exactly can be matched by testing. diagally tries every definition in the database for the ECU's address and bus, sending only its reads (21 and 22). It keeps the definition whose reads the ECU answers the largest share of, and stops at one it answers in full. The search can be cancelled: ECUs searched in full keep their match. ddt4all has no such search.
- **CAN speed:** ECUs are reached at the speed the scan found them at (500 kbit/s), whatever their definition says. ddt4all uses the definition's (250 kbit/s for 250000 or 10400). A closest match from another model can name the wrong speed, and sending at it fills the car's bus with errors.
- **Tester present:** if an ECU refuses its definition's tester present as an unsupported sub-function (3E 01 to a UDS ECU), diagally sends the standard 3E 00 from then on. ddt4all keeps sending the refused one, and the ECU's session can lapse.
- **Opening screens:** a screen's opening requests ("presend") go out once, when the screen opens. ddt4all sends them on every manual refresh and never in continuous refresh.
- **Buttons:** a button's requests stop at the first one the ECU refuses. ddt4all carries on.
- **Faults refused in the session:** an ECU that refuses a fault read or clear because of its session (codes 7E, 7F) gets it again in the default session (`10 01`). Some UDS ECUs ignore the after-sales session (`10 C0`) and keep their faults to the default one. ddt4all shows the refusal.
- **After reading faults:** screens go back to their own session. ddt4all stays in the after-sales session without noticing (`readDTC` bypasses `currentsession`).
- **ECU files with address 00:** these are CAN message lists, not ECUs, and are refused. ddt4all shows their screens without connecting.

**App**
- **Reconnecting:** when the adapter's connection fails (unplugged, say), the app opens it again and reconnects to the open ECU. Reads are retried at once; writes, routines and clears are left for the user to send again. ddt4all reconnects too (`reconnect_elm`).
- **Button notices:** a button's notices can be cancelled. ddt4all only shows them.
- **Text values:** control characters in text values show as `·`.
- **Screens:** shown as a list by default, with ddt4all's fixed layout one click away. In the list, each value has its write box and Send button on its own row. The layout is scaled to fit the window.
- **Empty notices:** a button's empty notices are skipped, as ddt4all does for DDT2000 XML screens. Most notices in real layouts are empty.

**Database**
- **Writes that can't be checked:**
  - Multi-byte little-endian writes are refused: ddt4all's encoder disagrees with its own decoder.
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
  - DDT2000 data as an unzipped folder: only its zip archive is read
  - user-made ECUs (`json/*.json.targets`)
  - converting `vehicles/projects.xml`
  - building `ecu.zip` with its graphics (`core/parameters/helpers.py`)
- **Addressing:** DoIP addressing tables, and finding an address from a CAN ID (ambiguous in the tables).
- **Unused fields:**
  - request `minbytes`, `deny_sds`
  - data item `ref`
  - ECU `kw1`/`kw2`
  - device `dtctype`/`devicedata`
  - data `byte`/`binary`/`description`
- **"MoreDTC" follow-up fault reads:** these never worked in ddt4all (`param_widget.py` `readDTC` sends the Python list's text).
- **Editing:** the data editor, screen designer, JSON export, "Create new ECU" and "Identify ECU".
- **Simulation mode:** canned replies.

## Application features after milestone 1

- the 14 plugins
- recording values to CSV
- the sniffer view
- the manual command line and the session selector
- languages other than English
