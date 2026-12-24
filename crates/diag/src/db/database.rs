//! The ECU database, in either of the forms ddt4all reads:
//! - `ecu.zip`: an index (`db.json`) plus, per ECU, a definition (`<href>`) and
//!   an optional screen layout (`<href>.layout`), in JSON;
//! - DDT2000's data, as a folder or an archive of it: one XML file per ECU in
//!   `ecus/`, holding its definition and screens, converted on reading to the same
//!   JSON (see `xml`).
//!
//! Port of the zip path of ddt4all's `ecu_database.py` and `ecu_ident.py`, and of
//! the identification step of `ecu_scanner.py`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::ZipArchive;
use zip::result::ZipError;

use super::xml;
mod authoring;
mod projects;
pub use authoring::Document;
pub use projects::Project;

/// Where DDT2000's data keeps one XML file per ECU.
const DDT2000_ECUS: &str = "ecus/";
/// The file in `ecus/` by which ddt4all recognises DDT2000's data.
const DDT2000_LIST: &str = "eculist.xml";

use super::{EcuFile, Layout, Protocol};

/// One ECU definition in the index.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EcuEntry {
    #[serde(rename = "ecuname")]
    pub name: String,
    pub group: String,
    pub protocol: Protocol,
    /// Diagnostic address in hex.
    pub address: String,
    /// Vehicle project codes, e.g. "X84".
    pub projects: Vec<String>,
    /// The ECU versions this definition is for; empty if it can't be identified.
    pub autoidents: Vec<AutoIdent>,
}

impl EcuEntry {
    /// Fitted to vehicle `project`, ignoring case.
    pub fn is_for(&self, project: &str) -> bool {
        self.projects
            .iter()
            .any(|p| p.eq_ignore_ascii_case(project))
    }
}

/// What an ECU reports about itself, used to pick its definition.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct AutoIdent {
    #[serde(alias = "diagnotic_version")]
    pub diagnostic_version: String,
    pub supplier_code: String,
    pub soft_version: String,
    pub version: String,
}

impl AutoIdent {
    fn same_diagnostic_version(&self, reported: &Self) -> bool {
        hex_number(&self.diagnostic_version).is_some()
            && hex_number(&self.diagnostic_version) == hex_number(&reported.diagnostic_version)
    }

    fn matches_case(&self, reported: &Self, fold: bool, approximate: bool) -> bool {
        let compare = |actual: &str, expected: &str| {
            let (actual, expected) = (actual.trim(), expected.trim());
            let matches = |a: &str, b: &str| {
                if approximate {
                    a == b
                } else {
                    a.starts_with(b)
                }
            };
            matches(actual, expected)
                || (fold && matches(&actual.to_lowercase(), &expected.to_lowercase()))
        };
        fn supplier(id: &AutoIdent, approximate: bool) -> &str {
            if approximate {
                id.supplier_code.trim_end_matches('\u{ff}')
            } else {
                &id.supplier_code
            }
        }
        self.same_diagnostic_version(reported)
            && compare(supplier(reported, approximate), supplier(self, approximate))
            && compare(&reported.soft_version, &self.soft_version)
            && (approximate || compare(&reported.version, &self.version))
    }

    pub fn matches(&self, reported: &Self) -> bool {
        self.matches_case(reported, false, false)
    }

    pub fn matches_approximately(&self, reported: &Self) -> bool {
        self.matches_case(reported, false, true)
    }

    /// How many of supplier, software and diagnostic version the reported
    /// identity starts with this one's.
    pub fn shared(&self, reported: &AutoIdent) -> usize {
        [
            (&reported.supplier_code, &self.supplier_code),
            (&reported.soft_version, &self.soft_version),
            (&reported.diagnostic_version, &self.diagnostic_version),
        ]
        .into_iter()
        .filter(|(reported, known)| {
            !known.trim().is_empty() && reported.trim().starts_with(known.trim())
        })
        .count()
    }
}

