use super::*;

/// A small ECU file in DDT2000's format, written for these tests.
pub(in crate::db) const ECU: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<?xml-stylesheet type="text/xsl" href="DDTECUPreview.xsl"?>
<xml xmlns:ddt="http://www-diag.renault.com/2002/ECU">
<Generator name="DDT2000 XML library" version="2.2.0.0"/>
<ddt:Target Name="Test ECU" xmlns="http://www-diag.renault.com/2002/ECU" xmlns:ds="http://www-diag.renault.com/2002/screens" group="TEST" href="test.xml"><Description><![CDATA[<b>Not</b> a tag]]></Description>
<Projects xmlns=""><x84/><X95/></Projects>
<Function Name="UCH" Address="38" Type=""/>
<CAN BaudRate="500000" Multipoint="1">
<SendId><CANId Value="1861"/></SendId><ReceiveId><CANId Value="1893"/></ReceiveId>
</CAN>
<AutoIdents>
<AutoIdent DiagVersion="8" Supplier="CONTI" Soft="1426" Version="1000"/>
<AutoIdent DiagVersion="8" Supplier="CONTI" Soft="1427" Version="1000"/></AutoIdents>
<Datas>
<Data Name="Speed">
<Comment><![CDATA[Vehicle <i>speed</i>]]></Comment>
<Bits count="16" signed="1">
<Scaled Unit="km/h" Step=" .01" Offset="-40" DivideBy="2" Format="0.0"/>
</Bits>
</Data>
<Data Name="Mode">
<Bits count="2"/>
<List><Item Value="0" Text="Off"/><Item Value="1" Text="On"/></List>
</Data>
<Data Name="VIN"><Bytes count="17" ascii="1"/></Data>
<Data Name="Half"><Bytes count="0,5"/></Data>
</Datas>
<Requests Endian="Big">
<Request Name="ReadSpeed">
<DenyAccess><NoSDS/><Plant/></DenyAccess>
<ShiftBytesCount>2</ShiftBytesCount>
<ReplyBytes>61 01 00 00</ReplyBytes>
<Sent><SentBytes>2101</SentBytes></Sent>
<Received MinBytes="4"><DataItem Name="Speed" FirstByte="3"/><DataItem Name="Mode" FirstByte="5" BitOffset="6" Ref="1" Endian="Little"/></Received>
</Request>
<Request Name="WriteMode">
<ManuelSend/>
<Sent><SentBytes>3B0100</SentBytes><DataItem Name="Mode" FirstByte="3"/></Sent>
<Received MinBytes="2"/>
</Request>
<Request Name="ReadSpeed"><Sent><SentBytes>2102</SentBytes></Sent></Request>
</Requests>
<Devices>
<Device Name="Speed sensor" DTC="4660" Type="1"><DeviceData Name="Speed" FailureFlag="1"/></Device>
</Devices>
<Categories>
<Category Name="Main">
<Screen Name="Speed" Width="9000" Height="6000" Color="16777215">
<Send Delay="0" RequestName="ReadSpeed"/>
<Label Text="Speed" Color="-2147483633" Alignment="1"><Rectangle Left="120" Top="240" Width="2400.5" Height="300"/><Font Name="Arial" Size="8,25" Bold="1" Italic="0" Color="255"/></Label>
<Display DataName="Speed" RequestName="ReadSpeed" Width="1200" Color="15724527"><Rectangle Left="120" Top="600" Width="3000" Height="300"/><Font Name="Arial" Size="10" Bold="0" Italic="0"/></Display>
<Button Text="Set"><Rectangle Left="0" Top="0" Width="900" Height="300"/><Font Name="Arial" Size="8" Bold="0" Italic="0"/><Message Text="Sure?"/><Send Delay="100" RequestName="WriteMode"/></Button>
<Button Text="Set"><Rectangle Left="0" Top="400" Width="900" Height="300"/><Font Name="Arial" Size="8" Bold="0" Italic="0"/></Button>
<Input DataName="Mode" RequestName="WriteMode" Width="0"><Rectangle Left="6000" Top="600" Width="2000" Height="300"/><Font Name="Arial" Size="10" Bold="0" Italic="0"/></Input>
</Screen>
</Category>
</Categories>
</ddt:Target>
</xml>"#;

