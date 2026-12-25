# Features and their status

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
| L3 `egui`/`eframe` Desktop Cockpit (13 pages, Chats messenger page, Needs me page, Chat Dock `Ctrl+J`, Broadcast Prism SVG + GPU brand mark, 64x64 native icon, 15 skins (4 own, 11 shared by the craft apps), welcome screen, 7 languages, vector rail icons, Today KPI strip, per-adapter pills, 10-item Craft Menu Bar + `switch_on_hover` + Tabbed Help Center + `HELP.md` + `Ctrl+B` sidebar + `F1` shortcuts, GPU telemetry chart, `ui.json` prefs, `Ctrl+K`, `Ctrl+Wheel`, `--smoke`, `#![forbid(unsafe_code)]`) | Implemented | Zero localhost HTTP ports |
| Release Packaging (`scripts/release.ps1`, `installer/installer.nsi`, plain exes + NSIS setup + `SHA256SUMS.txt`) | Implemented | Current-user NSIS, no admin UAC |
| Calls page (sound, cameras of others, chat, hands, waiting room, screen and window sharing, browser guests) | Partial | [MeetCraft](https://github.com/libr3andr3/meetcraft) by yaya.tech, see [ATTRIBUTION.md](../ATTRIBUTION.md). Needs a meeting server, a separate program. No echo cancellation: use headphones. On Windows no own camera and no remote control yet. Not on macOS. Not yet tried between two computers |
