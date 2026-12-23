//! Preserve optional definition fields and the original layout keys during edits.
use super::*;
use serde_json::{Value, json};
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

#[derive(Serialize, Deserialize)]
pub struct Document {
    pub entry: EcuEntry,
    pub definition: Value,
    pub layout: Option<Value>,
}

pub(super) fn relative(name: &str) -> bool {
    !name.contains([':', '\\', '\0'])
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn json_error(file: &str) -> impl FnOnce(serde_json::Error) -> DbError + '_ {
    |source| DbError::Json {
        file: file.into(),
        source,
    }
}

#[derive(Deserialize)]
struct Target {
    group: String,
    protocol: Protocol,
    address: String,
    projects: Vec<String>,
    #[serde(flatten)]
    ident: AutoIdent,
}

pub(super) fn add_targets<R: Read + Seek>(
    files: &mut Files<R>,
    ecus: &mut BTreeMap<String, EcuEntry>,
) -> Result<BTreeMap<String, String>, DbError> {
    let mut shared = BTreeMap::new();
    for dir in ["json/", ""] {
        for path in files.names_in(dir)? {
            let Some(href) = path
                .strip_suffix(".json.targets")
                .map(|base| format!("{base}.json"))
            else {
                continue;
            };
            let Some(bytes) = files.read(&path)? else {
                continue;
            };
            let targets: Vec<Target> = serde_json::from_slice(&bytes).map_err(json_error(&path))?;
            let Some(bytes) = files.read(&href)? else {
                continue;
            };
            let file = EcuFile::from_json(&bytes).map_err(json_error(&href))?;
            let base = EcuEntry {
                name: file.name,
                group: file.obd.group,
                protocol: file.obd.protocol,
                address: file.obd.address.to_ascii_uppercase(),
                projects: vec![],
                autoidents: vec![],
            };
            if targets.is_empty() {
                ecus.insert(href, base);
                continue;
            }
            let mut entries = BTreeMap::new();
            for target in targets {
                let address = target.address.to_ascii_uppercase();
                if address.is_empty()
                    || !address.bytes().all(|b| b.is_ascii_hexdigit())
                    || target.protocol == Protocol::Other
                {
                    return Err(DbError::Unrecognised);
                }
                let entry = entries
                    .entry((target.protocol, address.clone()))
                    .or_insert_with(|| EcuEntry {
                        group: target.group,
                        protocol: target.protocol,
                        address,
                        ..base.clone()
                    });
                entry.projects.extend(target.projects);
                entry.autoidents.push(target.ident);
            }
            for ((bus, address), mut entry) in entries {
                entry.projects.sort();
                entry.projects.dedup();
                let key = if bus == base.protocol && address == base.address {
                    href.clone()
                } else {
                    let key = format!("targets/{bus:?}/{address}/{href}");
                    shared.insert(key.clone(), href.clone());
                    key
                };
                ecus.insert(key, entry);
            }
        }
    }
    Ok(shared)
}

impl Document {
    pub fn validate(&self) -> Result<(), DbError> {
        let file: EcuFile =
            serde_json::from_value(self.definition.clone()).map_err(json_error("definition"))?;
        if file.name.trim().is_empty()
            || file.obd.protocol == Protocol::Other
            || self.entry.protocol != file.obd.protocol
            || !self.entry.address.eq_ignore_ascii_case(&file.obd.address)
            || file.obd.address.is_empty()
            || !file.obd.address.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(DbError::Unrecognised);
        }
        if let Some(layout) = &self.layout {
            serde_json::from_value::<Layout>(layout.clone()).map_err(json_error("layout"))?;
        }
        Ok(())
    }

    /// Write a fresh set of sibling files. Refuse to replace any existing file.
    pub fn export(&self, path: &Path) -> Result<(), DbError> {
        self.validate()?;
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            return Err(DbError::Unrecognised);
        }
        let targets: Vec<_> = self
            .entry
            .autoidents
            .iter()
            .map(|id| {
                let mut value = json!(id);
                value["group"] = json!(self.entry.group);
                value["address"] = json!(self.entry.address);
                value["protocol"] = json!(self.entry.protocol);
                value["projects"] = json!(self.entry.projects);
                value
            })
            .collect();
        let mut created = Vec::new();
        let result = (|| {
            for (dest, value) in [
                (path.to_owned(), Some(&self.definition)),
                (path.with_extension("json.layout"), self.layout.as_ref()),
                (path.with_extension("json.targets"), Some(&json!(targets))),
            ] {
                if let Some(value) = value {
                    let mut out = File::create_new(&dest)?;
                    created.push(dest);
                    serde_json::to_writer_pretty(&mut out, value).map_err(json_error("export"))?;
                    out.sync_all()?;
                }
            }
            Ok(())
        })();
        if result.is_err() {
            for dest in created {
                let _ = fs::remove_file(dest);
            }
        }
        result
    }
}

