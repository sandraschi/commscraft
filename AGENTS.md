# commscraft -- AGENTS.md

Pure-Rust ArtCraft unified communications cockpit and MCP server covering all real-time and social comms except email (`email-mcp` / `emailops` stays separate).

## Architecture (3-Tier Cargo Workspace, `resolver = "2"`)

- `crates/commscraft-core` (L1): domain model, WAL SQLite store, notify bus, DevCraft bridge, Memops distiller, native Rust adapters (Discord REST + Gateway WS, Telegram Bot API, Slack Web API + webhook, honest `not_implemented` stubs for Matrix/Bluesky/Mastodon/Teams/WhatsApp/Signal). Zero UI/CLI/MCP deps.
- `crates/commscraft-mcp` (L2): pure stdio MCP `2024-11-05` server (stdout is 100% JSON-RPC; all logs to stderr) plus `--json` CLI (`commscraft-mcp tool <name> ...`). Two portmanteau tools: `commscraft_ops` and `commscraft_discord`.
- `crates/commscraft-app` (L3): native `egui`/`eframe` `0.37` desktop cockpit calling L1 in-process. Zero localhost HTTP sidecar ports.

## Hard Rules

- Zero-panic lint gate: `unwrap_used`, `expect_used`, `panic`, `unimplemented`, `todo` all `deny`.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` must pass clean.
- `cargo fmt --all --check` must pass clean.
- Keep all `.rs` files modular (< 600 lines).
- Single trunk on `main`, LF line endings, max 10 files per commit, `Cargo.lock` committed.
- Never commit `target/`, `dist/`, `data/`, `*.exe`, `*.zip`, `*.pdb`, `*.bak`, `.env`.
- No em-dashes anywhere in code, docs, or commit messages.
