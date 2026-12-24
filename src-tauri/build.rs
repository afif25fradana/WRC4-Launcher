use std::path::PathBuf;

#[path = "src/pe32_validator.rs"]
#[allow(dead_code)]
mod pe32_validator;

fn main() {
    tauri_build::build();

    if std::env::var_os("CARGO_FEATURE_EMBED_ASI").is_some() {
        println!("cargo::rerun-if-env-changed=WRC4_ASI_EMBED_PATH");
        println!("cargo::rerun-if-changed=src/pe32_validator.rs");

        let manifest_dir = PathBuf::from(
            std::env::var_os("CARGO_MANIFEST_DIR")
                .unwrap_or_else(|| panic!("CARGO_MANIFEST_DIR must be set")),
        );
        let raw_path = std::env::var_os("WRC4_ASI_EMBED_PATH")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                manifest_dir.join("../target/i686-pc-windows-msvc/release/wrc4_asi.dll")
            });
        let candidate = if raw_path.is_absolute() {
            raw_path
        } else {
            manifest_dir.join(raw_path)
        };
        let resolved = std::fs::canonicalize(&candidate).unwrap_or_else(|err| {
            panic!(
                "embed-asi enabled, but failed to resolve wrc4_asi.dll at {}: {err}",
                candidate.display()
            )
        });

        println!("cargo::rerun-if-changed={}", resolved.display());

        let bytes = std::fs::read(&resolved).unwrap_or_else(|err| {
            panic!(
                "embed-asi enabled, but failed to read {}: {err}",
                resolved.display()
            )
        });
        if let Err(reason) = pe32_validator::validate_pe32_17_exports(&bytes) {
            panic!(
                "embed-asi validation failed for {}: {reason}",
                resolved.display()
            );
        }

        println!(
            "cargo::rustc-env=WRC4_ASI_RESOLVED_PATH={}",
            resolved.display()
        );
    }
}