/// How an ECU's definition was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Match {
    Exact,
    /// Same supplier and software, nearest version.
    Closest,
    /// By testing: the ECU answered `answered` of the definition's `reads`.
    Tested {
        answered: usize,
        reads: usize,
    },
    /// Picked by the user.
    Chosen,
}

#[derive(Debug)]
pub enum DbError {
    Io(io::Error),
    Zip(ZipError),
    /// A file the index refers to is not in the archive.
    Missing(String),
    /// Neither ddt4all's ecu.zip nor DDT2000's data archive.
    Unrecognised,
    Json {
        file: String,
        source: serde_json::Error,
    },
    Xml {
        file: String,
        source: roxmltree::Error,
    },
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "cannot read ECU database: {e}"),
            Self::Zip(e) => write!(f, "invalid ECU database archive: {e}"),
            Self::Missing(file) => write!(f, "{file} is missing from the ECU database"),
            Self::Unrecognised => f.write_str(
                "not an ECU database: ddt4all's ecu.zip has a db.json, DDT2000's data an ecus folder",
            ),
            Self::Json { file, source } => {
                write!(f, "{file} in the ECU database is invalid: {source}")
            }
            Self::Xml { file, source } => {
                write!(f, "{file} in the ECU database is invalid: {source}")
            }
        }
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Zip(e) => Some(e),
            Self::Missing(_) | Self::Unrecognised => None,
            Self::Json { source, .. } => Some(source),
            Self::Xml { source, .. } => Some(source),
        }
    }
}

impl From<io::Error> for DbError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<ZipError> for DbError {
    fn from(e: ZipError) -> Self {
        Self::Zip(e)
    }
}

pub struct Database<R = BufReader<File>> {
    files: Files<R>,
    /// Target-specific names pointing at one shared user definition and layout.
    shared: BTreeMap<String, String>,
    pub projects: BTreeMap<String, Project>,
    /// DDT2000's XML rather than ddt4all's JSON.
    ddt2000: bool,
    /// Index entries by href: the archive path of the ECU's definition, or for
    /// DDT2000 its file name in `ecus/`.
    pub ecus: BTreeMap<String, EcuEntry>,
}

impl Database {
    /// Opens an archive, or DDT2000's data folder, given as the folder itself or
    /// its `ecus/eculist.xml`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let path = path.as_ref();
        let is_list = path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(DDT2000_LIST));
        let folder = match path.parent().and_then(Path::parent) {
            Some(data) if is_list => data,
            _ if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(".json.targets"))
                && path.is_file() =>
            {
                path.parent().ok_or(DbError::Unrecognised)?
            }
            _ => path,
        };
        if folder.is_dir() {
            return Self::from_files(Files::Folder(folder.canonicalize()?));
        }
        Self::from_reader(BufReader::new(File::open(path)?))
    }

    /// One without ECUs: the simulator's before a database is chosen, when only
    /// OBD answers.
    pub fn empty() -> Self {
        Self {
            files: Files::None,
            shared: BTreeMap::new(),
            projects: BTreeMap::new(),
            ddt2000: false,
            ecus: BTreeMap::new(),
        }
    }
}

impl<R: Read + Seek> Database<R> {
    pub fn from_reader(reader: R) -> Result<Self, DbError> {
        Self::from_files(Files::Zip(ZipArchive::new(reader)?))
    }

    fn from_files(mut files: Files<R>) -> Result<Self, DbError> {
        let projects = projects::load(&mut files)?;
        if let Some(index) = files.read("db.json")? {
            let ecus = serde_json::from_slice(&index).map_err(|source| DbError::Json {
                file: "db.json".into(),
                source,
            })?;
            return Ok(Self {
                files,
                projects,
                ddt2000: false,
                shared: BTreeMap::new(),
                ecus,
            });
        }
        let mut ecus = ddt2000_index(&mut files)?;
        let ddt2000 = !ecus.is_empty();
        let shared = authoring::add_targets(&mut files, &mut ecus)?;
        if ecus.is_empty() {
            return Err(DbError::Unrecognised);
        }
        Ok(Self {
            files,
            projects,
            ddt2000,
            shared,
            ecus,
        })
    }

