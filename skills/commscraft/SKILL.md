---
name: commscraft
description: Operate commscraft unified non-email communications cockpit (Discord, Telegram, Slack, Matrix, Bluesky, Mastodon, Teams, WhatsApp, Signal), Universal Fleet Notify Bus, DevCraft bridge, remote approvals, and Memops distiller via MCP or CLI.
---

# commscraft Skill

Use `commscraft` for all real-time and social communications **except email** (`email-mcp` / `emailops` stays separate).

## MCP Tools

1. `commscraft_ops` -- unified operations:
   - Health & inventory: `status`, `adapters`
   - Messaging & history: `send`, `fetch_recent`, `broadcast`, `search`, `inbox_store`, `inbox_list`, `inbox_prune`, `outbox_list`, `outbox_retry`
   - Scheduled jobs: `schedule_upsert`, `schedule_list`, `schedule_delete`, `schedule_run_due`
   - Safety allowlist: `allowlist_list`, `allowlist_set`, `allowlist_remove`
   - Universal Fleet Notify Bus: `notify_send`, `notify_route_set`, `notify_route_list`, `notify_history`
   - DevCraft bridge: `devcraft_status`, `devcraft_digest`, `devcraft_command`, `devcraft_sync_routes`
   - Craft-Biz / SMBCraft bridge: `biz_status`, `biz_invoices`, `biz_tasks`, `biz_notify_event`
   - Local-first AI workflows: `ai_triage_inbox`, `ai_draft_reply`, `ai_daily_briefing`
   - Conversations (Discord, Telegram, Slack): `chat_list`, `chat_sync`, `chat_history`, `chat_mark_read`
   - Owner accounts: `owner_list`, `owner_set`, `owner_remove` (`adapter` + `user_id`; only change these when the person asks)
   - Remote approvals: `approval_create`, then `approval_get` (`id`, `wait_secs` up to 50) until `decided` is true; `approval_list`. The owner decides on the phone or in the app: never call `approval_resolve` for your own request
   - Attention: `needs_me` (approvals, mentions, failed CI), `ai_catch_up` (summary of unread chats)
   - Memops & reactions: `memops_distill`, `reaction_trigger`, `rules_list`, `rules_upsert`, `rules_evaluate`
   - Migration & backups: `migrate_legacy`, `export_snapshot`, `import_snapshot` (defaults to `dry_run: true`; restores allowlist, routes, rules, contacts, templates)
   - Contacts directory: `contact_upsert`, `contact_list`, `contact_delete`, `contact_resolve` (per-adapter `handles` map)
   - Message templates: `template_upsert`, `template_list`, `template_delete`, `template_render`, `template_send` (`{{var}}` placeholders; send is allowlist-gated and goes through the outbox)
   - Inbound webhooks: `ingest_webhook` with `source` = `teams`, `whatsapp` or `generic` and a `payload` JSON object (no HTTP port is opened; the caller relays the payload)

2. `commscraft_discord` -- deep Discord REST v10 operations:
   - `me`, `guilds`, `channels`, `tree`, `messages`, `send`, `edit`, `delete`, `pins`, `pin`, `unpin`, `react`, `threads`, `create_thread`, `forum_post`, `roles`, `permission_overwrite`, `ban`, `timeout`, `invites`, `webhooks`, `audit_log`

3. `commscraft_skill_read` -- list or read bundled `commscraft` skills.

## CLI Parity

```powershell
commscraft-mcp status --json
commscraft-mcp tool commscraft_ops --operation adapters --json
commscraft-mcp tool commscraft_ops --operation notify_send --args '{"title":"Build OK","topic":"ci","dry_run":true}' --json
commscraft-mcp skills list
```

## Safety Rules

- Use `dry_run: true` before live broadcasts or approval cards when testing routes.
- Never commit `.env` or secret tokens.
- Respect per-adapter allowlist rules; blocked sends return `code: "not_allowed"`.
