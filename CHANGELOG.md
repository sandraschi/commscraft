# Changelog

All notable changes to `commscraft` are documented in this file.

## [Unreleased]

## [0.13.0] - 2026-12-31

### Added
- **Calls page**: MeetCraft's meetings (by yaya.tech, see `ATTRIBUTION.md`) inside CommsCraft, built from a fixed commit of our fork. Nothing runs until the page is opened; a call goes on while other pages are shown. Settings are kept in `calls.json` beside `ui.json`. Not available on macOS yet.
- **Welcome screen** (`welcome.rs`): three starter cards, three pills from real state, "show on startup". Also under **Help** and in the command palette.
- **Seven languages** on `craft-i18n`: English, German, French, Spanish, Japanese, Korean, Chinese; all but English are machine translations that nobody reviewed yet. The choice is in the settings, default is the language of the system. See `docs/i18n.md`.
- **11 shared skins** from `craft-biz-ui` next to the four own ones; a test checks the contrast of all 15.
- `Ctrl+,` opens the settings.
- `docs/` with features, calls, configuration, tools, architecture, testing, troubleshooting, languages, PRD and roadmap; `llms.txt`, `CHANGELOG_LATEST.md`, `craft-gates.toml`.

### Changed
- README shortened; its details moved to `docs/`.

### Fixed
- The programs start on a Windows without the Visual C++ runtime. Before, they needed `VCRUNTIME140.dll` and did not start on a fresh Windows.
- No black console window beside the app, and none flashes up when it runs a helper program.
- The tiles on Today ran out of the window when their texts were long.
- Choosing a skin or resetting the zoom on the settings page is saved at once.

## [0.12.0] - 2026-12-23

### Added
- **Matrix `/_matrix/client/v3/sync` supervised listener** (`adapters/matrix.rs`, `listeners.rs`): long-polls Matrix rooms with persistent `matrix_sync_next_batch` resume token in SQLite, updates room names, and routes inbound messages and reactions through the shared owner-security pipeline (`!` commands, approvals, rules, Needs me mentions, desktop notifications).
- **Matrix native Chats support** (`chats.rs`): Matrix joins `SYNCED_KINDS` alongside Discord and Slack; `chat_sync` populates joined rooms with resolved room names and `chat_history` renders messages with own-account detection.
- **Matrix media upload & send** (`adapters/matrix.rs`, `bus_v10.rs`, `mcp.rs`): new `matrix_upload_send` op (`POST /_matrix/media/v3/upload` + `m.image`/`m.audio`/`m.video`/`m.file` send), allowlist-gated, outbox-tracked, with `dry_run` support and automatic MIME detection.
- 4 new integration tests in `v12_matrix_sync_media_tests.rs` (**168 passed, 0 failed, 2 ignored**).

## [0.11.0] - 2026-12-23

### Security
- The first decision on an approval is final. A later tap or call used to overwrite it.
- Decisions made through MCP or the CLI are recorded as made by an agent; they could be signed with any name.
- **Owner accounts:** `!` commands, approval reactions and reaction workflows arriving from chat now run only for accounts listed as owner (`owner_set`, **Bridge & Rules > My Accounts**, or `COMMSCRAFT_OWNER_IDS`). Before this, anyone who could post where the bot reads could run `!todo`, `!claim` or `!release`, and anyone who could react could resolve an approval. With no owner set, all of these are refused.
- **AI chat dock confirm card:** `dry_run: true` skips the card only for operations that honour it. It used to skip the card for every operation, including `approval_resolve` and `allowlist_set`. `export_snapshot` with `out_path` now needs confirmation too.
- Network errors no longer include the request URL, which contains the bot token for Telegram.

