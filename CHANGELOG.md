# Changelog

All notable changes to `commscraft` are documented in this file.

## [0.2.0] - 2026-12-07

### Added
- Native Rust Tier-1 adapters: Matrix Client-Server API v3 (`adapters/matrix.rs`), Bluesky AT Protocol XRPC (`adapters/bluesky.rs`), and Mastodon REST API v1 (`adapters/mastodon.rs`), wired into unified `send` and `fetch_recent`.
- Discord Gateway WS heartbeat timer, sequence tracking, `RECONNECT` (op=7) / `INVALID_SESSION` (op=9) handling, bounded exponential backoff (`run_gateway_with_reconnect`), and event bridge (`watcher.rs`: `MESSAGE_CREATE` -> sanitized SQLite inbound + mobile `!` commands, `MESSAGE_REACTION_ADD` -> reaction workflows).
- DevCraft repo-channel auto-mapper (`sync_repo_channel_routes` / `devcraft_sync_routes`) matching local repo directories to Discord guild channels.
- L3 desktop cockpit **Matrix & Social** page (`pages/social.rs`, 9 pages total) and **Sync Repo Routes** action on the Fleet page.
- 12 new mocked-HTTP and watcher integration tests (`67 passed, 0 failed` total).

## [0.1.0] - 2026-12-07

### Added
- Initial 3-tier Pure-Rust ArtCraft workspace (`commscraft-core`, `commscraft-mcp`, `commscraft-app`) on `main`.
- WAL-mode SQLite persistence (`store/mod.rs`, `store/fleet.rs`) for sanitized inbound inbox (7-day TTL + prune), durable outbox ledger, per-adapter allowlist, notify routes, deduplicated incident threads, remote approvals, automation rules, and telemetry.
- Universal Fleet Notify Bus (`notify.rs`) with priority route resolution (`explicit > repo > topic > default > env`), severity-styled embeds, rate limiting, and `dedupe_key` thread grouping.
- DevCraft Bridge (`devcraft.rs`) calling `devcraft-mcp.exe tool <NAME>`, morning digest builder, CI failure deduplicated router, mobile `!todo`/`!claim`/`!release`/`!status`/`!ci` parser, and remote approval cards.
- Memops Distiller & Reaction Engine (`distiller.rs`) summarizing via local Ollama and posting notes to `http://localhost:10705/api/v1/main/knowledge/entities`, plus emoji workflows (approve/reject, Memops distill, DevCraft todo, bookmark).
- Direct native Rust adapters for Discord (REST v10 + Gateway WS), Telegram Bot API, and Slack Web API + webhook; honest `not_implemented` stubs for Matrix, Bluesky, Mastodon, Teams, WhatsApp, and Signal.
- L2 pure stdio MCP `2024-11-05` server + `--json` CLI exposing `commscraft_ops` and `commscraft_discord`.
- L3 native `egui`/`eframe` `0.37` desktop cockpit with 8 pages, high-contrast dark/light skins, vector Sun/Moon toggle, `Ctrl+Wheel` zoom, `Ctrl+K` command palette, `--smoke` mode, and tofu glyph guard.
- 55 passing unit and integration tests (mocked HTTP + in-memory SQLite + MCP JSON-RPC + UI contrast/glyph guards).