    pub fn ecu_file(&mut self, href: &str) -> Result<EcuFile, DbError> {
        if self.shared.contains_key(href) {
            return serde_json::from_value(self.document(href)?.definition).map_err(|source| {
                DbError::Json {
                    file: href.into(),
                    source,
                }
            });
        }
        if self.ddt2000 && href.to_ascii_lowercase().ends_with(".xml") {
            let (file, text) = self.ddt2000_file(href)?;
            let json = xml::ecu(&text).map_err(|source| DbError::Xml {
                file: file.clone(),
                source,
            })?;
            return serde_json::from_value(json).map_err(|source| DbError::Json { file, source });
        }
        let json = self
            .files
            .read(href)?
            .ok_or_else(|| DbError::Missing(href.into()))?;
        EcuFile::from_json(&json).map_err(|source| DbError::Json {
            file: href.into(),
            source,
        })
    }

    /// The ECU's screens, if it has any.
    pub fn layout(&mut self, href: &str) -> Result<Option<Layout>, DbError> {
        if self.ddt2000 && href.to_ascii_lowercase().ends_with(".xml") {
            let (file, text) = self.ddt2000_file(href)?;
            let json = xml::layout(&text).map_err(|source| DbError::Xml {
                file: file.clone(),
                source,
            })?;
            return json
                .map(serde_json::from_value)
                .transpose()
                .map_err(|source| DbError::Json { file, source });
        }
        let source = self.shared.get(href).map_or(href, String::as_str);
        let file = format!("{source}.layout");
        let Some(json) = self.files.read(&file)? else {
            return Ok(None);
        };
        Layout::from_json(&json)
            .map(Some)
            .map_err(|source| DbError::Json { file, source })
    }

    /// The GIF a screen's `::pic:<name>` label shows, as ddt4all finds it.
    pub fn picture(&mut self, name: &str) -> Result<Option<Vec<u8>>, DbError> {
        let path = format!("graphics/{}", name.replace('\\', "/"));
        match self.files.read(&format!("{path}.gif"))? {
            Some(gif) => Ok(Some(gif)),
            None => self.files.read(&format!("{path}.GIF")),
        }
    }
}

impl<R: Read + Seek> Database<R> {
    /// The path and text of DDT2000's XML file for `href`.
    fn ddt2000_file(&mut self, href: &str) -> Result<(String, String), DbError> {
        let file = format!("{DDT2000_ECUS}{href}");
        let bytes = self
            .files
            .read(&file)?
            .ok_or_else(|| DbError::Missing(file.clone()))?;
        Ok((file, xml::decode(&bytes)))
    }
}

/// DDT2000's ECU files, indexed from the header each starts with, as ddt4all's
/// converter builds db.json from them. eculist.xml would be quicker but leaves
/// out files added after it. Files without a header are left out, as ddt4all's
/// converter skips them.
fn ddt2000_index<R: Read + Seek>(
    files: &mut Files<R>,
) -> Result<BTreeMap<String, EcuEntry>, DbError> {
    let names: Vec<String> = files
        .names_in(DDT2000_ECUS)?
        .into_iter()
        .filter(|name| {
            let lower = name[DDT2000_ECUS.len()..].to_ascii_lowercase();
            lower.ends_with(".xml") && !lower.starts_with("eculist")
        })
        .collect();
    let mut ecus = BTreeMap::new();
    for name in names {
        let Some(header) = ddt2000_header(files, &name)? else {
            continue;
        };
        let entry = xml::entry(&header)
            .ok()
            .and_then(|entry| serde_json::from_value(entry).ok());
        if let Some(entry) = entry {
            ecus.insert(name[DDT2000_ECUS.len()..].to_owned(), entry);
        }
    }
    Ok(ecus)
}

