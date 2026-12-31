//! Build a fresh manifest from a single release's downloaded, signed assets.
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use serde_json::{Value, json};
use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let repo = args.next().ok_or("expected owner/repository")?;
    let tag = args.next().ok_or("expected tag")?;
    let dir = PathBuf::from(args.next().ok_or("expected release directory")?);
    let version = tag.strip_prefix('v').ok_or("invalid tag")?;
    let config: Value = serde_json::from_str(include_str!(
        "../../../apps/desktop/src-tauri/tauri.conf.json"
    ))?;
    if config["version"] != version || env!("CARGO_PKG_VERSION") != version {
        return Err("tag does not match desktop and core versions".into());
    }
    let key = config["plugins"]["updater"]["pubkey"]
        .as_str()
        .ok_or("no updater key")?;
    let pk = PublicKey::decode(&String::from_utf8(STANDARD.decode(key)?)?)?;
    let mut platforms = serde_json::Map::new();
    for (file, targets) in [
        (
            "NEXUS_universal.app.tar.gz".to_owned(),
            "darwin-aarch64 darwin-x86_64 darwin-aarch64-app darwin-x86_64-app",
        ),
        (
            format!("NEXUS_{version}_amd64.AppImage"),
            "linux-x86_64 linux-x86_64-appimage",
        ),
        (format!("NEXUS_{version}_amd64.deb"), "linux-x86_64-deb"),
        (format!("NEXUS-{version}-1.x86_64.rpm"), "linux-x86_64-rpm"),
        (
            format!("NEXUS_{version}_x64_en-US.msi"),
            "windows-x86_64 windows-x86_64-msi",
        ),
        (
            format!("NEXUS_{version}_x64-setup.exe"),
            "windows-x86_64-nsis",
        ),
    ] {
        let signature = fs::read_to_string(dir.join(format!("{file}.sig")))?;
        let signature = signature.trim();
        let sig = Signature::decode(&String::from_utf8(STANDARD.decode(signature)?)?)?;
        pk.verify(&fs::read(dir.join(&file))?, &sig, false)?;
        for target in targets.split_whitespace() {
            platforms.insert(target.into(),json!({"signature":signature,"url":format!("https://github.com/{repo}/releases/download/{tag}/{file}")}));
        }
    }
    let manifest = json!({"version":version,"platforms":platforms,"pub_date":chrono::Utc::now().to_rfc3339(),"notes":format!("NEXUS {tag}")});
    println!("{}", serde_json::to_string_pretty(&manifest)?);
    Ok(())
}
