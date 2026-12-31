//! Generates `schema.json` at the repository root (or a custom path).

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_path = match std::env::args_os().nth(1) {
        Some(arg) => PathBuf::from(arg),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()?
            .join("schema.json"),
    };
    nexus_core::config::write_schema_to(&out_path)?;
    println!("Wrote schema to {}", out_path.display());
    Ok(())
}
