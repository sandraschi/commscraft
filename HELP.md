# CommsCraft Help & User Guide

Pure-Rust ArtCraft unified communications cockpit and MCP server covering all real-time and social comms **except email** (`emailops` / `email-mcp` stays separate).

---

## 1. Get Started

Follow this 5-step first-run tour to verify your setup safely:

1. **Launch CommsCraft**: Double-click `start.bat` (or run `.\start.ps1 -Release` or `commscraft.exe`). Zero localhost HTTP ports are opened; the desktop UI calls `commscraft-core` directly in-process. The welcome screen says what is ready and what is missing; its three cards open the settings, the chats and the calls. Untick the box to start without it.
2. **Connect an Account**: Open **Adapters & Settings** (or press `Ctrl+K` -> type `settings`), paste the bot token and click **Save**. It goes to your system's credential store. Then send your bot a message and click **This is me** under **My Accounts**, so it obeys you and nobody else. Tokens in the process environment or `.env` win over saved ones. Pick an installed **AI model** on the same page.
3. **Run a Safe Dry-Run Send**: On **Today / Inbox**, pick an adapter and target ID, enter a message, and click **Dry Run**. Verify the allowlist check and outbox preview without sending anything externally.
4. **Configure Notify Routes & Allowlist**: On **Outbox & Allowlist**, add permitted target IDs (or `*`). On **Fleet Notify & DevCraft**, map `repo:<name>`, `topic:<topic>`, or `default` routes (or click **Sync Repo Routes** to auto-map local repos to Discord channels).
5. **Open the In-App Chat Dock (`Ctrl+J`)**: Ask your local Ollama or LM Studio model about adapter status, inbox triage, or Craft-Biz invoices. Read-only tools run automatically; any write or external send pauses on an explicit **Allow once / Deny** confirm card.

---

## 2. Functions

- **Unified Domain & WAL SQLite Store**: Sanitized inbound inbox (7-day TTL + prune), SQLite FTS5 full-text search across inbound/outbox/notify history, durable outbox delivery ledger with retry, per-adapter allowlist, notify routes, deduplicated incident threads, remote approvals, automation rules, scheduled jobs, and hourly telemetry.
- **Direct Native Rust Adapters (Zero 0.0.x Wrappers)**:
  - Tier-1 (`Implemented`): Discord (full REST v10 + Gateway WS with heartbeat & backoff reconnect), Telegram (Bot API), Slack (Web API + incoming webhook + Socket Mode WS), Matrix (Client-Server v3), Bluesky (AT Protocol XRPC), Mastodon (REST v1).
  - Tier-2 Bridges: Signal (`signal-cli-rest-api`, send + receive), Microsoft Teams (Adaptive Card webhook, outbound), WhatsApp Cloud API (outbound).
- **Universal Fleet Notify Bus**: Severity-styled embeds (`info`, `success`, `warning`, `error`, `critical`), priority route resolution (`explicit > repo > topic > default > env`), per-channel rate limiting, and `dedupe_key` thread grouping.
- **DevCraft Control Plane Bridge**: Calls local `devcraft-mcp.exe` (`devcraft_status`, morning digest, CI dedupe router, repo-channel auto-mapper, mobile `!todo`/`!claim`/`!release`/`!status`/`!ci` commands, phone-in-the-loop approval cards).
- **Craft-Biz / SMBCraft Bridge**: Calls local `smbcraft-mcp.exe` (`biz_status`, `biz_invoices`, `biz_tasks`, `biz_notify_event` -> `topic:biz`, polite invoice reminder drafts).
- **Memops Distiller & Reaction Engine**: Summarizes channel/thread transcripts via local Ollama and posts notes to `http://localhost:10705/api/v1/main/knowledge/entities`; dispatches emoji workflows (approve/reject, Memops distill, DevCraft todo, bookmark).
- **Local-First AI Chat & Workflows**: `ai_triage_inbox`, `ai_draft_reply`, `ai_daily_briefing`, and `Ctrl+J` Chat Dock grounded in bundled `skill://commscraft`.

---

## 3. Usage (GUI, CLI & MCP)

### Desktop GUI (`commscraft.exe`)
- **Chats** is the start page: pick a conversation on the left, read it in the middle, reply below (`Enter` sends, `Shift+Enter` starts a new line). **Sync** fetches the channel list. Telegram offers no such list, so its chats appear once someone writes to the bot. Matrix, Bluesky, Mastodon, Signal, Teams and WhatsApp are not in Chats yet.
- **Needs me** lists what waits for you: approvals, mentions and direct messages, failed CI runs. A mention disappears once you read its chat. **Catch me up** summarizes unread conversations with your local model.
- **Approve from your phone**: add your account under **Bridge & Rules > My Accounts**. On Telegram, write to the bot once first; it may not start a conversation. Then tap a button, or send `!pending`, `!approve <code>` or `!reject <code>`. CommsCraft must be running to receive your answer.
- **Calls** starts and joins meetings. It needs a meeting server; its address goes into **Settings** on that page. Use headphones, there is no echo cancellation. A call goes on while you look at other pages.
- Navigate all 13 pages via the left sidebar rail (toggleable with `Ctrl+B`), `View` menu, or `Ctrl+K` Command Palette.
- Press `Ctrl+J` (or `Window > Chat Dock`) for the local-first AI assistant with confirm cards.
- **Appearance and language**: under **Adapters & Settings** choose one of 15 skins and one of seven languages (English, German, French, Spanish, Japanese, Korean, Chinese). The translations are machine made and not reviewed yet. This guide and the meeting view are English only.
- **Help > Welcome Screen...** shows the welcome screen again.
- Press `Ctrl+,` for the settings.
- Press `F1` or `Ctrl+/` for Keyboard Shortcuts; use `Ctrl + MouseWheel` to zoom (`60% - 250%`).

