# MCP tools

`commscraft-mcp` speaks MCP over stdio and opens no port. It has three tools; the first two take an `operation` and its arguments. The same operations work from the command line: `commscraft-mcp tool commscraft_ops --operation status --json`.

Always try sending operations with `"dry_run": true` first. An agent must not resolve its own approval requests.

## `commscraft_ops` (67 operations)

`status`, `adapters`, `send`, `fetch_recent`, `inbox_store`, `inbox_list`, `inbox_prune`, `outbox_list`, `outbox_retry`, `broadcast`, `search`, `schedule_upsert`, `schedule_list`, `schedule_delete`, `schedule_run_due`, `allowlist_list`, `allowlist_set`, `allowlist_remove`, `notify_send`, `notify_route_set`, `notify_route_list`, `notify_history`, `devcraft_status`, `devcraft_digest`, `devcraft_command`, `devcraft_sync_routes`, `approval_create`, `approval_list`, `approval_resolve`, `memops_distill`, `reaction_trigger`, `rules_list`, `rules_upsert`, `rules_evaluate`, `migrate_legacy`, `export_snapshot`, `ai_triage_inbox`, `ai_draft_reply`, `ai_daily_briefing`, `biz_status`, `biz_invoices`, `biz_tasks`, `biz_notify_event`, `contact_upsert`, `contact_list`, `contact_delete`, `contact_resolve`, `template_upsert`, `template_list`, `template_delete`, `template_render`, `template_send`, `import_snapshot`, `ingest_webhook`, `matrix_upload_send`, `owner_list`, `owner_set`, `owner_remove`, `chat_list`, `chat_sync`, `chat_history`, `chat_mark_read`, `needs_me`, `needs_me_hide`, `approval_get`, `ai_catch_up`, `ai_models`

## `commscraft_discord` (22 operations)

`me`, `guilds`, `channels`, `tree`, `messages`, `send`, `edit`, `delete`, `pins`, `pin`, `unpin`, `react`, `threads`, `create_thread`, `forum_post`, `roles`, `permission_overwrite`, `ban`, `timeout`, `invites`, `webhooks`, `audit_log`

## `commscraft_skill_read`

Reads the bundled skill. It is also the resource `skill://commscraft`.