/// The header of an ECU file, read only as far as it goes.
fn ddt2000_header<R: Read + Seek>(
    files: &mut Files<R>,
    name: &str,
) -> Result<Option<String>, DbError> {
    let mut file = files
        .open(name)?
        .ok_or_else(|| DbError::Missing(name.into()))?;
    let (mut start, mut chunk) = (Vec::new(), [0; 16 * 1024]);
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            return Ok(None);
        }
        start.extend_from_slice(&chunk[..read]);
        if let Some(header) = xml::header(&start) {
            return Ok(Some(header));
        }
    }
}

impl<R> Database<R> {
    /// Distinct protocol and address of the ECUs fitted to vehicle `project`.
    pub fn addresses_for_project(&self, project: &str) -> BTreeSet<(Protocol, &str)> {
        self.ecus
            .values()
            .filter(|ecu| ecu.is_for(project))
            .map(|ecu| (ecu.protocol, ecu.address.as_str()))
            .collect()
    }

    /// The href of the definition for the ECU at `address` that reported `ident`
    /// on `bus` (`Can`, `Kwp2000` for K-line, or `Doip`): an exact match, else the
    /// same supplier and software with the nearest version. Definitions at the
    /// ECU's address come first: left and right twins share an identity, and some
    /// definitions a placeholder one. Ethernet definitions, which have no protocol
    /// in ddt4all's database, also fit ECUs found on CAN or K-line, as in ddt4all.
    pub fn identify(
        &self,
        bus: Protocol,
        address: &str,
        ident: &AutoIdent,
    ) -> Option<(&str, Match)> {
        let known = || {
            self.ecus.iter().flat_map(|(href, ecu)| {
                ecu.autoidents
                    .iter()
                    .map(move |known| (href.as_str(), ecu, known))
            })
        };
        let elsewhere = |ecu: &EcuEntry| !ecu.address.eq_ignore_ascii_case(address);
        // min_by_key keeps the first of equals: database order, as in ddt4all.
        let exact = known()
            .filter(|&(_, ecu, known)| {
                let on_bus = match ecu.protocol {
                    Protocol::Can => matches!(bus, Protocol::Can | Protocol::Doip),
                    Protocol::Kwp2000 => ecu.protocol == bus,
                    Protocol::Doip => true,
                    Protocol::Iso8 | Protocol::Other => bus != Protocol::Doip,
                };
                on_bus && known.matches_case(ident, true, false)
            })
            .min_by_key(|&(_, ecu, known)| (elsewhere(ecu), !known.matches(ident)));
        if let Some((href, ..)) = exact {
            return Some((href, Match::Exact));
        }
        let version = hex_number(&ident.version)?;
        known()
            .filter(|&(_, ecu, known)| {
                let on_bus = match ecu.protocol {
                    Protocol::Kwp2000 => bus == Protocol::Kwp2000,
                    Protocol::Iso8 => matches!(bus, Protocol::Iso8 | Protocol::Kwp2000),
                    Protocol::Other => bus == Protocol::Can,
                    Protocol::Can | Protocol::Doip => matches!(bus, Protocol::Can | Protocol::Doip),
                };
                on_bus
                    && (bus == Protocol::Doip || !elsewhere(ecu))
                    && known.matches_case(ident, true, true)
            })
            .filter_map(|(href, _, known)| {
                let distance = hex_number(&known.version)?.abs_diff(version);
                Some((href, (!known.matches_approximately(ident), distance)))
            })
            .min_by_key(|&(_, rank)| rank)
            .map(|(href, _)| (href, Match::Closest))
    }
}

/// Where the database's files are: an archive, or a folder such as DDT2000's data.
enum Files<R> {
    Zip(ZipArchive<R>),
    Folder(PathBuf),
    None,
}