### Added
- **Connect accounts** on the settings page: Telegram, Discord and Slack tokens are saved in the operating system's credential store and used at once, without a restart. The environment and `.env` still win. No MCP or CLI operation can read them.
- **AI model picker** listing the models your local server offers; cloud models are marked. Op `ai_models`.
- **Needs me page**: open approvals, unread mentions and direct messages, and failed CI runs in one list. CI shows one entry per repo, workflow and branch, and says how old DevCraft's data is.
- **Approvals from the phone**: Telegram owners get a private message with Approve and Reject buttons, Discord cards come with both reactions ready to tap, and `!pending`, `!approve <code>` and `!reject <code>` work on every platform with a listener. Posted cards show the outcome.
- **Catch me up** (`ai_catch_up`): the configured local model summarizes unread conversations and leaves them unread.
- Ops `needs_me`, `needs_me_hide` and `approval_get`; with `wait_secs` (up to 50) an agent can wait for the decision.
- Desktop notification when an agent asks for approval, also from another process.
- **Chats page**, now the start page: conversations on the left with names and unread counts, messages in the middle, reply box below. Enter sends; a failed send keeps the text. Works for Discord, Telegram and Slack. The older pages are grouped under Admin and Platform Tools.
- Desktop notifications for new messages while the window is not in front (switch under **Bridge & Rules**).
- Ops `chat_list`, `chat_sync`, `chat_history` and `chat_mark_read`.
- **Supervised listeners** (`listeners.rs`) for Discord, Slack and, new, Telegram. They start with the app, reconnect with backoff for as long as it runs, stop only on errors a retry cannot fix, and show their real state.
- **Scheduler:** scheduled jobs now fire on their own while the app is open. Each run is claimed atomically, so two CommsCraft processes never send it twice.
- `!` commands are answered in the channel they came from. Discord direct messages work too.
- Live test for the Discord Gateway; passed on 2026-12-22.
- **MCP protocol negotiation (BUG-098)**: `initialize` now echoes any supported client `protocolVersion` (`2026-07-28`, `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`) instead of returning a fixed revision.
- **Current-user NSIS installer hardening (Pitfalls item I)**: `installer/installer.nsi` now asks the user to close a running `commscraft.exe` before install/uninstall (never force-kills), uses solid LZMA compression (`10.13 MB`), and registers HKCU Add/Remove Programs entries.

### Fixed
- AI features failed with a bare HTTP 404 when the default model was not installed. The error now says what to do, and the settings page warns.
- A dry run of `approval_create` no longer creates a real approval.
- CI alerts name the right workflow and branch; they always said `ci` and `main`.
- Umlauts, Japanese and other non-ASCII letters are kept in stored text and Memops notes; they used to become `?`.
- Messages made only of embeds or attachments (CI bots, for example) are no longer shown as empty.
- Matched automation rules now act (`notify`, `notify_<topic>`, `memops_distill`, `devcraft_todo`, `bookmark`). They used to be evaluated and dropped. Unknown triggers and actions are rejected when saving.
- Reaction workflows use the text of the message reacted to instead of an empty string.
- Scheduled messages go through the allowlist and the outbox; `next_run_at` accepts any UTC offset.
- Dry runs of `send`, approvals and bookmarks no longer change anything.
- Redelivered messages are stored and acted on once; bot messages never trigger rules; commands older than 10 minutes are not run.

## [0.10.0] - 2026-12-14

### Added
- **Contacts directory** (`store/directory.rs`, ops `contact_upsert` / `contact_list` / `contact_delete` / `contact_resolve`): one record per person with tags, notes, preferred adapter/target and a per-adapter `handles` map; resolve by id, name substring or handle, optionally scoped to one adapter.
- **Message templates** (`templates.rs`, ops `template_upsert` / `template_list` / `template_delete` / `template_render` / `template_send`): `{{var}}` placeholders with strict or lenient rendering; `template_send` is allowlist-gated, records to the outbox and supports `dry_run`.
- **Snapshot import** (`import_snapshot`): restores allowlist, notify routes, rules, contacts and templates from an `export_snapshot` JSON object or file. Defaults to `dry_run: true`; idempotent upserts. Scheduled jobs, approvals and telemetry are reported as not imported.
- **Inbound webhook ingestion & HMAC-SHA256 verification** (`webhook.rs`, `webhook_sig.rs`, `ingest_webhook`): parses Teams, WhatsApp Cloud API and generic relay payloads into the WAL inbox (sanitized, FTS-indexed) and evaluates automation rules. No HTTP port is opened; the caller relays the payload. Includes pure-Rust constant-time HMAC-SHA256 verification for WhatsApp (`X-Hub-Signature-256: sha256=<hex>`), Teams (`Authorization: HMAC <base64>`), and generic relays (`raw_body`, `signature`, `secret` / env fallback), failing closed on mismatch or missing signature when a secret is configured.
- **L3 Desktop Cockpit parity** (`pages/directory.rs`, `pages/outbox.rs`, `menu.rs`): sub-tabs in Outbox for **Contacts Directory** (upsert, resolve, delete) and **Templates & Webhooks** (upsert, render preview, dry-run/live send, snapshot import, signed webhook dry-run) plus `File > Import Snapshot JSON...`.
- Contacts and templates are now included in `export_snapshot`.
- New `not_found` error code.
- Opt-in live smoke tests (`live_smoke_tests.rs`, `COMMSCRAFT_LIVE=1`); Discord REST verified live.
- 10 new tests for v0.10 features (6 integration + 3 HMAC-SHA256 verification + 1 headless L3 Contacts/Templates render; **129 passed, 0 failed, 0 ignored**).

### Fixed
- `scripts/release.ps1` now reads the workspace version directly from `Cargo.toml` and removes stale `dist/commscraft-*-setup.exe` installers before building NSIS.
- Template rendering is now a single pass: placeholders with irregular spacing are substituted instead of silently left in the output, and variable values containing `{{...}}` are never re-expanded.
- Removed hardcoded `D:\Dev\repos` paths; sibling binaries resolve via env override, `%LOCALAPPDATA%\Programs\<Craft>`, then `PATH`. Other repos' `.env` files are only read when listed in `COMMSCRAFT_LEGACY_ENV_FILES`.

