# Build Log -- commscraft

Running record of release and NSIS installer builds for `commscraft`.

## 2026-12-23 -- v0.12.0 (Matrix /sync Supervised Listener, Matrix Chats History, Matrix Media Upload)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo xtask layers` OK (97 `.rs` files, max 593 lines), `cargo test --workspace`: **168 passed, 0 failed, 2 ignored**, `commscraft --smoke`: `ok=true version=0.12.0 pages=12`.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **10.82 MB**
  - `commscraft.exe`: **26.34 MB**
  - `commscraft-0.12.0-setup.exe`: **10.18 MB**

## 2026-12-23 -- v0.11.0 (Chats, Needs Me, Phone Approvals, Credential Store, Model Picker, BUG-098 MCP Negotiation, LZMA NSIS Guard)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo xtask layers` OK (96 `.rs` files, max 593 lines), `cargo test --workspace`: **164 passed, 0 failed, 2 ignored**, `commscraft --smoke`: `ok=true version=0.11.0 pages=12`.
- **Installer Upgrades:** Ported `ENSURE_APP_CLOSED` (Pitfalls item I), `SetCompressor /SOLID lzma`, and `HKCU` Add/Remove Programs uninstall registration to `installer/installer.nsi`; installer size dropped from `12.60 MB` to `10.13 MB` despite larger binaries.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **10.66 MB**
  - `commscraft.exe`: **26.14 MB**
  - `commscraft-0.11.0-setup.exe`: **10.13 MB**

## 2026-12-14 -- v0.10.0 (Contacts, Templates, Snapshot Import, Signed Webhook Ingest, L3 UI Parity + NSIS)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo xtask layers` OK (73 `.rs` files, max 580 lines), `cargo test --workspace`: **129 passed, 0 failed, 0 ignored**, `commscraft --smoke` OK.
- **Issues Encountered & Fixed:** `scripts/release.ps1` had a hardcoded `$version = "0.9.0"` causing NSIS to emit `commscraft-0.9.0-setup.exe`; updated to parse `version` dynamically from `Cargo.toml` and purge stale `dist/commscraft-*-setup.exe` before building.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **8.34 MB**
  - `commscraft.exe`: **23.32 MB**
  - `commscraft-0.10.0-setup.exe`: **12.60 MB**

## 2026-12-08 -- v0.9.0 (Legacy Migrator, Rule Engine, Live Slack Watcher, Snapshot Export, xtask Gate)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo xtask layers` OK (64 `.rs` files, max 575 lines), `cargo test --workspace`: **113 passed, 0 failed, 0 ignored**.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **8.13 MB**
  - `commscraft.exe`: **23.03 MB**
  - `commscraft-0.9.0-setup.exe`: **12.43 MB**

## 2026-12-08 -- v0.8.0 (CRAFT_MENU_BAR_STANDARD 10-Item Help Suite + Safe Rust + NSIS)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean (`#![forbid(unsafe_code)]`), `cargo test --workspace`: **103 passed, 0 failed, 0 ignored**.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **8.05 MB**
  - `commscraft.exe`: **22.84 MB**
  - `commscraft-0.8.0-setup.exe`: **12.35 MB**

## 2026-12-07 -- v0.7.0 (FTS5 Search, Outbox Retry, Broadcast, Scheduler, Live Watcher + NSIS)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo test --workspace`: **101 passed, 0 failed, 0 ignored**.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **8.05 MB**
  - `commscraft.exe`: **22.76 MB**
  - `commscraft-0.7.0-setup.exe`: **12.33 MB**

## 2026-12-07 -- v0.6.0 (Chat Dock, AI Workflows, Craft-Biz Bridge + NSIS)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo test --workspace`: **87 passed, 0 failed, 0 ignored**.
- **Issues Encountered & Fixed:** Added `#![recursion_limit = "256"]` to `commscraft-mcp/src/main.rs` for the expanded `serde_json::json!` tool schema.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **7.86 MB**
  - `commscraft.exe`: **21.98 MB**
  - `commscraft-0.6.0-setup.exe`: **11.93 MB**

## 2026-12-07 -- v0.5.0 (UI Trade Dress Release + Current-User NSIS)

- **Pre-build Gates:** `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo test --workspace`: **79 passed, 0 failed, 0 ignored**.
- **Measured Artifacts (gitignored `dist/` + `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **7.56 MB**
  - `commscraft.exe`: **21.10 MB**
  - `commscraft-0.5.0-setup.exe`: **11.63 MB**

## 2026-12-07 -- v0.4.0 (Local Goliath Release + Current-User NSIS)

- **Toolchain:** `rustc 1.100.1`, `cargo 1.100.1`, `makensis.exe` (`C:\Program Files (x86)\NSIS\makensis.exe`).
- **Pre-build Gates:**
  - `cargo fmt --all --check`: clean.
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`: clean (zero warnings; `unwrap_used`/`expect_used`/`panic`/`unimplemented`/`todo` all `deny`).
  - `cargo test --workspace`: **78 passed, 0 failed, 0 ignored**.
- **Issues Encountered & Fixed:**
  - `epaint 0.37` panicked in `headless_render_all_nine_pages_dark_and_light` when dropping `FullOutput.textures_delta` without calling `.clear()`. Fixed by calling `full_output.textures_delta.clear()` in the headless test loop.
- **Measured Artifacts (staged in gitignored `dist/` with `SHA256SUMS.txt`):**
  - `commscraft-mcp.exe`: **7.56 MB**
  - `commscraft.exe`: **21.09 MB**
  - `commscraft-0.4.0-setup.exe`: **11.63 MB** (current-user NSIS, `RequestExecutionLevel user`, zero UAC, installs to `$LOCALAPPDATA\Programs\CommsCraft`).