impl<R: Read + Seek> Database<R> {
    pub fn document(&mut self, href: &str) -> Result<Document, DbError> {
        let entry = self
            .ecus
            .get(href)
            .ok_or_else(|| DbError::Missing(href.into()))?
            .clone();
        let (definition, layout) = if self.ddt2000 && href.to_ascii_lowercase().ends_with(".xml") {
            let (file, text) = self.ddt2000_file(href)?;
            let problem = |source| DbError::Xml {
                file: file.clone(),
                source,
            };
            (
                xml::ecu(&text).map_err(problem)?,
                xml::layout(&text).map_err(problem)?,
            )
        } else {
            let source = self.shared.get(href).map_or(href, String::as_str);
            let mut read = |path: &str| -> Result<Option<Value>, DbError> {
                self.files
                    .read(path)?
                    .map(|v| serde_json::from_slice(&v).map_err(json_error(path)))
                    .transpose()
            };
            let mut definition = read(source)?.ok_or_else(|| DbError::Missing(source.into()))?;
            if source != href {
                // Never reuse the original target's physical IDs or wake-up address.
                // A CAN scan provides the actual route for the additional address.
                let mut obd = json!({"funcaddr":entry.address,"funcname":entry.group,"protocol":entry.protocol});
                if entry.protocol == Protocol::Can {
                    obd["send_id"] = json!("");
                    obd["recv_id"] = json!("");
                }
                definition["obd"] = obd;
            }
            (definition, read(&format!("{source}.layout"))?)
        };
        Ok(Document {
            entry,
            definition,
            layout,
        })
    }

    /// Convert one definition at a time so large databases don't need to fit in memory.
    pub fn archive<W: Write + Seek>(&mut self, out: W) -> Result<W, DbError> {
        let mut zip = ZipWriter::new(out);
        let mut index = BTreeMap::new();
        let opts = SimpleFileOptions::default();
        for href in self.ecus.keys().cloned().collect::<Vec<_>>() {
            if !relative(&href) {
                return Err(DbError::Unrecognised);
            }
            let doc = self.document(&href)?;
            let name = if href.to_ascii_lowercase().ends_with(".xml") {
                format!("json/{}.json", &href[..href.len() - 4])
            } else {
                href
            };
            zip.start_file(&name, opts)?;
            serde_json::to_writer(&mut zip, &doc.definition).map_err(json_error(&name))?;
            if let Some(layout) = doc.layout {
                zip.start_file(format!("{name}.layout"), opts)?;
                serde_json::to_writer(&mut zip, &layout).map_err(json_error(&name))?;
            }
            index.insert(name, doc.entry);
        }
        for file in self.files.graphics()? {
            if let Some(mut image) = self.files.open(&file)? {
                zip.start_file(file, opts)?;
                io::copy(&mut image, &mut zip)?;
            }
        }
        zip.start_file("db.json", opts)?;
        serde_json::to_writer(&mut zip, &index).map_err(json_error("db.json"))?;
        if !self.projects.is_empty() {
            zip.start_file("vehicles/projects.json", opts)?;
            serde_json::to_writer(&mut zip, &self.projects).map_err(json_error("projects"))?;
        }
        Ok(zip.finish()?)
    }
}

