//! DDT2000 vehicle names and per-project CAN routing.
use super::*;
use crate::db::Addressing;

#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Project {
    pub name: String,
    /// A missing key uses the built-in project table. A null entry forbids a route.
    pub routes: BTreeMap<String, Option<(String, String)>>,
    pub ethernet: BTreeMap<String, u16>,
}

type Routes = BTreeMap<(String, bool), (String, String)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Presence {
    Undeclared,
    Unknown,
    Absent,
    Present,
}

fn addresses<R: Read + Seek>(files: &mut Files<R>, name: &str) -> Result<Routes, DbError> {
    let mut routes = Routes::new();
    let Some(bytes) = files.read(name)? else {
        return Ok(routes);
    };
    let text = xml::decode(&bytes);
    let doc = roxmltree::Document::parse(&text).map_err(|source| DbError::Xml {
        file: name.into(),
        source,
    })?;
    for function in doc.descendants().filter(|n| n.has_tag_name("Function")) {
        let Ok(key) = function
            .attribute("Address")
            .unwrap_or_default()
            .parse::<u8>()
        else {
            continue;
        };
        for node in function.descendants().filter(|n| n.has_tag_name("Address")) {
            let extended = node.attribute("Extended") == Some("1");
            let id = |attr| {
                let raw = node.attribute(attr)?.trim();
                let raw = if raw == "27C4A31" { "18DAE5F1" } else { raw };
                let n = u32::from_str_radix(raw, 16).ok()?;
                match (extended, n) {
                    (true, 1..=0x1fff_ffff) => Some(format!("{n:08X}")),
                    (false, 1..=0x7ff) => Some(format!("{n:03X}")),
                    _ => None,
                }
            };
            if let (Some(tx), Some(rx)) = (id("Xid"), id("Rid")) {
                routes.insert((format!("{key:02X}"), extended), (tx, rx));
            }
        }
    }
    Ok(routes)
}