impl<R: Read + Seek> Files<R> {
    /// File `name`, a path with `/`, if there is one.
    fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, DbError> {
        let Some(mut file) = self.open(name)? else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }

    fn open(&mut self, name: &str) -> Result<Option<Box<dyn Read + '_>>, DbError> {
        match self {
            Self::Zip(zip) => match zip.by_name(name) {
                Ok(file) => Ok(Some(Box::new(file))),
                Err(ZipError::FileNotFound) => Ok(None),
                Err(e) => Err(e.into()),
            },
            Self::Folder(_) if !authoring::relative(name) => Err(DbError::Unrecognised),
            Self::Folder(root) => match root.join(name).canonicalize() {
                Ok(path) if path.starts_with(root) => {
                    Ok(Some(Box::new(BufReader::new(File::open(path)?))))
                }
                Ok(_) => Err(DbError::Unrecognised),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            },
            Self::None => Ok(None),
        }
    }

    /// The paths of the files in folder `dir` (ending in `/`), leaving out
    /// subfolders and names that aren't text.
    fn names_in(&self, dir: &str) -> Result<Vec<String>, DbError> {
        match self {
            Self::Zip(zip) => Ok(zip
                .file_names()
                .filter_map(Result::ok)
                .filter(|name| {
                    name.strip_prefix(dir)
                        .is_some_and(|file| !file.is_empty() && !file.contains('/'))
                })
                .map(|name| name.into_owned())
                .collect()),
            Self::Folder(root) => {
                let entries = match fs::read_dir(root.join(dir)) {
                    Ok(entries) => entries,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
                    Err(e) => return Err(e.into()),
                };
                let mut names = Vec::new();
                for entry in entries {
                    let entry = entry?;
                    if let (true, Ok(name)) = (
                        entry.file_type()?.is_file(),
                        entry.file_name().into_string(),
                    ) {
                        names.push(format!("{dir}{name}"));
                    }
                }
                Ok(names)
            }
            Self::None => Ok(Vec::new()),
        }
    }
}

