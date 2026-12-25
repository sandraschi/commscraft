# Architecture

Three tiers in one Cargo workspace.

| Tier | Crate | Binary | Responsibility |
|------|-------|--------|----------------|
| L1 | `crates/commscraft-core` | lib | Unified domain model, WAL SQLite store (inbound TTL, outbox ledger, allowlist, notify routes, dedupe threads, approvals, rules, telemetry), Universal Fleet Notify Bus, DevCraft bridge, Memops distiller + reaction engine, native Rust adapters. Zero UI/CLI/MCP deps. |
| L2 | `crates/commscraft-mcp` | `commscraft-mcp` | Pure stdio MCP `2024-11-05` server + `--json` CLI (`commscraft-mcp tool <name> ...`). Exposes two portmanteau tools: `commscraft_ops` and `commscraft_discord`. |
| L3 | `crates/commscraft-app` | `commscraft` | Native `egui`/`eframe` `0.37` desktop cockpit calling L1 in-process. High-contrast dark/light skins, `Ctrl+Wheel` zoom, `Ctrl+K` command palette, `--smoke` headless mode. |

## Principles

- **Zero localhost HTTP sidecar ports.** L3 (`commscraft`) calls L1 (`commscraft-core`) directly in-process; L2 (`commscraft-mcp`) speaks pure JSON-RPC MCP `2024-11-05` over `stdio` (all logs to `stderr`) and exposes `--json` CLI parity.
- **Zero-panic lint gate:** `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::unimplemented`, `clippy::todo` all set to `deny`.
- **Direct protocols:** `reqwest` (rustls), `tokio`, `tokio-tungstenite`, `rusqlite` `0.43` (WAL mode, bundled SQLite), `serde_json`, `clap`, `eframe`/`egui` `0.37`.