pub(super) fn load<R: Read + Seek>(
    files: &mut Files<R>,
) -> Result<BTreeMap<String, Project>, DbError> {
    let mut out = BTreeMap::new();
    if let Some(bytes) = files.read("vehicles/projects.json")? {
        return serde_json::from_slice(&bytes).map_err(|source| DbError::Json {
            file: "vehicles/projects.json".into(),
            source,
        });
    }
    let Some(bytes) = files.read("vehicles/projects.xml")? else {
        return Ok(out);
    };
    let text = xml::decode(&bytes);
    let doc = roxmltree::Document::parse(&text).map_err(|source| DbError::Xml {
        file: "vehicles/projects.xml".into(),
        source,
    })?;
    let generic = addresses(files, "vehicles/GenericAddressing.xml")?;
    let mut cache = BTreeMap::new();
    for make in doc.descendants().filter(|n| n.has_tag_name("Manufacturer")) {
        let brand = make
            .children()
            .find(|n| n.has_tag_name("name"))
            .and_then(|n| n.text())
            .unwrap_or_default();
        for car in make.children().filter(|n| n.has_tag_name("project")) {
            let Some(code) = car.attribute("code") else {
                continue;
            };
            let mut project = Project {
                name: format!("{} {}", brand, car.attribute("name").unwrap_or(code))
                    .trim()
                    .into(),
                ..Default::default()
            };
            let mut overrides = Routes::new();
            if let Some(path) = car
                .children()
                .find(|n| n.has_tag_name("addressing"))
                .and_then(|n| n.text())
            {
                let file = format!("vehicles/{}", path.trim().replace('\\', "/"));
                if authoring::relative(&file) && file.ends_with(".xml") {
                    if !cache.contains_key(&file) {
                        cache.insert(file.clone(), addresses(files, &file)?);
                    }
                    overrides.clone_from(&cache[&file]);
                }
            }
            let mut present = BTreeMap::new();
            for kind in ["diagoncanfd", "diagoncan", "doip"] {
                for proto in car.descendants().filter(|n| {
                    n.has_tag_name("Protocol")
                        && n.attribute("Name")
                            .is_some_and(|s| s.eq_ignore_ascii_case(kind))
                }) {
                    for f in proto.children().filter(|n| n.has_tag_name("Fct")) {
                        let Ok(id) =
                            u16::from_str_radix(f.attribute("Value").unwrap_or_default(), 16)
                        else {
                            continue;
                        };
                        if kind == "doip" {
                            if let Some(name) = f.attribute("Name") {
                                project.ethernet.insert(name.into(), id);
                            }
                            continue;
                        }
                        let mut widths = [Presence::Undeclared; 2];
                        for node in f.children().filter(|n| n.has_tag_name("Address")) {
                            let extended = node.attribute("Extended") == Some("1");
                            let width = &mut widths[usize::from(extended)];
                            match node.attribute("Present") {
                                Some("1") => *width = Presence::Present,
                                Some("0") if *width != Presence::Present => {
                                    *width = Presence::Absent
                                }
                                _ if *width == Presence::Undeclared => *width = Presence::Unknown,
                                _ => {}
                            }
                        }
                        if widths
                            .iter()
                            .any(|w| matches!(w, Presence::Present | Presence::Absent))
                        {
                            present.insert(format!("{id:02X}"), widths);
                        }
                    }
                }
            }
            // Address tables supply candidate IDs, not evidence of presence.
            // Leave unknown functions to the built-in project profile.
            for (addr, widths) in present {
                let route = [false, true]
                    .into_iter()
                    .filter(|&extended| widths[usize::from(extended)] == Presence::Present)
                    .find_map(|extended| {
                        let key = (addr.clone(), extended);
                        overrides.get(&key).or_else(|| generic.get(&key)).cloned()
                    })
                    .or_else(|| {
                        let (tx, rx) = Addressing::builtin().scan_ids(Some(code), &addr)?;
                        // Only a declared width may inherit a route when the other
                        // width has an explicit presence flag.
                        matches!(
                            widths[usize::from(tx.len() == 8)],
                            Presence::Unknown | Presence::Present
                        )
                        .then(|| (tx.into(), rx.into()))
                    });
                project.routes.insert(addr, route);
            }
            out.insert(code.to_uppercase(), project);
        }
    }
    Ok(out)
}

impl<R> Database<R> {
    pub fn scan_ids(&self, project: Option<&str>, address: &str) -> Option<(&str, &str)> {
        if let Some(route) = project
            .and_then(|p| self.projects.get(&p.to_ascii_uppercase()))
            .and_then(|p| p.routes.get(&address.to_ascii_uppercase()))
        {
            return route.as_ref().map(|(tx, rx)| (tx.as_str(), rx.as_str()));
        }
        Addressing::builtin().scan_ids(project, address)
    }

    /// Report every candidate rather than automatically choosing an ambiguous ID.
    pub fn addresses_for_id(&self, project: Option<&str>, id: &str) -> Vec<String> {
        let id = id.trim();
        if !matches!(id.len(), 3 | 8) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return vec![];
        }
        (1..=254)
            .map(|n| format!("{n:02X}"))
            .filter(|addr| {
                let matches = |(tx, rx): (&str, &str)| {
                    tx.eq_ignore_ascii_case(id) || rx.eq_ignore_ascii_case(id)
                };
                if project.is_some() {
                    return self.scan_ids(project, addr).is_some_and(matches);
                }
                Addressing::builtin()
                    .can_ids(addr, id.len() == 8)
                    .is_some_and(matches)
                    || self.projects.values().any(|p| {
                        p.routes
                            .get(addr)
                            .and_then(Option::as_ref)
                            .is_some_and(|(tx, rx)| matches((tx, rx)))
                    })
            })
            .collect()
    }
}

