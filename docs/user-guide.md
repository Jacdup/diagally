<img src="../app/public/diagally-logo.svg" width="377" alt="Diagally — Car Diagnostics &amp; Health">

# Using diagally

[Get the app](build.md) · [Connect](#connect-a-car) · [Scan](#read-faults-and-save-a-report) · [Record](#watch-and-record-readings) · [Troubleshooting](#troubleshooting)

## Try it without a car

1. Start on **Overview** and select **Demo → Connect**. The light at the top right turns green.
2. Choose **Scan**, then select the **Standard faults** card. Select a code to read its explanation when available.
3. Open **Dashboards** to see simulated readings. Choose **Disconnect** to switch to a real car.

![Demo selected on the connection screen, with the Connect button below](images/connect.png)

Open **Settings → Appearance** to choose the theme, units and language. **Connection** shows the current adapter and refresh delay. To change adapters, disconnect and choose another on the connection screen.

In a narrow window the five screens move to the bottom. Scroll the page above them. Use **Tab** or **Shift+Tab** to move between controls, the arrow keys to change a selected option and **Enter** to activate a button.

Standard fault checks, live gauges and recording work without a database. To scan individual control units, [choose your own ECU database](#check-individual-control-units), including in Demo.

## Connect a car

Park the car, plug the adapter into the diagnostic socket and switch on the ignition. Close other apps using the adapter.

| Connection | What to do |
| --- | --- |
| **USB** | Plug the cable into your computer and choose its port. |
| **Bluetooth** | Pair the adapter in your computer’s settings, then select the port it creates. |
| **Wi-Fi** | Join the adapter’s network. Enter its address and port, for example `192.168.0.10:35000`. |
| **Ethernet** | Select the car or enter its gateway address. Use [control unit scans](#check-individual-control-units). |

On Ubuntu, look for a port such as `/dev/ttyUSB0`, `/dev/ttyACM0` or `/dev/rfcomm0`. If access is denied, check the device permissions with `ls -l /dev/ttyUSB0`, using your port name. If the group is `dialout`, run `sudo usermod -aG dialout "$USER"`, then sign out and back in.

Leave **CAN speed** and **Connection settings → Adapter preset** on **Automatic** where shown. Choose **Connect**. Red means disconnected. Green means the adapter is connected, even if the car has yet to reply.

## Read faults and save a report

1. Choose **Scan** on **Overview**. Connecting alone leaves the scan idle. You can check standard faults without a database. Choose **Scan individual units** to open a database and find other units. Overview includes those units in subsequent checks.
2. Select **Standard faults** to expand a code or **Readiness** to check self-tests. **Not ready** means a self-test is incomplete. Results stay available across screens. Choose **Read again** to refresh.
3. Choose **Save report** on Overview or **Export** in Diagnostics, then **Save HTML** or **Print / Save as PDF**. Check for the vehicle identification number (VIN) before sharing.

Both options reuse a scan completed on this connection less than five minutes ago. To check the car again immediately, choose **Scan again** before exporting. The Diagally version and build number appear below the report title. The table shows the scan and report dates. **Unavailable fault checks** lists the affected control units, checks and response statuses. Switching cars, disconnecting or attempting a diagnostic write clears the readings used for export.

**Cancel** lets the current read finish and stops the remaining checks. A cancelled Overview scan stays out of scan history. A cancelled report cannot be saved. Choose **Back** and start it again. HTML and printed reports include the Diagally logo, even offline. Simulated reports show **Demo** in the heading.

![A scan in progress in a narrow window, with Cancel above the results](images/scan.png)

**0 faults** means the checks returned a complete, empty list. **Unavailable** means the count could not be verified. If a unit returns only part of its fault list, choose **Read again**. Clearing that unit requires a complete list. The adapter can report battery voltage. If it cannot, Overview shows the control unit voltage when available after a scan.

Each reading shows when it was collected. Refreshing readiness leaves the time of the standard fault scan unchanged. Selecting a different vehicle clears the previous units and results.

> [!WARNING]
> Leave **Settings → Advanced → Write Mode** off for normal checks. Changing a setting in the car can disable a vehicle function. Save a report before clearing faults. Clearing emissions codes resets self-tests. Permanent codes remain until the car passes its tests.

### Compare scans

**Scan history** appears only for the selected car. Once the car reports a consistent VIN, confirm the selection with **Choose car → Use car**. Diagally remembers the choice for that VIN. In Demo, select a car to keep its simulated scans separate.

Choose **Scan** on **Overview** before the repair, then **Scan again** afterwards. By default each pass saves a dated entry on this device. Opening a report, reloading a saved car or refreshing one reading leaves the history unchanged.

To pause saving, turn off **Settings → Privacy → Save Overview scans on this device**. This affects future Overview scans, including Demo. Existing scans remain available. Vehicle profiles, logs and trip recording have separate storage.

Open **Scan history** on Overview. To compare scans offline, use **Choose car → Open saved car** first. **Scan history** appears below **Connect** when the saved car is linked to exactly one VIN. Choose the later scan, then the earlier one. **Checks and self-tests** shows what each unit reported on each date.

For older scans without a unique saved car, open **Settings → Privacy → View unlinked scans**. Select a VIN or **Legacy Demo**. This read-only view keeps the original records separate from the selected car.

- **New** means the fault appears only in the later scan. **Recurring** means the unit reported it both times, even if its status changed.
- **Resolved** means the check succeeded and the code was absent. It does not prove the repair will last.
- **Indeterminate** means the scans cannot establish whether the fault is still present. Check for a missing unit, an incomplete reply or a changed match. For individual units, run **Scan individual units** on each connection before scanning on Overview. A saved car alone cannot confirm which unit is installed.

### Save settings before a change

In **ECU Edit**, open the unit and wait for a live value or read its faults. Once a read succeeds, you can make changes in **Write Mode** on that connection. This also works in Demo and with a manually chosen definition. Check the readings before you proceed. Different versions of a unit can return the same data.

Diagally offers **Save backup** before a configuration change. Choose a new file name. Diagally reads the current settings even if the screen shows an older value. Keep the adapter connected to the same vehicle throughout. Diagally does not check the vehicle’s identity again.

Open the JSON file in a text editor to see the control unit, time in UTC, original values and their stored bytes. Each record has a number so you can tell unnamed settings apart. A missing reading appears as `null`. The file includes connection details and may include a fingerprint derived from a VIN already read from the unit. Keep it private because the fingerprint and settings can identify the car. Diagally cannot restore it automatically.

If a reading is incomplete, saving fails or you cancel the file picker, the change stops. **Try again** reads the settings again. **Cancel** leaves the pending change unsent. **Change without backup** skips saving for that change. A macro or plugin can ask separately for each change. Cancelling a later one leaves earlier changes in place.

## Choose your vehicle

Select **Choose car** beside **Settings** on the ribbon from any screen. Search for the make, then search its models. Choose **Use car**. The selected name appears under the adapter details. If you scan first on **Overview**, Diagally may suggest a make or model.

The same ribbon dialog manages saved cars.

- **Save car** stores the make, model and any scanned ECUs on this device. Give the car a name to distinguish two of the same model. Saving without a scan keeps any units already saved under that name.
- **Open saved car** searches by name, make or model. Opening a scan restores its project and units using your ECU database. If you picked the car before connecting, the units load on connection.
- **Edit car** changes the selected saved car's details without replacing its scan. Older saved cars can be opened and given a make and model here.
- **Forget vehicle** clears the current choice and its confirmed VIN preferences. The saved car stays available to open again.

Diagally remembers confirmed choices and gauges automatically only with a consistent live VIN. In Demo or without a reliable VIN, use **Save car** and reopen it manually. A profile never permits changes to a control unit.

**Dashboards → Add value** suggests readings the car supports. Each confirmed VIN keeps its own gauges. When you open an ECU database, a matching vehicle may appear beside the list. Choose it or select another entry before scanning. [How vehicle suggestions work](vehicle-profiles.md)

## Watch and record readings

![Example gauges showing speed, engine speed, coolant temperature, fuel, intake air and battery voltage](images/dashboard.png)

- **Dashboards** — Choose **Add value**, search for a reading and select it. Switch between **Instruments** and **Digital**.
- **Logs** — Choose readings separately here. Select a value under **Now** for a live graph.
- A dash means a reading is unavailable. A zero is a measured value.
- **Start Recording** continues across screens. Choose **Stop Recording** before disconnecting.

### Browse recorded trips

Expand a car under **Trip history**. Its table contains daily totals and the readings recorded for that car. Select a column heading to sort, then select it again to reverse the order. **Filter dates** accepts part of a displayed date or a year and month such as `2026-11`.

Use **Columns** to hide or show readings and totals. Diagally remembers these choices across cars and restarts. In a narrow window, scroll the table sideways or focus it and use the arrow keys. Select a reading to see its graph. **Export CSV** includes all days and readings for that car, even when filtered or hidden. Demo trips disappear when you close the app.

![Live readings above a separate trip table with date filtering, sortable headings and column choices](images/trips.png)

<details>
<summary>How trip totals work</summary>

Without a reliable VIN, each connection stays separate. Distance uses the odometer or the distance counter since the last fault clear. Average speed includes idle time. Short trips may be rounded. A dash means a value is unavailable.

</details>

## Check individual control units

A control unit (ECU) manages part of the car, such as the engine. You supply the file that describes your car’s units.

1. Open **ECU Edit → Vehicle Config → Choose…**. Select your `ecu.zip`, a DDT2000 ZIP or `ecus/eculist.xml` in a DDT2000 folder.
2. Select your model under **Vehicle** and choose **Scan**. The counter shows how many addresses have been tried. Cancelling discards the unfinished list. If you cancel **Find closest matches**, completed matches stay available. Open an identified unit for **Live**, **Faults** or **Info**.
3. In **Diagnostics**, open **ECU faults** to check matched units. For experimental, read-only checks across ECUs, open **System checks**, select a system and choose **Start check**. Scan units before exporting to include them in a report.

## Troubleshooting

| Problem | Try this |
| --- | --- |
| No port appears | Reconnect the cable or pair Bluetooth again. Choose **Look again**. Bluetooth must provide a serial port. |
| Connection failed | Close other apps using the adapter. Check the port or network address and choose **Connect** again. |
| Adapter reconnected | Check the result of the last action before repeating it. Scan again to refresh the readings. |
| Connected but no readings | Check the ignition and adapter selection. Standard fault scans, gauges and trip recording need a CAN connection. |
| Missing control unit | Check the vehicle and database, then **Scan again**. Some units may not respond. |
| No dashboard values | If a manufacturer list appears, choose the make and select **Load gauges**. For compatible Suzuki cars, use **500 kbit/s** and choose **Suzuki** if prompted. Check the readings against the car’s instruments. |
| Cannot change a setting or clear an individual unit’s faults | Turn on Write Mode and read data from that unit on this connection. A new connection needs a new reading. Read the faults again if the confirmation has expired. |
| Cannot clear emissions faults | Choose **Read again** and confirm which units to clear. Only units that returned stored or pending fault data can be cleared. |

[Back to the overview](../README.md)
