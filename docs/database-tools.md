# Database tools

Choose **Demo**, connect and open **ECU Edit** to work without a vehicle. Keep a separate working folder for each database. Never distribute vehicle or ECU data without permission.

## Create a definition

1. Select the **Definition editor** tab. Enter the ECU name, group, diagnostic address and connection. For CAN, enter the request and response identifiers as hex digits.
2. Under **Identification**, add a diagnostic version, supplier, software and version. Include a project code to associate the definition with a vehicle. With a database open, **Identify ECU** compares those fields with its index. **Look up CAN ID** accepts a request or reply ID. If several addresses match, choose the correct address from the vehicle documentation.
3. Open **Screen designer**. Choose a screen or enter a new name. Give the reading a unique name, a read request, the first byte of the value in the positive reply (counting from 1), a bit width and a unit. Set the position in pixels. **Add reading** adds a numeric value, its request and a display.
4. Drag labels, readings, inputs and buttons in the preview. Use arrow keys to move a selection one pixel or enter its position and size. **Selected item** also reaches objects hidden behind others. Use **Definition and layout** to edit scaling, labels, inputs and other fields. Raw layout coordinates use eighths of a pixel. Apply changes to preview them.
5. **Export JSON** writes the definition, a `.targets` file and the layout if present. Choose a fresh filename ending in `.json`. Return to **Vehicle Config**, choose the database file and select the exported `.json.targets` file to load definitions in that folder.

The editor works on a copy. Switching screens or opening another database keeps the current draft in memory. The list of definitions follows the open database. Export the draft before closing the app.

A new definition with no identification records can be chosen manually. To simulate a matching ECU, include at least one identity and use a numeric diagnostic version.

Use **Data editor** to search by reading, request or component name. Adjust scale and unit, edit descriptions, mark reference fields and set the minimum reply length. A field description appears when you hover over its name in Live. You can also search by description.

A shared target list opens as separate entries for each address and protocol. Export writes the selected entry. Archive conversion includes them all. For additional CAN addresses, scan first or enter the correct request and reply IDs in a separate copy. The original target's IDs are specific to that address.

## Simulate replies

Add a `simulation` object inside `definition`. Keys are uppercase request hex without spaces. Values are the entire reply as hex or an empty string for no reply. For example, a synthetic reading can use `"simulation": {"2101": "61 01 2A"}`. Demo checks exact matches before using the usual generated response. These overrides do not apply to hardware.

## Database formats

The database picker accepts an existing `ecu.zip`, a DDT2000 `ecus/eculist.xml` or an exported `.json.targets` file. No archive conversion is needed to use these files.