#[test]
fn project_exclusions_survive_import_and_archive_round_trip() {
    let generic = r#"<Root>
        <Function Address="213"><Address Xid="701" Rid="711" Extended="0"/></Function>
        <Function Address="45"><Address Xid="702" Rid="712" Extended="0"/></Function>
        <Function Address="38"><Address Xid="703" Rid="713" Extended="0"/></Function>
    </Root>"#;
    let vehicles = r#"<Vehicles><Manufacturer>
        <project code="X84"><addressing>GenericAddressing.xml</addressing><Protocol Name="DiagOnCAN">
            <Fct Value="26"><Address Present="0" Extended="0"/><Address Extended="1"/></Fct>
            <Fct Value="2D"><Address Extended="0"/><Address Extended="1" Present="0"/></Fct>
        </Protocol></project>
        <project code="X84_UNKNOWN"><Protocol Name="DiagOnCAN">
            <Fct Value="26"><Address Present="0" Extended="0"/></Fct>
            <Fct Value="2D"><Address Extended="0"/></Fct>
        </Protocol></project>
        <project code="T2"><Protocol Name="DiagOnCAN">
            <Fct Value="D5"><Address Present="0" Extended="0"/></Fct>
            <Fct Value="26"><Address Present="1" Extended="0"/><Address Present="0" Extended="1"/></Fct>
        </Protocol></project>
    </Manufacturer></Vehicles>"#;
    let mut db = Database::from_reader(super::tests::zip(&[
        ("db.json", "{}"),
        ("vehicles/GenericAddressing.xml", generic),
        ("vehicles/projects.xml", vehicles),
    ]))
    .unwrap();
    for _ in 0..2 {
        assert_eq!(db.scan_ids(Some("X84"), "26"), None);
        assert_eq!(db.scan_ids(Some("X84"), "D5"), None);
        assert_eq!(db.scan_ids(Some("X84"), "2D"), Some(("740", "760")));
        assert_eq!(db.scan_ids(Some("X84_UNKNOWN"), "26"), None);
        assert!(!db.projects["X84_UNKNOWN"].routes.contains_key("2D"));
        assert_eq!(db.scan_ids(Some("T2"), "D5"), None);
        assert_eq!(db.scan_ids(Some("T2"), "26"), Some(("703", "713")));
        assert!(
            !db.addresses_for_id(Some("X84"), "703")
                .iter()
                .any(|a| a == "26")
        );
        let archive = db.archive(std::io::Cursor::new(Vec::new())).unwrap();
        db = Database::from_reader(archive).unwrap();
    }
}

#[test]
fn selects_vehicle_routes_and_preserves_ambiguous_reverse_matches() {
    let mut files=Files::<std::io::Cursor<Vec<u8>>>::Zip(ZipArchive::new(super::tests::zip(&[
        ("vehicles/projects.xml",r#"<Vehicles><Manufacturer><name>Test</name><project code="t1" name="Small"><addressing>can/map.xml</addressing><ProtocolList><Protocol Name="DiagOnCAN"><Fct Value="26"><Address Extended="1" Present="1"/></Fct><Fct Value="27"><Address Extended="1" Present="1"/></Fct></Protocol></ProtocolList></project></Manufacturer></Vehicles>"#),
        ("vehicles/can/map.xml",r#"<Root><Function Address="38"><Address Xid="709" Rid="719" Extended="0"/><Address Xid="18DA01F1" Rid="18DAF101" Extended="1"/></Function><Function Address="39"><Address Xid="18DA01F1" Rid="18DAF101" Extended="1"/></Function></Root>"#),
    ])).unwrap());
    let mut db = Database::empty();
    db.projects = load(&mut files).unwrap();
    assert_eq!(db.projects["T1"].name, "Test Small");
    assert_eq!(
        db.scan_ids(Some("t1"), "26"),
        Some(("18DA01F1", "18DAF101"))
    );
    let found = db.addresses_for_id(Some("T1"), "18daf101");
    assert!(found.contains(&"26".into()) && found.contains(&"27".into()));
}