#[test]
fn converts_an_ecu_file_like_ddt4all() {
    let ecu = ecu(ECU).unwrap();
    assert_eq!(ecu["ecuname"], "Test ECU");
    assert_eq!(
        ecu["obd"],
        json!({"protocol": "CAN", "send_id": "745", "recv_id": "765", "baudrate": 500000,
               "funcaddr": "26", "funcname": "UCH"})
    );
    assert_eq!(ecu["endian"], "Big");
    assert_eq!(
        ecu["data"]["Speed"],
        json!({"bitscount": 16, "bytescount": 2, "scaled": true, "signed": true, "step": 0.01,
               "offset": -40.0, "divideby": 2.0, "format": "0.0", "unit": "km/h",
               "comment": "Vehicle speed"})
    );
    assert_eq!(
        ecu["data"]["Mode"],
        json!({"bitscount": 2, "lists": {"0": "Off", "1": "On"}})
    );
    assert_eq!(
        ecu["data"]["VIN"],
        json!({"bitscount": 136, "bytescount": 17, "byte": true, "bytesascii": true})
    );
    assert_eq!(ecu["data"]["Half"], json!({"bitscount": 4, "byte": true}));
    // The second ReadSpeed replaces the first, in its place.
    let requests = ecu["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0],
        json!({"name": "ReadSpeed", "sentbytes": "2102", "deny_sds": []})
    );
    assert_eq!(
        requests[1],
        json!({"name": "WriteMode", "sentbytes": "3B0100", "manualsend": true, "minbytes": 2,
               "deny_sds": [], "sendbyte_dataitems": {"Mode": {"firstbyte": 3}}})
    );
    assert_eq!(
        ecu["devices"],
        json!([{"name": "Speed sensor", "dtc": 4660, "dtctype": 1, "devicedata": {"Speed": "1"}}])
    );
    // What diagally reads from it.
    let file: crate::db::EcuFile = serde_json::from_value(ecu).unwrap();
    assert_eq!(file.obd.send_id, "745");
}

#[test]
fn keeps_reading_descriptions_for_the_live_screen() {
    let source = ECU.replace(
        "<Bits count=\"2\"/>",
        "<Description>Current mode</Description><Bits count=\"2\"/>",
    );
    let file: crate::db::EcuFile = serde_json::from_value(ecu(&source).unwrap()).unwrap();
    assert_eq!(file.data["Mode"].description, "Current mode");
}

#[test]
fn reads_a_request_in_full() {
    let text = ECU.replace(
        r#"<Request Name="ReadSpeed"><Sent><SentBytes>2102</SentBytes></Sent></Request>"#,
        "",
    );
    let ecu = ecu(&text).unwrap();
    assert_eq!(
        ecu["requests"][0],
        json!({"name": "ReadSpeed", "minbytes": 4, "shiftbytescount": 2, "replybytes": "61 01 00 00",
               "sentbytes": "2101", "deny_sds": ["nosds", "plant"],
               "receivebyte_dataitems": {"Speed": {"firstbyte": 3},
                   "Mode": {"firstbyte": 5, "bitoffset": 6, "ref": true, "endian": "Little"}}})
    );
}

