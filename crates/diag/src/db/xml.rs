//! DDT2000's XML database, read the way ddt4all converts it to ecu.zip
//! (`parameters/helpers.py` `zipConvertXML`): each ECU file becomes the JSON
//! definition (`EcuFile.dumpJson`), layout (`dumpDOC`) and index entry
//! (`dump_idents`) that ecu.zip holds, so the JSON loaders read both formats.
//! Where ddt4all would stop with an error on a malformed file, this reads the
//! value as missing instead.

use roxmltree::{Document, Node};
use serde_json::{Map, Value, json};

/// The text of an XML file. DDT2000 files are UTF-8, or windows-1252 when their
/// declaration says so.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let declaration = &bytes[..bytes.iter().position(|&b| b == b'>').unwrap_or(0)];
    let declared = String::from_utf8_lossy(declaration).to_ascii_lowercase();
    if declared.contains("windows-1252") || declared.contains("iso-8859-1") {
        bytes.iter().map(|&b| windows_1252(b)).collect()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// The start of an ECU file, up to its data, closed into a document of its own:
/// the header an index entry comes from, without parsing megabytes of data.
/// `None` unless `start` reaches the data.
pub fn header(start: &[u8]) -> Option<String> {
    let cut = start.windows(7).position(|w| {
        w.starts_with(b"<Datas") && matches!(w[6], b' ' | b'>' | b'/' | b'\r' | b'\n' | b'\t')
    })?;
    let text = decode(&start[..cut]);
    // The root element, then the ECU's Target element inside it, are still open.
    let mut tags = text.split('<').skip(1).filter_map(|tag| {
        let name: &str = tag
            .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .next()?;
        (!name.is_empty() && !name.starts_with(['?', '!'])).then_some(name)
    });
    let root = tags.next()?;
    let target = tags.find(|name| local(name) == "Target")?;
    Some(format!("{text}</{target}></{root}>"))
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The index entry for an ECU file (db.json's `dump_idents`), from its header.
pub fn entry(header: &str) -> Result<Value, roxmltree::Error> {
    let doc = Document::parse(header)?;
    let target = Target::read(doc.root_element());
    Ok(json!({
        "address": target.funcaddr,
        "group": target.funcname,
        "protocol": target.protocol,
        "projects": target.projects,
        "ecuname": target.ecuname,
        "autoidents": target.autoidents.iter().map(|[diag, supplier, soft, version]| json!({
            "diagnostic_version": diag,
            "supplier_code": supplier,
            "soft_version": soft,
            "version": version,
        })).collect::<Vec<_>>(),
    }))
}

/// An ECU file's definition, as ddt4all's `dumpJson` writes it.
pub fn ecu(text: &str) -> Result<Value, roxmltree::Error> {
    let doc = Document::parse(text)?;
    let root = doc.root_element();
    let target = Target::read(root);
    let mut obd = Map::new();
    obd.insert("protocol".into(), json!(target.protocol));
    if target.protocol.eq_ignore_ascii_case("CAN") {
        obd.insert("send_id".into(), json!(target.send_id));
        obd.insert("recv_id".into(), json!(target.recv_id));
        obd.insert("baudrate".into(), json!(target.baudrate));
    }
    if target.protocol.eq_ignore_ascii_case("KWP2000") {
        obd.insert("fastinit".into(), json!(target.fastinit));
    }
    obd.insert("funcaddr".into(), json!(target.funcaddr));
    obd.insert("funcname".into(), json!(target.funcname));
    for (key, value) in [("kw1", &target.kw1), ("kw2", &target.kw2)] {
        if !value.is_empty() {
            obd.insert(key.into(), json!(value));
        }
    }

    let mut devices = Ordered::default();
    for device in descendants(root, "Device") {
        devices.insert(attr(device, "Name").to_owned(), self::device(device));
    }
    let (mut endian, mut requests, mut data) = (String::new(), Ordered::default(), Map::new());
    for requests_tag in descendants(root, "Requests") {
        if !attr(requests_tag, "Endian").is_empty() {
            endian = attr(requests_tag, "Endian").to_owned();
        }
        for request in descendants(requests_tag, "Request") {
            requests.insert(attr(request, "Name").to_owned(), self::request(request));
        }
        for item in descendants(root, "Data") {
            data.insert(attr(item, "Name").to_owned(), self::data(item));
        }
    }

    let mut ecu = Map::new();
    let autoidents: Vec<Value> = target
        .autoidents
        .iter()
        .map(|[diag, supplier, soft, version]| {
            json!({"diagversion": diag, "supplier": supplier, "soft": soft, "version": version})
        })
        .collect();
    ecu.insert("autoidents".into(), autoidents.into());
    ecu.insert("ecuname".into(), json!(target.ecuname));
    ecu.insert("obd".into(), obd.into());
    ecu.insert("data".into(), data.into());
    ecu.insert("requests".into(), requests.values().into());
    ecu.insert("devices".into(), devices.values().into());
    if !endian.is_empty() {
        ecu.insert("endian".into(), endian.into());
    }
    Ok(ecu.into())
}

/// An ECU file's screens, as ddt4all's `dumpDOC` writes them; `None` without a
/// Target, where ddt4all skips the file.
pub fn layout(text: &str) -> Result<Option<Value>, roxmltree::Error> {
    let doc = Document::parse(text)?;
    let Some(target) = children(doc.root_element(), "Target").next() else {
        return Ok(None);
    };
    let mut categories = Ordered::default();
    let mut screens = Ordered::default();
    for category in children(target, "Categories").flat_map(|c| children(c, "Category")) {
        let names: Vec<Value> = children(category, "Screen")
            .map(|screen| {
                screens.insert(attr(screen, "Name").to_owned(), screen);
                json!(attr(screen, "Name"))
            })
            .collect();
        // A category named twice keeps its place and its last screens, as in ddt4all.
        categories.insert(attr(category, "Name").to_owned(), Value::from(names));
    }
    let screens: Map<String, Value> = screens
        .entries
        .into_iter()
        .map(|(name, screen)| (name, self::screen(screen)))
        .collect();
    Ok(Some(json!({
        "screens": screens,
        "categories": categories.entries.into_iter().collect::<Map<_, _>>(),
    })))
}

/// The ECU's description in its Target element (ddt4all `EcuFile` XML branch).
struct Target {
    ecuname: String,
    /// Diagnostic version, supplier, software and version.
    autoidents: Vec<[String; 4]>,
    projects: Vec<String>,
    funcaddr: String,
    funcname: String,
    protocol: String,
    send_id: String,
    recv_id: String,
    baudrate: i64,
    fastinit: bool,
    kw1: String,
    kw2: String,
}

impl Target {
    fn read(root: Node) -> Self {
        let mut target = Self {
            ecuname: String::new(),
            autoidents: Vec::new(),
            projects: Vec::new(),
            funcaddr: "00".into(),
            funcname: String::new(),
            protocol: String::new(),
            send_id: "00".into(),
            recv_id: "00".into(),
            baudrate: 0,
            fastinit: false,
            kw1: String::new(),
            kw2: String::new(),
        };
        let Some(node) = children(root, "Target").next() else {
            return target;
        };
        target.ecuname = attr(node, "Name").to_owned();
        if let Some(idents) = children(node, "AutoIdents").next() {
            target.autoidents = children(idents, "AutoIdent")
                .map(|ai| {
                    ["DiagVersion", "Supplier", "Soft", "Version"].map(|a| attr(ai, a).to_owned())
                })
                .collect();
        }
        if let Some(projects) = children(node, "Projects").next() {
            target.projects = projects
                .children()
                .filter(Node::is_element)
                .map(|p| p.tag_name().name().to_owned())
                .collect();
        }
        if let Some(function) = children(node, "Function").next() {
            target.funcaddr = format!("{:02X}", int(attr(function, "Address")));
            target.funcname = attr(function, "Name").to_owned();
        }
        if let Some(can) = children(node, "CAN").next() {
            target.protocol = "CAN".into();
            target.baudrate = int(attr(can, "BaudRate"));
            let id = |tag| {
                children(can, tag)
                    .next()
                    .and_then(|ids| children(ids, "CANId").next())
                    .map(|id| format!("{:X}", int(attr(id, "Value"))))
            };
            if let Some(send) = id("SendId") {
                target.send_id = send;
            }
            if let Some(receive) = id("ReceiveId") {
                target.recv_id = receive;
            }
        }
        if let Some(k) = children(node, "K").next() {
            let keywords = |parent: Option<Node>| {
                let word = |tag| {
                    parent
                        .and_then(|p| children(p, tag).next())
                        .map(|kw| format!("{:X}", int(attr(kw, "Value"))))
                        .unwrap_or_default()
                };
                (word("KW1"), word("KW2"))
            };
            if let Some(kwp) = children(k, "KWP").next() {
                target.protocol = "KWP2000".into();
                let fast = children(kwp, "FastInit").next();
                target.fastinit = fast.is_some();
                let init = fast.or_else(|| children(kwp, "ISO8").next());
                (target.kw1, target.kw2) = keywords(init);
            } else if let Some(iso8) = children(k, "ISO8").next() {
                target.fastinit = false;
                target.protocol = "ISO8".into();
                (target.kw1, target.kw2) = keywords(Some(iso8));
            }
        }
        target
    }
}

fn device(device: Node) -> Value {
    let mut data = Map::new();
    for item in descendants(device, "DeviceData") {
        data.insert(attr(item, "Name").into(), attr(item, "FailureFlag").into());
    }
    let number = |name| match attr(device, name) {
        "" => 0,
        value => int(value),
    };
    json!({"dtc": number("DTC"), "dtctype": number("Type"), "devicedata": data, "name": attr(device, "Name")})
}

fn request(request: Node) -> Value {
    let mut deny = [
        ("nosds", "NoSDS"),
        ("plant", "Plant"),
        ("aftersales", "AfterSales"),
        ("engineering", "Engineering"),
        ("supplier", "Supplier"),
    ]
    .map(|(key, tag)| (key, tag, false));
    if let Some(access) = descendants(request, "DenyAccess").next() {
        for child in access.children() {
            if let Some(entry) = deny
                .iter_mut()
                .find(|(_, tag, _)| child.tag_name().name() == *tag && child.is_element())
            {
                entry.2 = true;
            }
        }
    }
    let text = |tag| descendants(request, tag).next().map(first_text);
    let mut js = Map::new();
    let received = descendants(request, "Received").next();
    let min_bytes = received.map_or(0, |r| match attr(r, "MinBytes") {
        "" => 0,
        value => int(value),
    });
    if min_bytes != 0 {
        js.insert("minbytes".into(), min_bytes.into());
    }
    let shift = text("ShiftBytesCount").map_or(0, |count| int(&count));
    if shift != 0 {
        js.insert("shiftbytescount".into(), shift.into());
    }
    if let Some(reply) = text("ReplyBytes").filter(|reply| !reply.is_empty()) {
        js.insert("replybytes".into(), reply.into());
    }
    if descendants(request, "ManuelSend").next().is_some() {
        js.insert("manualsend".into(), true.into());
    }
    let sent = descendants(request, "Sent").next();
    let sent_bytes = sent
        .and_then(|s| descendants(s, "SentBytes").next())
        .map(first_text)
        .unwrap_or_default();
    if !sent_bytes.is_empty() {
        js.insert("sentbytes".into(), sent_bytes.into());
    }
    js.insert("name".into(), attr(request, "Name").into());
    let denied: Vec<Value> = deny
        .iter()
        .filter(|(_, _, d)| *d)
        .map(|(key, _, _)| json!(key))
        .collect();
    js.insert("deny_sds".into(), denied.into());
    for (key, part) in [
        ("sendbyte_dataitems", sent),
        ("receivebyte_dataitems", received),
    ] {
        let items: Map<String, Value> = part
            .into_iter()
            .flat_map(|p| descendants(p, "DataItem"))
            .map(|item| (attr(item, "Name").to_owned(), data_item(item)))
            .collect();
        if !items.is_empty() {
            js.insert(key.into(), items.into());
        }
    }
    js.into()
}

fn data_item(item: Node) -> Value {
    let mut js = Map::new();
    for (key, tag) in [("firstbyte", "FirstByte"), ("bitoffset", "BitOffset")] {
        let value = match attr(item, tag) {
            "" => 0,
            value => int(value),
        };
        if value != 0 {
            js.insert(key.into(), value.into());
        }
    }
    if attr(item, "Ref") == "1" {
        js.insert("ref".into(), true.into());
    }
    if !attr(item, "Endian").is_empty() {
        js.insert("endian".into(), attr(item, "Endian").into());
    }
    js.into()
}

fn data(data: Node) -> Value {
    let (mut bits, mut bytes) = (8i64, 1i64);
    let (mut byte, mut ascii, mut signed, mut binary, mut scaled) =
        (false, false, false, false, false);
    let (mut step, mut offset, mut divide) = (1.0, 0.0, 1.0);
    let (mut format, mut unit) = (String::new(), String::new());
    let comment = descendants(data, "Comment")
        .next()
        .map(first_text)
        .map(|c| c.replace("<![CDATA[", "").replace("]]>", ""))
        .unwrap_or_default();
    let mut lists = Map::new();
    for item in descendants(data, "List").flat_map(|list| descendants(list, "Item")) {
        lists.insert(
            int(attr(item, "Value")).to_string(),
            attr(item, "Text").into(),
        );
    }
    if let Some(node) = descendants(data, "Bytes").next() {
        byte = true;
        let count = attr(node, "count").replace(',', ".");
        if count.contains('.') {
            let count = float(&count);
            bytes = count.ceil() as i64;
            bits = (count * 8.0) as i64;
        } else if !count.is_empty() {
            bytes = int(&count);
            bits = bytes * 8;
        }
        ascii = attr(node, "ascii") == "1";
    }
    if let Some(node) = descendants(data, "Bits").next() {
        if !attr(node, "count").is_empty() {
            bits = int(attr(node, "count"));
            bytes = (bits as f64 / 8.0).ceil() as i64;
        }
        signed = !attr(node, "signed").is_empty();
        binary = descendants(node, "Binary").next().is_some();
        if let Some(scale) = descendants(node, "Scaled").next() {
            scaled = true;
            let number = |name, default| match attr(scale, name) {
                "" => default,
                value => float(value),
            };
            (step, offset, divide) = (
                number("Step", step),
                number("Offset", offset),
                number("DivideBy", divide),
            );
            format = attr(scale, "Format").to_owned();
            unit = attr(scale, "Unit").to_owned();
        }
    }
    let mut js = Map::new();
    let mut put = |key: &str, keep: bool, value: Value| {
        if keep {
            js.insert(key.into(), value);
        }
    };
    put("bitscount", bits != 8, bits.into());
    put("scaled", scaled, true.into());
    put("signed", signed, true.into());
    put("byte", byte, true.into());
    put("binary", binary, true.into());
    if let Some(description) = descendants(data, "Description").next().map(first_text) {
        put(
            "description",
            !description.is_empty(),
            without_tags(&description).into(),
        );
    }
    put("bytescount", bytes != 1, bytes.into());
    put("bytesascii", ascii, true.into());
    put("step", step != 1.0, step.into());
    put("offset", offset != 0.0, offset.into());
    put("divideby", divide != 1.0, divide.into());
    put("format", !format.is_empty(), format.into());
    put("lists", !lists.is_empty(), lists.into());
    put("unit", !unit.is_empty(), unit.into());
    put(
        "comment",
        !comment.is_empty(),
        without_tags(&comment).into(),
    );
    js.into()
}

fn screen(screen: Node) -> Value {
    let sends = |node: Node| -> Vec<Value> {
        children(node, "Send")
            .map(|s| json!({"Delay": attr(s, "Delay"), "RequestName": attr(s, "RequestName")}))
            .collect()
    };
    let labels: Vec<Value> = children(screen, "Label")
        .map(|label| {
            json!({
                "text": attr(label, "Text"),
                "color": color(attr(label, "Color")),
                "alignment": attr(label, "Alignment"),
                "fontcolor": font_color(label),
                "bbox": rectangle(label),
                "font": font(label),
            })
        })
        .collect();
    let displays: Vec<Value> = children(screen, "Display")
        .map(|display| {
            json!({
                "text": attr(display, "DataName"),
                "request": attr(display, "RequestName"),
                "color": color(attr(display, "Color")),
                "width": int(attr(display, "Width")),
                "rect": rectangle(display),
                "font": font(display),
                "fontcolor": font_color(display),
            })
        })
        .collect();
    let buttons: Vec<Value> = children(screen, "Button")
        .enumerate()
        .map(|(count, button)| {
            let text = attr(button, "Text");
            let messages: Vec<&str> = children(button, "Message")
                .map(|m| attr(m, "Text"))
                .collect();
            let mut js = json!({
                "text": text,
                "uniquename": format!("{text}_{count}"),
                "rect": rectangle(button),
                "font": font(button),
                "messages": messages,
            });
            let send = sends(button);
            if !send.is_empty() {
                js["send"] = send.into();
            }
            js
        })
        .collect();
    let inputs: Vec<Value> = children(screen, "Input")
        .map(|input| {
            let fill = match attr(input, "Color") {
                "" => color("11184810"), // 0xAAAAAA
                value => color(value),
            };
            json!({
                "text": attr(input, "DataName"),
                "request": attr(input, "RequestName"),
                "color": fill,
                "fontcolor": font_color(input),
                "width": int(attr(input, "Width")),
                "rect": rectangle(input),
                "font": font(input),
            })
        })
        .collect();
    json!({
        "width": int(attr(screen, "Width")),
        "height": int(attr(screen, "Height")),
        "color": color(attr(screen, "Color")),
        "labels": labels,
        "presend": sends(screen),
        "displays": displays,
        "buttons": buttons,
        "inputs": inputs,
    })
}

/// ddt4all's `colorConvert`: a Windows colour number (BGR) as "rgb(r,g,b)".
fn color(value: &str) -> String {
    let bgr = int(value) & 0xFF_FFFF;
    format!("rgb({},{},{})", bgr & 0xFF, (bgr >> 8) & 0xFF, bgr >> 16)
}

fn rectangle(node: Node) -> Value {
    let rect = children(node, "Rectangle").next();
    let side = |name| rect.map_or(0, |r| float(attr(r, name)) as i64);
    json!({"left": side("Left"), "top": side("Top"), "height": side("Height"), "width": side("Width")})
}

fn font(node: Node) -> Value {
    let font = children(node, "Font").next();
    let get = |name| font.map_or("", |f| attr(f, name));
    json!({
        "name": get("Name"),
        "size": float(&get("Size").replace(',', ".")),
        "bold": get("Bold"),
        "italic": get("Italic"),
    })
}

fn font_color(node: Node) -> String {
    match children(node, "Font")
        .next()
        .map_or("", |f| attr(f, "Color"))
    {
        "" => color("11184810"), // 0xAAAAAA
        value => color(value),
    }
}

/// ddt4all's `cleanhtml`: the text without tags (`<` to the next `>` on its line).
fn without_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tag = &rest[start..];
        match tag.find(['>', '\n']) {
            Some(end) if tag.as_bytes()[end] == b'>' => rest = &tag[end + 1..],
            _ => {
                out.push('<');
                rest = &tag[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Values by name in the order first added, a later one replacing an earlier:
/// as a Python dict keeps them.
struct Ordered<T> {
    entries: Vec<(String, T)>,
}

impl<T> Default for Ordered<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<T> Ordered<T> {
    fn insert(&mut self, name: String, value: T) {
        match self.entries.iter_mut().find(|(n, _)| *n == name) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((name, value)),
        }
    }

    fn values(self) -> Vec<T> {
        self.entries.into_iter().map(|(_, value)| value).collect()
    }
}

fn children<'a, 'input: 'a>(
    node: Node<'a, 'input>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children()
        .filter(move |n| n.is_element() && n.tag_name().name() == name)
}

/// minidom's `getElementsByTagName`: every element below `node` named `name`.
fn descendants<'a, 'input: 'a>(
    node: Node<'a, 'input>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.descendants()
        .skip(1)
        .filter(move |n| n.is_element() && n.tag_name().name() == name)
}

/// minidom's `getAttribute`: "" when missing.
fn attr<'a>(node: Node<'a, '_>, name: &str) -> &'a str {
    node.attribute(name).unwrap_or("")
}

/// minidom's `firstChild.nodeValue`, text or CDATA.
fn first_text(node: Node) -> String {
    node.first_child()
        .and_then(|child| child.text())
        .unwrap_or("")
        .to_owned()
}

/// Python's `int()` of a string; 0 where it would fail.
fn int(text: &str) -> i64 {
    text.trim().parse().unwrap_or(0)
}

/// Python's `float()` of a string; 0 where it would fail.
fn float(text: &str) -> f64 {
    text.trim().parse().unwrap_or(0.0)
}

#[cfg(test)]
pub(super) mod tests;