### CLI (`commscraft-mcp.exe --json`)
```powershell
# System & adapter status
commscraft-mcp status --json

# Run any commscraft_ops operation
commscraft-mcp tool commscraft_ops --operation adapters --json
commscraft-mcp tool commscraft_ops --operation search --args '{"query":"invoice"}' --json
commscraft-mcp tool commscraft_ops --operation notify_send --args '{"title":"Build OK","topic":"ci","dry_run":true}' --json

# Bundled skills
commscraft-mcp skills list --json
commscraft-mcp skills export --to ~/.claude/skills
```

### MCP Server (`commscraft-mcp.exe --mcp`)
- Speaks pure line-delimited JSON-RPC `2024-11-05` over `stdio` (diagnostics go strictly to `stderr`).
- Exposes 3 tools (`commscraft_ops`, `commscraft_discord`, `commscraft_skill_read`) and MCP resources (`resources/list` / `resources/read` for `skill://commscraft`).

---

## 4. Tips & Tricks

- **Always dry-run first**: Pass `"dry_run": true` (or click **Dry Run**) on `send`, `broadcast`, `notify_send`, `outbox_retry`, `approval_create`, `biz_notify_event`, and `schedule_run_due` to inspect routing and embeds before touching external APIs.
- **Fast keyboard navigation**: `Ctrl+K` jumps to any page or action; `Ctrl+J` toggles the Chat Dock; `Ctrl+B` hides/shows the sidebar rail; `F1` opens shortcuts; `Ctrl+Wheel` zooms the entire GPU UI.
- **Inspect the exact AI prompt**: In the Chat Dock, click **View Prompt** to see all 6 preprompt parts and token counts before sending.
- **FTS5 search**: Click **FTS5 Search** on **Today / Inbox** to search across `inbound`, `outbox`, and `notify_history` in one query.
- **Check adapters before sending**: open **Adapters & Settings** first; it shows which tokens
  were found (process env, `.env`, read-only fallbacks).
- **Script it with JSON**: every CLI command takes `--json`, for example
  `commscraft-mcp status --json`.

---

## 5. Common Pitfalls & Safety

- **Email is intentionally excluded**: Email lives in `email-mcp` / `emailops` to keep credentials, IMAP/SMTP state, and spam boundaries separate.
- **Allowlist safety gate**: Once you add at least one rule for an adapter in **Outbox & Allowlist**, all other targets on that adapter are blocked (`code: "not_allowed"`). Use `*` explicitly if you want wildcard access.
- **Tell CommsCraft who you are**: `!` commands, approval reactions and emoji workflows from chat are ignored until your account is listed under **Bridge & Rules > My Accounts**. Send the bot a message, then click **This is me** (or set `COMMSCRAFT_OWNER_IDS=discord:<id>,telegram:<id>`).
- **Listeners and schedules run while the app is open**: closing the window stops them. Discord needs the Message Content intent enabled for the bot in its developer portal.
- **Write confirmation in Chat Dock**: Read-only tools execute automatically, but any external send, moderation action, approval resolution, or config change requires clicking **Allow once** (there is no "always allow" for writes).
- **Secret hygiene**: Tokens live in your system's credential store, or in `.env` or the process environment if you put them there. `%LOCALAPPDATA%\commscraft\ui.json` stores only appearance, language and notification choices, and chat transcripts never log API keys.
- **Outbound-only bridges**: Microsoft Teams webhooks and WhatsApp Cloud API are outbound-only (`Partial`); calling `fetch_recent` on them returns an explicit `not_implemented` error instead of fake empty results.

---

## 6. Planned Extensions

- Reading and answering Microsoft Teams chats (work or school accounts).
- Matrix end-to-end encryption (vodozemac); unencrypted Matrix `/sync`, Chats history, and media upload (`matrix_upload_send`) are live in v0.12.0.
- Calls: echo cancellation, your own camera on Windows, macOS, and the meeting view in the languages of the app.
- Translations read by native speakers.
- Live checks of every adapter besides Discord.
- Optional inbound webhook receiver mode for Teams / WhatsApp Cloud API callbacks.
- Independent peer verification pass before promoting from `0.x` pre-release to `1.0.0`.

---

## 7. Other Crafts

| Sibling Craft / Service | Role & Handoff |
|-------------------------|----------------|
| **DevCraft** (`devcraft-mcp.exe`) | Fleet developer cockpit; CommsCraft pulls `devcraft_status`, pushes morning digests, auto-maps repo channels, and dispatches mobile `!todo`/`!claim`/`!release`/`!status`/`!ci` commands. |
| **SMBCraft / Craft-Biz** (`smbcraft-mcp.exe`) | Business back-office; CommsCraft pulls `smb_summary`, `smb_list_invoices`, `smb_list_tasks`, drafts polite invoice reminders, and routes `biz_notify_event` alerts to `topic:biz`. |
| **EmailOps** (`email-mcp`) | Dedicated email server & inbox; intentionally kept separate from CommsCraft's real-time and social comms scope. |
| **MeetCraft** (yaya.tech) | The meetings on the Calls page, and the meeting server they need. |
| **Memops** (`advanced-memory-mcp`, `:10705`) | Knowledge base REST API; CommsCraft distills channel/thread discussions via local Ollama into structured notes. |