#[test]
fn converts_screens_like_ddt4all() {
    let layout = layout(ECU).unwrap().unwrap();
    assert_eq!(layout["categories"], json!({"Main": ["Speed"]}));
    let screen = &layout["screens"]["Speed"];
    assert_eq!(
        (&screen["width"], &screen["color"]),
        (&json!(9000), &json!("rgb(255,255,255)"))
    );
    assert_eq!(
        screen["presend"],
        json!([{"Delay": "0", "RequestName": "ReadSpeed"}])
    );
    assert_eq!(
        screen["labels"][0],
        json!({"text": "Speed", "color": "rgb(15,0,0)", "alignment": "1", "fontcolor": "rgb(255,0,0)",
               "bbox": {"left": 120, "top": 240, "width": 2400, "height": 300},
               "font": {"name": "Arial", "size": 8.25, "bold": "1", "italic": "0"}})
    );
    assert_eq!(screen["displays"][0]["fontcolor"], "rgb(170,170,170)");
    assert_eq!(screen["buttons"][0]["uniquename"], "Set_0");
    assert_eq!(
        screen["buttons"][0]["send"],
        json!([{"Delay": "100", "RequestName": "WriteMode"}])
    );
    assert_eq!(screen["buttons"][1]["uniquename"], "Set_1");
    assert!(screen["buttons"][1].get("send").is_none());
    assert_eq!(screen["inputs"][0]["color"], "rgb(170,170,170)");
    // What diagally reads from it.
    let layout: crate::db::Layout = serde_json::from_value(layout).unwrap();
    assert_eq!(layout.screens["Speed"].buttons.len(), 2);
}

#[test]
fn indexes_an_ecu_from_its_header_alone() {
    let header = header(ECU.as_bytes()).unwrap();
    assert!(header.ends_with("</ddt:Target></xml>"));
    let entry = entry(&header).unwrap();
    assert_eq!(
        entry,
        json!({"address": "26", "group": "UCH", "protocol": "CAN", "projects": ["x84", "X95"],
               "ecuname": "Test ECU", "autoidents": [
                   {"diagnostic_version": "8", "supplier_code": "CONTI", "soft_version": "1426", "version": "1000"},
                   {"diagnostic_version": "8", "supplier_code": "CONTI", "soft_version": "1427", "version": "1000"}]})
    );
    assert!(super::header(b"<xml><ddt:Target Name=\"cut short\">").is_none());
}

#[test]
fn reads_k_line_ecus() {
    let can = r#"<CAN BaudRate="500000" Multipoint="1">
<SendId><CANId Value="1861"/></SendId><ReceiveId><CANId Value="1893"/></ReceiveId>
</CAN>"#;
    let fast = ECU.replace(
        can,
        r#"<K><KWP><FastInit><KW1 Value="208"/><KW2 Value="143"/></FastInit></KWP></K>"#,
    );
    assert_eq!(
        ecu(&fast).unwrap()["obd"],
        json!({"protocol": "KWP2000", "fastinit": true, "funcaddr": "26", "funcname": "UCH",
               "kw1": "D0", "kw2": "8F"})
    );
    let iso = ECU.replace(
        can,
        r#"<K><ISO8><KW1 Value="8"/><KW2 Value="8"/></ISO8></K>"#,
    );
    assert_eq!(
        ecu(&iso).unwrap()["obd"],
        json!({"protocol": "ISO8", "funcaddr": "26", "funcname": "UCH", "kw1": "8", "kw2": "8"})
    );
}

#[test]
fn decodes_windows_1252_files() {
    let bytes =
        b"<?xml version=\"1.0\" encoding=\"windows-1252\"?>\n<ecus Comment=\"Fran\xe7ais \x80\"/>";
    let text = decode(bytes);
    assert!(text.contains("Français €"));
    let doc = Document::parse(&text).unwrap();
    assert_eq!(doc.root_element().attribute("Comment"), Some("Français €"));
    assert_eq!(decode("\u{FEFF}<a>é</a>".as_bytes()), "<a>é</a>");
}

#[test]
fn removes_tags_like_ddt4all() {
    assert_eq!(without_tags("a <b>bold</b> c"), "a bold c");
    assert_eq!(without_tags("x < 3 and y > 2"), "x  2");
    assert_eq!(without_tags("open <\nclosed>"), "open <\nclosed>");
}