## [0.9.0] - 2026-12-08

### Added
- **Legacy SQLite Migrator (`migrate.rs`, `migrate_legacy` op)**: non-destructive read-only import of routes, dedupe threads, pending approvals, inbound, and outbox rows from sibling `discord-mcp` and `comms-mcp` SQLite databases (supports `dry_run: true`).
- **Automation Rule Engine (`rules_engine.rs`, `rules_evaluate` op)**: deterministic keyword, prefix, exact, and reaction matching wired into both Discord Gateway and Slack Socket Mode watchers.
- **Live Slack Socket Mode Watcher (`watcher.rs`, `state.rs`, `pages/bridge.rs`)**: Start/Stop background Slack `events_api` streaming alongside the Discord Gateway watcher.
- **Non-Secret Snapshot Export (`export_snapshot` op + `File > Export Snapshot JSON`)**: exports allowlist, routes, rules, scheduled jobs, approvals, and telemetry as JSON with zero secrets.
- **Architectural Layer Gate (`xtask`, `.cargo/config.toml`)**: `cargo xtask layers` wired into `scripts/release.ps1` enforcing L1 purity, zero `../../../` sibling deps, `#![forbid(unsafe_code)]`, and `< 600` lines per `.rs` file.
- 10 new integration tests (**113 passed, 0 failed**).

## [0.8.0] - 2026-12-08

### Added
- **Full `CRAFT_MENU_BAR_STANDARD` Help & Menu Suite**:
  - Real user-facing `HELP.md` at repo root with all 7 mandatory sections (`Get Started`, `Functions`, `Usage (GUI, CLI & MCP)`, `Tips & Tricks`, `Common Pitfalls & Safety`, `Planned Extensions`, `Other Crafts`).
  - Tabbed in-app **Help Center** (`help_center.rs`) with 9 tabs (`Get Started`, `Functions`, `Usage`, `Tips & Tricks`, `Pitfalls & Safety`, `Planned Extensions`, `Other Crafts`, `Skills`, `HELP.md`) plus `Keyboard Shortcuts` (`F1` / `Ctrl+/`), `Licenses & Notices`, and `About CommsCraft`.
  - Expanded 10-item `Help` menu, `switch_on_hover` across all top menu headers (`File`, `Edit`, `View`, `Comms`, `Window`, `Help`), `View -> Show Sidebar Rail` (`Ctrl+B`), and `Window -> Reset Panel Layout`.
- Enforced `#![forbid(unsafe_code)]` across all 3 workspace crates (`commscraft-core`, `commscraft-mcp`, `commscraft-app`).
- 2 new Help Center & `HELP.md` compliance tests (**103 passed, 0 failed**).

## [0.7.0] - 2026-12-07

### Added
- **SQLite FTS5 Full-Text Search (`store/search.rs`, `search` op)**: FTS5 virtual table + triggers on `inbound` plus unified search across `inbound`, `outbox`, and `notify_history` with per-adapter filtering and safe query tokenization.
- **Outbox Retry Engine (`outbox_retry`) & Cross-Adapter Broadcast (`broadcast`)**: replay failed outbox entries (single or batch, preserving `thread_ts` / `parse_mode`, allowlist-checked) and fan out one message across multiple `(adapter, target_id)` pairs in one call.
- **Durable Scheduled Comms Jobs (`store/schedule.rs`, `schedule_upsert`/`list`/`delete`/`run_due`)**: SQLite-backed recurring `message` and `notify` jobs with due-job execution and automatic `next_run_at` advancement.
- **Live Discord Gateway Watcher Control (`pages/bridge.rs`, `state.rs`)**: Start/Stop background Discord Gateway WS runner streaming `MESSAGE_CREATE` + `MESSAGE_REACTION_ADD` directly into WAL SQLite.
- Modularized extended bus operations into `bus_ext.rs` so every `.rs` source file stays strictly under 600 lines.
- 14 new integration tests crossing the 100-test milestone (**101 passed, 0 failed**).

## [0.6.0] - 2026-12-07

