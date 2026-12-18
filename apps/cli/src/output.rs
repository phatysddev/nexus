use nexus_core::redact::redact;
use serde_json::Value;

/// Prints a line to stdout after passing through `nexus_core::redact::redact`.
pub fn print_redacted(text: &str) {
    println!("{}", redact(text));
}

/// Prints an error message to stderr after passing through `nexus_core::redact::redact`.
pub fn eprint_redacted(text: &str) {
    eprintln!("error: {}", redact(text));
}

/// Serializes a JSON `Value` as pretty JSON and prints it redacted to stdout.
pub fn print_json(value: &Value) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    print_redacted(&raw);
    Ok(())
}