impl<R: Read + Seek> Files<R> {
    fn graphics(&self) -> Result<Vec<String>, DbError> {
        fn collect(root: &Path, dir: &Path, files: &mut Vec<String>) -> io::Result<()> {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    collect(root, &entry.path(), files)?;
                }
                if kind.is_file() {
                    files.push(
                        entry
                            .path()
                            .strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
            Ok(())
        }
        let mut names = vec![];
        match self {
            Files::Zip(zip) => names.extend(
                zip.file_names()
                    .filter_map(Result::ok)
                    .map(|s| s.into_owned()),
            ),
            Files::Folder(root) if root.join("graphics").is_dir() => {
                collect(root, &root.join("graphics"), &mut names)?
            }
            _ => {}
        }
        names.retain(|s| {
            relative(s) && s.starts_with("graphics/") && s.to_ascii_lowercase().ends_with(".gif")
        });
        names.sort();
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn imports_shared_definitions_without_copying_the_original_can_route() {
        let folder = std::env::temp_dir().join(format!("diagally-targets-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let definition = json!({"ecuname":"Example","obd":{"funcaddr":"26","protocol":"CAN",
            "send_id":"745","recv_id":"765"},"data":{},"devices":[],"requests":[]});
        let targets: Vec<_> = ["27", "26", "27"]
            .into_iter()
            .map(|address| {
                json!({
                    "address":address,"group":"Test","protocol":"CAN","projects":["Demo"],
                    "supplier_code":"AB","diagnotic_version":"04","soft_version":"01","version":"02"
                })
            })
            .collect();
        fs::write(folder.join("sample.json"), definition.to_string()).unwrap();
        fs::write(
            folder.join("sample.json.targets"),
            json!(targets).to_string(),
        )
        .unwrap();
        fs::write(folder.join("sample.json.layout"), r#"{"screens":{"A":{}}}"#).unwrap();
        let mut db = Database::open(&folder).unwrap();
        assert_eq!(db.ecus.len(), 2);
        let other = db
            .ecus
            .iter()
            .find(|(_, e)| e.address == "27")
            .unwrap()
            .0
            .clone();
        assert_eq!(db.ecus[&other].autoidents.len(), 2);
        assert_eq!(db.ecu_file("sample.json").unwrap().obd.send_id, "745");
        assert_eq!(db.ecu_file(&other).unwrap().obd.send_id, "");
        let mut archive = db.archive(Cursor::new(vec![])).unwrap();
        archive.set_position(0);
        let mut reopened = Database::from_reader(archive).unwrap();
        let file = reopened.ecu_file(&other).unwrap();
        assert_eq!(file.obd.address, "27");
        assert!(file.obd.recv_id.is_empty());
        assert!(
            reopened
                .layout(&other)
                .unwrap()
                .unwrap()
                .screens
                .contains_key("A")
        );
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn converts_user_files_with_graphics_and_keeps_unknown_metadata() {
        let folder = std::env::temp_dir().join(format!("diagally-export-{}", std::process::id()));
        let dir = folder.join("json");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.json");
        let definition = json!({"ecuname":"Example","obd":{"funcaddr":"26","protocol":"CAN"},"data":{"x":{"binary":true}},"devices":[],"requests":[]});
        let doc = Document {
            entry: EcuEntry {
                name: "Example".into(),
                protocol: Protocol::Can,
                address: "26".into(),
                group: "Body".into(),
                projects: vec!["T01".into()],
                autoidents: vec![AutoIdent {
                    diagnostic_version: "1".into(),
                    ..Default::default()
                }],
            },
            layout: Some(json!({"screens":{},"categories":{}})),
            definition: definition.clone(),
        };
        doc.export(&path).unwrap();
        let direct = Database::open(path.with_extension("json.targets")).unwrap();
        assert!(direct.ecus.contains_key("sample.json"));
        assert!(doc.export(&path).is_err());
        fs::create_dir_all(folder.join("graphics/test")).unwrap();
        fs::write(folder.join("graphics/test/sample.gif"), b"GIF89a").unwrap();
        let mut db = Database::open(&folder).unwrap();
        let mut archive = db.archive(Cursor::new(vec![])).unwrap();
        archive.set_position(0);
        let mut opened = Database::from_reader(archive).unwrap();
        let saved = opened.document("json/sample.json").unwrap();
        assert_eq!(saved.definition, definition);
        assert_eq!(saved.layout, doc.layout);
        assert_eq!(saved.entry.autoidents, doc.entry.autoidents);
        assert_eq!(opened.picture("test/sample").unwrap().unwrap(), b"GIF89a");
        assert!(db.picture("../../other").is_err());
        assert!(!relative("..\\sample.json"));
        assert!(!relative("C:/other/file.json"));
        fs::remove_dir_all(folder).unwrap();
    }
}
