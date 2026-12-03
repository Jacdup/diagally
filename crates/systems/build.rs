//! Embeds every system in data/, so adding a system is adding a file.

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-changed=data");
    let mut names: Vec<String> = fs::read_dir("data")
        .expect("data/ holds the systems")
        .map(|entry| entry.expect("data/ is readable").file_name())
        .filter_map(|name| name.into_string().ok())
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    let files: String = names
        .iter()
        .map(|name| {
            format!("include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/data/\", {name:?})),\n")
        })
        .collect();
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(out.join("built_in.rs"), format!("[\n{files}]\n")).expect("OUT_DIR is writable");
}
