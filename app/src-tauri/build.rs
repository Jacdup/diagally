fn main() {
    // Rebuild embedded resources even when only the artwork changed.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
