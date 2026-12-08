#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("layers");
    match cmd {
        "layers" => match check_layers() {
            Ok(summary) => {
                println!("{summary}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("xtask layers FAILED: {err}");
                ExitCode::FAILURE
            }
        },
        other => {
            eprintln!("Unknown xtask subcommand '{other}'. Supported: layers");
            ExitCode::FAILURE
        }
    }
}

fn check_layers() -> Result<String, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .ok_or_else(|| "cannot resolve workspace root".to_string())?;

    // 1. L1 commscraft-core must have zero UI/CLI dependencies.
    let core_toml = fs::read_to_string(root.join("crates/commscraft-core/Cargo.toml"))
        .map_err(|e| format!("read core Cargo.toml: {e}"))?;
    for forbidden in ["egui", "eframe", "clap", "tauri"] {
        if core_toml.contains(forbidden) {
            return Err(format!(
                "L1 commscraft-core/Cargo.toml contains forbidden dependency '{forbidden}'"
            ));
        }
    }

    // 2. Zero relative sibling ../../../ path dependencies anywhere.
    for rel in [
        "Cargo.toml",
        "crates/commscraft-core/Cargo.toml",
        "crates/commscraft-mcp/Cargo.toml",
        "crates/commscraft-app/Cargo.toml",
        "xtask/Cargo.toml",
    ] {
        let body = fs::read_to_string(root.join(rel)).map_err(|e| format!("read {rel}: {e}"))?;
        if body.contains("../../../") || body.contains("..\\..\\..\\") {
            return Err(format!(
                "{rel} contains forbidden sibling '../../../' path dependency (Pitfall 1)"
            ));
        }
    }

    // 3. #![forbid(unsafe_code)] in all 3 crate roots.
    for rel in [
        "crates/commscraft-core/src/lib.rs",
        "crates/commscraft-mcp/src/main.rs",
        "crates/commscraft-app/src/main.rs",
    ] {
        let body = fs::read_to_string(root.join(rel)).map_err(|e| format!("read {rel}: {e}"))?;
        if !body.contains("#![forbid(unsafe_code)]") {
            return Err(format!("{rel} missing #![forbid(unsafe_code)]"));
        }
    }

    // 4. Every .rs file under crates/ must be < 600 lines.
    let mut checked = 0_usize;
    let mut max_lines = 0_usize;
    walk_rs(&root.join("crates"), &mut checked, &mut max_lines)?;

    Ok(format!(
        "xtask layers OK: L1 clean, zero sibling path deps, forbid(unsafe_code) verified, {checked} .rs files all < 600 lines (max {max_lines})"
    ))
}

fn walk_rs(dir: &Path, count: &mut usize, max_lines: &mut usize) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            walk_rs(&path, count, max_lines)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let text =
                fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let lines = text.lines().count();
            *count += 1;
            if lines > *max_lines {
                *max_lines = lines;
            }
            if lines >= 600 {
                return Err(format!(
                    "{} has {lines} lines (limit < 600)",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}