fn hex_number(text: &str) -> Option<u64> {
    u64::from_str_radix(text.trim(), 16).ok()
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    const INDEX: &str = r#"{
        "UCH_X84.json": {"ecuname": "UCH X84", "group": "UCH", "protocol": "CAN", "address": "26",
            "projects": ["X84", "x95"], "autoidents": [
                {"diagnostic_version": "0C", "supplier_code": "SUPPLIER A", "soft_version": "0812", "version": "0102"}]},
        "UCH_X84_V2.json": {"ecuname": "UCH X84 V2", "group": "UCH", "protocol": "CAN", "address": "26",
            "projects": ["X84"], "autoidents": [
                {"diagnostic_version": "0C", "supplier_code": "SUPPLIER A", "soft_version": "0812", "version": "0105"}]},
        "INJ.json": {"ecuname": "Injection", "group": "Injection", "protocol": "KWP2000", "address": "7A",
            "projects": ["X84"], "autoidents": [
                {"diagnostic_version": "01", "supplier_code": "SAGEM", "soft_version": "4000", "version": "0001"}]},
        "NOIDENT.json": {"ecuname": "Airbag", "group": "Airbag", "protocol": "CAN", "address": "2C",
            "projects": [], "autoidents": []}
    }"#;

    pub(super) fn zip(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        let mut archive = writer.finish().unwrap();
        archive.set_position(0);
        archive
    }

    fn database() -> Database<Cursor<Vec<u8>>> {
        Database::from_reader(zip(&[
            ("db.json", INDEX),
            (
                "UCH_X84.json",
                r#"{"ecuname": "UCH X84", "devices": [], "requests": [], "data": {}}"#,
            ),
            (
                "UCH_X84.json.layout",
                r#"{"categories": {"Main": ["Doors"]}, "screens": {"Doors": {}}}"#,
            ),
            (
                "INJ.json",
                r#"{"ecuname": "Injection", "devices": [], "requests": []}"#,
            ),
        ]))
        .unwrap()
    }

    fn ident(diag: &str, supplier: &str, soft: &str, version: &str) -> AutoIdent {
        AutoIdent {
            diagnostic_version: diag.into(),
            supplier_code: supplier.into(),
            soft_version: soft.into(),
            version: version.into(),
        }
    }

    #[test]
    fn loads_definitions_and_layouts() {
        let mut db = database();
        assert_eq!(db.ecus["INJ.json"].protocol, Protocol::Kwp2000);
        assert_eq!(db.ecu_file("UCH_X84.json").unwrap().name, "UCH X84");
        assert_eq!(
            db.layout("UCH_X84.json").unwrap().unwrap().categories["Main"],
            ["Doors"]
        );
        assert!(db.layout("INJ.json").unwrap().is_none());
        assert!(matches!(
            db.ecu_file("NOIDENT.json"),
            Err(DbError::Missing(_))
        ));
        assert!(matches!(db.ecu_file("INJ.json"), Err(DbError::Json { .. })));
    }

    #[test]
    fn finds_pictures() {
        let mut db = Database::from_reader(zip(&[
            ("db.json", "{}"),
            ("graphics/Doors/Front.GIF", "front"),
            ("graphics/seat.gif", "seat"),
        ]))
        .unwrap();
        assert_eq!(db.picture("Doors\\Front").unwrap().unwrap(), b"front");
        assert_eq!(db.picture("seat").unwrap().unwrap(), b"seat");
        assert!(db.picture("Doors").unwrap().is_none());
    }

    #[test]
    fn reads_ddt2000_archives() {
        let ecu = crate::db::xml::tests::ECU;
        let mut db = Database::from_reader(zip(&[
            ("ecus/eculist.xml", "<ecus/>"),
            ("ecus/test.xml", ecu),
            ("ecus/no_target.xml", "<xml><Datas/></xml>"),
            ("graphics/test.xml", ecu),
        ]))
        .unwrap();
        assert_eq!(db.ecus.keys().collect::<Vec<_>>(), ["test.xml"]);
        let entry = &db.ecus["test.xml"];
        assert_eq!(
            (entry.address.as_str(), entry.protocol),
            ("26", Protocol::Can)
        );
        assert!(entry.is_for("X84"));
        assert_eq!(db.ecu_file("test.xml").unwrap().obd.send_id, "745");
        let layout = db.layout("test.xml").unwrap().unwrap();
        assert_eq!(layout.categories["Main"], ["Speed"]);
        assert!(matches!(db.ecu_file("other.xml"), Err(DbError::Missing(_))));
    }

    #[test]
    fn reads_ddt2000_folders() {
        let data = std::env::temp_dir().join(format!("diagally-ddt2000-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        for (name, text) in [
            ("ecus/eculist.xml", "<ecus/>"),
            ("ecus/test.xml", crate::db::xml::tests::ECU),
            ("ecus/no_target.xml", "<xml><Datas/></xml>"),
            ("ecus/old/other.xml", crate::db::xml::tests::ECU),
            ("graphics/sub/pic.GIF", "GIF89a"),
        ] {
            let path = data.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        for opened in [data.clone(), data.join("ecus").join("eculist.xml")] {
            let mut db = Database::open(&opened).unwrap();
            assert_eq!(db.ecus.keys().collect::<Vec<_>>(), ["test.xml"]);
            assert_eq!(db.ecu_file("test.xml").unwrap().obd.send_id, "745");
            let layout = db.layout("test.xml").unwrap().unwrap();
            assert_eq!(layout.categories["Main"], ["Speed"]);
            assert_eq!(db.picture(r"sub\pic").unwrap().unwrap(), b"GIF89a");
            assert_eq!(db.picture("none").unwrap(), None);
        }
        let not_data = Database::open(data.join("graphics"));
        fs::remove_dir_all(&data).unwrap();
        assert!(matches!(not_data, Err(DbError::Unrecognised)));
    }

    #[test]
    fn rejects_archives_without_index() {
        assert!(matches!(
            Database::from_reader(zip(&[("other.json", "{}")])),
            Err(DbError::Unrecognised)
        ));
        assert!(matches!(
            Database::from_reader(Cursor::new(b"not a zip".to_vec())),
            Err(DbError::Zip(_))
        ));
    }

    /// Ported from ddt4all's tests/unit/core/ecu/test_ecu_database.py.
    #[test]
    fn keeps_full_project_codes() {
        let index = r#"{"test.json": {"group": "UCH", "protocol": "CAN", "projects": ["X95PH2"],
            "address": "26", "ecuname": "Test ECU", "autoidents": []}}"#;
        let db = Database::from_reader(zip(&[("db.json", index)])).unwrap();
        assert_eq!(
            db.addresses_for_project("X95PH2"),
            BTreeSet::from([(Protocol::Can, "26")])
        );
        assert!(db.addresses_for_project("X95").is_empty());
    }

    #[test]
    fn lists_addresses_per_project_ignoring_case() {
        let db = database();
        assert_eq!(
            db.addresses_for_project("x84"),
            BTreeSet::from([(Protocol::Can, "26"), (Protocol::Kwp2000, "7A")])
        );
        assert_eq!(
            db.addresses_for_project("X95"),
            BTreeSet::from([(Protocol::Can, "26")])
        );
    }

    #[test]
    fn identifies_exact_match_by_prefix() {
        let db = database();
        let reported = ident("0c", " SUPPLIER A  ", "0812AB", "0105");
        assert_eq!(
            db.identify(Protocol::Can, "26", &reported),
            Some(("UCH_X84_V2.json", Match::Exact))
        );
        let injection = ident("01", "SAGEM", "4000", "0001");
        assert_eq!(
            db.identify(Protocol::Kwp2000, "7A", &injection),
            Some(("INJ.json", Match::Exact))
        );
    }

    #[test]
    fn falls_back_to_nearest_version() {
        let db = database();
        let closest = |version| {
            db.identify(
                Protocol::Can,
                "26",
                &ident("0C", "SUPPLIER A", "0812", version),
            )
        };
        assert_eq!(closest("0104"), Some(("UCH_X84_V2.json", Match::Closest)));
        assert_eq!(closest("0103"), Some(("UCH_X84.json", Match::Closest)));
        assert_eq!(closest("XYZ"), None);
        // A different diagnostic version cannot establish a close match.
        let other_diag = ident("0D", "SUPPLIER A", "0812", "0102");
        assert_eq!(db.identify(Protocol::Can, "26", &other_diag), None);
        let padded = ident("0C", "supplier a\u{ff}", "0812", "0104");
        assert_eq!(
            db.identify(Protocol::Can, "26", &padded),
            Some(("UCH_X84_V2.json", Match::Closest))
        );
        assert_eq!(
            db.identify(Protocol::Doip, "A1", &padded),
            Some(("UCH_X84_V2.json", Match::Closest))
        );
    }

    #[test]
    fn prefers_matching_case_before_folding() {
        let mut db = database();
        db.ecus.get_mut("UCH_X84_V2.json").unwrap().autoidents[0] =
            ident("0C", "supplier a", "0812", "0102");
        for (supplier, expected) in [
            ("supplier a", "UCH_X84_V2.json"),
            ("Supplier A", "UCH_X84.json"),
        ] {
            assert_eq!(
                db.identify(Protocol::Can, "26", &ident("0C", supplier, "0812", "0102")),
                Some((expected, Match::Exact))
            );
        }
    }

    #[test]
    fn prefers_the_responding_address_before_matching_case() {
        let mut db = database();
        let elsewhere = db.ecus.get_mut("UCH_X84_V2.json").unwrap();
        elsewhere.address = "27".into();
        elsewhere.autoidents[0] = ident("0C", "supplier a", "0812", "0102");
        let reported = ident("0C", "supplier a", "0812", "0102");
        assert_eq!(
            db.identify(Protocol::Can, "26", &reported),
            Some(("UCH_X84.json", Match::Exact))
        );
        // An Ethernet logical address may have no matching database entry.
        assert_eq!(
            db.identify(Protocol::Doip, "A1", &reported),
            Some(("UCH_X84_V2.json", Match::Exact))
        );
    }

    #[test]
    fn only_matches_definitions_for_the_bus() {
        let db = database();
        assert_eq!(
            db.identify(
                Protocol::Kwp2000,
                "26",
                &ident("0C", "SUPPLIER A", "0812", "0102")
            ),
            None
        );
        assert_eq!(
            db.identify(Protocol::Can, "7A", &ident("01", "SAGEM", "4000", "0001")),
            None
        );
        assert_eq!(
            db.identify(Protocol::Can, "26", &ident("0C", "OTHER", "0812", "0102")),
            None
        );
    }

    #[test]
    fn prefers_definitions_at_the_ecus_address() {
        let entry = |address: &str, version: &str| {
            format!(
                r#"{{"ecuname": "Radar", "group": "Radar", "protocol": "CAN", "address": "{address}",
                "projects": ["X84"], "autoidents": [{{"diagnostic_version": "10",
                "supplier_code": "RADAR", "soft_version": "R1", "version": "{version}"}}]}}"#
            )
        };
        let index = format!(
            r#"{{"LEFT.json": {}, "LEFT_NEAR.json": {}, "RIGHT.json": {}}}"#,
            entry("63", "0100"),
            entry("63", "0104"),
            entry("64", "0100")
        );
        let db = Database::from_reader(zip(&[("db.json", index.as_str())])).unwrap();
        let reported = |version| ident("10", "RADAR", "R1", version);
        assert_eq!(
            db.identify(Protocol::Can, "64", &reported("0100")),
            Some(("RIGHT.json", Match::Exact))
        );
        // At an address with none, the first in the database.
        assert_eq!(
            db.identify(Protocol::Can, "65", &reported("0100")),
            Some(("LEFT.json", Match::Exact))
        );
        // At the address, before a nearer version elsewhere.
        assert_eq!(
            db.identify(Protocol::Can, "64", &reported("0105")),
            Some(("RIGHT.json", Match::Closest))
        );
        assert_eq!(db.identify(Protocol::Can, "65", &reported("0105")), None);
    }

    #[test]
    fn ethernet_definitions_also_fit_ecus_on_can() {
        let db = Database::from_reader(zip(&[(
            "db.json",
            r#"{"GW.json": {"ecuname": "Gateway", "group": "Gateway", "protocol": "",
                "address": "D4", "projects": ["X84"], "autoidents": [
                {"diagnostic_version": "10", "supplier_code": "GW", "soft_version": "S1", "version": "0100"}]}}"#,
        )]))
        .unwrap();
        for bus in [Protocol::Doip, Protocol::Can, Protocol::Kwp2000] {
            assert_eq!(
                db.identify(bus, "D4", &ident("10", "GW", "S1", "0100")),
                Some(("GW.json", Match::Exact)),
                "{bus:?}"
            );
        }
        for bus in [Protocol::Doip, Protocol::Can] {
            assert_eq!(
                db.identify(bus, "D4", &ident("10", "GW", "S1", "0101")),
                Some(("GW.json", Match::Closest)),
                "{bus:?}"
            );
        }
        assert_eq!(
            db.identify(Protocol::Kwp2000, "D4", &ident("10", "GW", "S1", "0101")),
            None
        );
    }
}