### Added
- **Local-First LLM & Chat Engine (`llm.rs`)**: OpenAI-compatible / Ollama `/api/chat` client with native tool calling, 6-part skill-grounded preprompt (`CRAFT_SKILLS_AND_CHAT_STANDARD` sec 3.2), read-only vs write tool classification, and honest error reporting (never invents fallback text).
- **In-App Chat Dock (`chat_dock.rs`, `Ctrl+J`, `Window > Chat Dock`)**: maximizable right panel with provider/model selector, context token meter, `View Prompt` inspector, `Tools` toggle, cloud privacy banner, explicit `Allow once` / `Deny` confirm cards for mutating tools, and daily JSONL transcript logging (`%LOCALAPPDATA%\commscraft\chat\<YYYY-MM-DD>.jsonl`).
- **AI Comms Workflows (`ai_workflows.rs`)**: `ai_triage_inbox`, `ai_draft_reply` (tone-controlled, never auto-sends), and `ai_daily_briefing` (synthesizes inbox, outbox failures, approvals, and Craft-Biz context).
- **Craft-Biz / SMBCraft Integration (`biz.rs`)**: `biz_status`, `biz_invoices`, `biz_tasks`, `biz_notify_event` (deduplicated routing to `topic:biz`), and client invoice reminder draft builder (`smbcraft-mcp.exe` subprocess bridge, zero sibling crate path deps).
- **L3 AI & Craft-Biz Page (`pages/ai_biz.rs`, 10 pages total)** + MCP `commscraft_skill_read` tool and `-32002` resource-not-found error code.
- 8 new LLM, AI workflow, and Craft-Biz integration tests (`87 passed, 0 failed` total).

## [0.5.0] - 2026-12-07

### Added
- **UI Trade Dress & Brand Identity**:
  - Broadcast Prism brand mark in `assets/commscraft-mark.svg`, GPU-painted `brand::draw_brand_mark`, and pure-Rust 64x64 RGBA native Win32/taskbar window icon (`brand::window_icon_data`).
  - 4 contrast-audited studio skins (`Obsidian Slate`, `Crisp Paper`, `Midnight Indigo`, `Warm Sand`) with refined spacing, 6px rounding, and rail canvas separation.
  - Grouped sidebar rail (`WORKSPACE`, `CHANNELS`, `SYSTEM`) with 9 custom GPU-painted vector rail icons (`brand::draw_page_icon`), active-page left accent pill, and live active-adapter footer.
  - Branded topbar with Broadcast Prism mark, active page breadcrumb, skin label, zoom pill, and vector Sun/Moon toggle.
  - Today / Inbox 4-card KPI strip (`Configured Adapters`, `Inbox Cached`, `Outbox Sent / Fail`, `Pending Approvals`) and per-adapter signature colored pills (`brand::adapter_pill`).
- Expanded headless UI test to render all 9 pages across all 4 studio skins (36 full renders) + window icon RGBA test (`79 passed, 0 failed` total).

## [0.4.0] - 2026-12-07

### Added
- Bundled skill (`skills/commscraft/SKILL.md` + `commscraft_core::skills`) exposed via MCP `resources/list` and `resources/read` (`skill://commscraft`) and CLI `commscraft-mcp skills list|show|export`.
- Universal Craft Menu Bar (`menu.rs`: `File`, `Edit`, `View`, `Comms`, `Help`) with the 5-item Help suite (`Command Palette...`, `Keyboard Shortcuts...`, `Bundled Skill & Docs...`, `Licenses & Notices...`, `About CommsCraft`).
- Non-secret UI preference persistence (`ui_prefs.rs` -> `%LOCALAPPDATA%\commscraft\ui.json`: skin + zoom factor only).
- Pure-Rust GPU canvas hourly message telemetry bar chart on Today / Inbox (`pages/today.rs`).
- Headless UI render test covering all 9 pages in both Dark and Crisp Light themes + bundled skill tool-reference integrity test (`78 passed, 0 failed` total).
- Automated current-user NSIS installer build in `scripts/release.ps1` -> `dist/commscraft-0.4.0-setup.exe` (11.63 MB) + `BUILD_LOG.md`.

## [0.3.0] - 2026-12-07

### Added
- Tier-2 Bridge adapters: Microsoft Teams Adaptive Card webhook (`adapters/teams.rs`), WhatsApp Cloud API (`adapters/whatsapp.rs`), and Signal `signal-cli-rest-api` send + receive (`adapters/signal.rs`). Outbound-only bridges honestly report `Partial` and return explicit `not_implemented` on history pull.
- Slack Socket Mode WS client (`adapters/slack_ws.rs`): `apps.connections.open` URL negotiation, envelope ACK framing, and `hello` / `events_api` (`message`, `reaction_added`) / `disconnect` parser.
- L3 desktop cockpit Tier-2 Bridges controls in `pages/social.rs`.
- Release packaging pipeline: `scripts/release.ps1` (gates + release build + plain `.exe` staging + `SHA256SUMS.txt` into gitignored `dist/`), `just release-dry`, and current-user NSIS script `installer/installer.nsi`.
- Measured release binary sizes: `commscraft-mcp.exe` (7.5 MB), `commscraft.exe` (20.8 MB).
- 7 new mocked-HTTP and Socket Mode integration tests (`74 passed, 0 failed` total).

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
