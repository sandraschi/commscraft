# commscraft

Pure-Rust ArtCraft unified communications cockpit and MCP server covering **all real-time and social comms except email** (`email-mcp` / `emailops` remains separate).

- **Zero localhost HTTP sidecar ports.** L3 (`commscraft`) calls L1 (`commscraft-core`) directly in-process; L2 (`commscraft-mcp`) speaks pure JSON-RPC MCP `2024-11-05` over `stdio` (all logs to `stderr`) and exposes `--json` CLI parity.
- **Zero-panic lint gate:** `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::unimplemented`, `clippy::todo` all set to `deny`.
- **Direct protocols:** `reqwest` (rustls), `tokio`, `tokio-tungstenite`, `rusqlite` `0.43` (WAL mode, bundled SQLite), `serde_json`, `clap`, `eframe`/`egui` `0.37`.

## Architecture (3-Tier Cargo Workspace)

| Tier | Crate | Binary | Responsibility |
|------|-------|--------|----------------|
| L1 | `crates/commscraft-core` | lib | Unified domain model, WAL SQLite store (inbound TTL, outbox ledger, allowlist, notify routes, dedupe threads, approvals, rules, telemetry), Universal Fleet Notify Bus, DevCraft bridge, Memops distiller + reaction engine, native Rust adapters. Zero UI/CLI/MCP deps. |
| L2 | `crates/commscraft-mcp` | `commscraft-mcp` | Pure stdio MCP `2024-11-05` server + `--json` CLI (`commscraft-mcp tool <name> ...`). Exposes two portmanteau tools: `commscraft_ops` and `commscraft_discord`. |
| L3 | `crates/commscraft-app` | `commscraft` | Native `egui`/`eframe` `0.37` desktop cockpit calling L1 in-process. High-contrast dark/light skins, `Ctrl+Wheel` zoom, `Ctrl+K` command palette, `--smoke` headless mode. |

## Feature Matrix (Honest Status)

"Implemented" means code-complete and tested against local mock servers. Only Discord (REST and Gateway) has been confirmed against the real service so far (see "Live verification" below).

| Area | Status | Notes |
|------|--------|-------|
| WAL SQLite Store (inbox TTL + FTS5 full-text search, outbox + retry, allowlist, routes, dedupe threads, approvals, rules, scheduled jobs, telemetry) | Implemented | Bundled `rusqlite` `0.43` in WAL mode with FTS5 |
| Cross-Adapter Broadcast (`broadcast`) & Outbox Retry (`outbox_retry`) | Implemented | Allowlist-enforced multi-adapter fan-out + durable retry |
| Scheduled Comms Jobs (`schedule_upsert`/`list`/`delete`/`run_due`) & Live Listeners (Discord Gateway, Slack Socket Mode, Telegram long polling) | Implemented | Run while the desktop app is open; reconnect on their own; real state shown in Bridge & Rules |
| Owner Accounts (`owner_list`/`owner_set`/`owner_remove`, `COMMSCRAFT_OWNER_IDS`) | Implemented | Only owners can run `!` commands, resolve approvals or trigger reaction workflows from chat |
| Automation Rule Engine (`rules_upsert`, `rules_evaluate`; actions `notify`, `notify_<topic>`, `memops_distill`, `devcraft_todo`, `bookmark`), Legacy DB Migrator (`migrate_legacy` from `discord-mcp`/`comms-mcp`), & Non-Secret Snapshot Export (`export_snapshot`) | Implemented | Read-only legacy migration + safe JSON backup |
| Contacts Directory (`contact_*`), Message Templates (`template_*`), Snapshot Import (`import_snapshot`), Inbound Webhook Ingestion (`ingest_webhook` for Teams / WhatsApp / generic relay) | Implemented (v0.10.0) | Constant-time HMAC-SHA256 verification (WhatsApp `X-Hub-Signature-256`, Teams `HMAC <base64>`, generic); no HTTP port is opened, the caller relays payloads |
| Architectural Layer Gate (`cargo xtask layers`) | Implemented | Verifies L1 purity, zero `../../../` deps, `#![forbid(unsafe_code)]`, all `.rs` < 600 lines |
| Universal Fleet Notify Bus (`repo:*` / `topic:*` / `default`, severity embeds, rate limiter, `dedupe_key` threads) | Implemented | Dry-run + live dispatch |
| DevCraft Bridge (`devcraft-mcp tool ...`, morning digest, repo-channel auto-mapper, CI dedupe router, `!todo`/`!claim`/`!release`/`!status`/`!ci`, remote approvals) | Implemented | Invokes local `devcraft-mcp.exe` |
| Craft-Biz / SMBCraft Bridge (`biz_status`, `biz_invoices`, `biz_tasks`, `biz_notify_event` -> `topic:biz`, invoice reminder drafts) | Implemented | Invokes local `smbcraft-mcp.exe` (zero sibling path deps) |
| Local-First AI Chat Dock (`Ctrl+J`, 6-part skill preprompt, native tool calling, read-only auto-run, explicit Allow-once/Deny confirm cards, View Prompt, JSONL transcripts) | Implemented | Ollama / LM Studio / OpenAI-compat; errors never fake text |
| AI Comms Workflows (`ai_triage_inbox`, `ai_draft_reply`, `ai_daily_briefing`) | Implemented | Local-first LLM over sanitized WAL SQLite store |
| Memops Distiller & Reaction Engine (Ollama -> `http://localhost:10705`, emoji workflows) | Implemented | Clean raw-transcript fallback when Ollama is offline |
| Discord Adapter (REST: guilds, channels, tree, messages, edit/delete, pins, reactions, threads, forums, roles, permission overwrites, bans, timeouts, invites, webhooks, audit log) | Implemented | Direct REST v10 |
| Discord Gateway WS (`HELLO`, `HEARTBEAT`, `IDENTIFY`, `RECONNECT`, `INVALID_SESSION`, `MESSAGE_CREATE`, `MESSAGE_REACTION_ADD`, exponential backoff + watcher bridge) | Implemented | Direct `tokio-tungstenite` WS |
| Telegram Adapter (Bot API: `getMe`, `getUpdates`, `sendMessage`, reply, `setMessageReaction`) | Implemented | Direct Bot API |
| Slack Adapter (Web API + incoming webhook + Socket Mode WS `apps.connections.open` / ACK / events) | Implemented | Direct Web API + `tokio-tungstenite` |
| Matrix Adapter (Client-Server API v3: `whoami`, `joined_rooms`, `room_messages`, `send_message`, `send_reaction`) | Implemented | Direct REST v3 |
| Bluesky Adapter (AT Protocol XRPC: `createSession`, `createRecord`, `getAuthorFeed`, `listNotifications`) | Implemented | Direct ATProto XRPC |
| Mastodon Adapter (REST v1: `verify_credentials`, `post_status`, `home_timeline`, `notifications`, `favourite`) | Implemented | Direct REST v1 |
| Signal Bridge (`signal-cli-rest-api`: `POST /v2/send` + `GET /v1/receive/{number}`) | Implemented | Direct local REST bridge |
| Microsoft Teams Bridge (Adaptive Card Incoming Webhook / Workflow URL) | Partial | Outbound send implemented; history pull returns explicit `not_implemented` |
| WhatsApp Cloud API Bridge (`POST /{phone_number_id}/messages`) | Partial | Outbound send implemented; history pull returns explicit `not_implemented` |
| L2 MCP `2024-11-05` stdio server + `--json` CLI + bundled `skill://commscraft` MCP resource & `commscraft_skill_read` tool + `skills` CLI | Implemented | `commscraft_ops` + `commscraft_discord` + `commscraft_skill_read` + `resources/list`/`read` (`-32002`) |
| L3 `egui`/`eframe` Desktop Cockpit (13 pages, Chats messenger page, Needs me page, Chat Dock `Ctrl+J`, Broadcast Prism SVG + GPU brand mark, 64x64 native icon, 4 studio skins, vector rail icons, Today KPI strip, per-adapter pills, 10-item Craft Menu Bar + `switch_on_hover` + Tabbed Help Center + `HELP.md` + `Ctrl+B` sidebar + `F1` shortcuts, GPU telemetry chart, `ui.json` prefs, `Ctrl+K`, `Ctrl+Wheel`, `--smoke`, `#![forbid(unsafe_code)]`) | Implemented | Zero localhost HTTP ports |
| Release Packaging (`scripts/release.ps1`, `installer/installer.nsi`, plain exes + NSIS setup + `SHA256SUMS.txt`) | Implemented | Current-user NSIS, no admin UAC |
| Calls page (sound, cameras of others, chat, hands, waiting room, screen and window sharing, browser guests) | Partial | [MeetCraft](https://github.com/libr3andr3/meetcraft) by yaya.tech, see [ATTRIBUTION.md](ATTRIBUTION.md). Needs a meeting server, a separate program. No echo cancellation: use headphones. On Windows no own camera and no remote control yet. Not on macOS. Not yet tried between two computers |

![Chats page with mock data](docs/screenshots/chats-dark.png)

## Quick Start

Start the app and connect Telegram, Discord or Slack under **Adapters & Settings**, or copy `.env.example` to `.env` and fill in tokens for the adapters you use (see Configuration notes below for opt-in `COMMSCRAFT_LEGACY_ENV_FILES`).

```powershell
# Lint & format gates
just fmt-check
just check

# Run full workspace test suite (live smoke tests skip by default)
just test

# Run MCP stdio server
just mcp

# Run CLI tool directly
cargo run -p commscraft-mcp -- tool commscraft_ops --operation status --json

# Run desktop cockpit (or headless smoke test)
just smoke
just run
```

## Calls

The **Calls** page starts and joins meetings on a meeting server, which one person in the group runs. It is a separate program from [our MeetCraft fork](https://github.com/sandraschi/meetcraft):

```powershell
cargo run --release -p meetcraft-server -- --bind 192.168.1.20:7400
```

Put that address in **Settings** on the Calls page, choose **New meeting**, and send the invitation. People without CommsCraft join in a browser. The app itself opens no port; the server does (7400, 7401 UDP, 7443). On the plain port the passcode travels unencrypted, so keep to a network you trust, or follow the fork's README for the internet.

## Configuration notes

- Precedence: process env, then `./.env`, then optional extra env files listed in `COMMSCRAFT_LEGACY_ENV_FILES` (path-list separated; opt-in, read-only). Other repos' `.env` files are never read implicitly.
- Sibling binaries (`devcraft-mcp`, `smbcraft-mcp`): `DEVCRAFT_MCP_BIN` / `SMBCRAFT_MCP_BIN`, then `%LOCALAPPDATA%\Programs\<Craft>`, then `PATH`.
- `devcraft_sync_routes` needs `repos_root` (or `COMMSCRAFT_REPOS_ROOT`); `migrate_legacy` takes explicit DB paths or `COMMSCRAFT_LEGACY_DISCORD_DB` / `COMMSCRAFT_LEGACY_COMMS_DB`.

## Live verification

```powershell
$env:COMMSCRAFT_LIVE = "1"
cargo test -p commscraft-core --test live_smoke_tests -- --nocapture
```

Read-only identity and auth checks per adapter (Discord, Telegram, Slack Web API + Socket Mode URL, Matrix, Bluesky, Mastodon). Skipped unless `COMMSCRAFT_LIVE=1`, and each adapter is skipped when its credentials are missing. Nothing is sent or posted. Status: Discord REST passed on 2026-12-08 and a Discord Gateway session on 2026-12-22; the rest are pending credentials. Not covered yet: Slack Socket Mode session, Signal, Teams, WhatsApp (no read-only call available).

## Verification (v0.12.0)

- `cargo test --workspace`: **168 passed, 0 failed, 2 ignored** (includes Matrix `/sync` supervised listener, Matrix Chats history & own-message detection, Matrix media upload `matrix_upload_send`, Chats, Needs me, phone approvals, OS credential store & AI model picker, MCP protocol negotiation, HMAC-SHA256 webhook verification, contacts/templates/snapshot-import/webhook-ingest, supervised listeners, FTS5 search, outbox retry, broadcast, scheduled jobs, LLM/confirm-gate, Craft-Biz bridge, `HELP.md` 7-section ASCII check, headless UI widget/page/Help Center renders, 64x64 RGBA icon, and tofu glyph guard; 2 ignored tests are opt-in OS credential store / wgpu screenshot tests)
- `cargo xtask layers`: **OK** (L1 clean, zero sibling path deps, `#![forbid(unsafe_code)]`, 97 `.rs` files all < 600 lines, max 593)
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: clean
- `cargo fmt --all --check`: clean
- `commscraft --smoke`: `ok=true version=0.12.0 pages=12`
- Release artifacts (`just release-dry` -> gitignored `dist/` + `SHA256SUMS.txt`):
  - `commscraft-mcp.exe`: **10.82 MB**
  - `commscraft.exe`: **26.34 MB**
  - `commscraft-0.12.0-setup.exe` (current-user LZMA NSIS): **10.18 MB**
