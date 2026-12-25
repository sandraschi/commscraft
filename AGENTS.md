# commscraft -- AGENTS.md

Pure-Rust ArtCraft unified communications cockpit and MCP server covering all real-time and social comms except email (`email-mcp` / `emailops` stays separate).

## Architecture (3-Tier Cargo Workspace, `resolver = "2"`)

- `crates/commscraft-core` (L1): domain model, WAL SQLite store, notify bus, DevCraft bridge, Memops distiller, native Rust adapters (Discord REST + Gateway WS, Telegram Bot API, Slack Web API + webhook + Socket Mode, Matrix, Bluesky, Mastodon, Signal; Teams and WhatsApp are outbound-only and return an explicit `not_implemented` for history pull). Zero UI/CLI/MCP deps. All adapters except Discord are verified against mock servers only; see "Verification" below.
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
- No hardcoded machine paths (`D:\Dev\repos`, `C:\Users\...`) in shipped code: use env overrides, `%LOCALAPPDATA%`, or `PATH` discovery. Other repos' `.env` files are never read implicitly (opt-in via `COMMSCRAFT_LEGACY_ENV_FILES`).
- Agent commits must name the agent, its model and the IDE/surface in the body (`Agent: ...`), carry a proper description body and a noreply `Co-Authored-By` line. All commits use the owner's git identity, so this is the only way to trace a weak commit to its model.

## Incoming Events (security)

- All platform events go through `incoming.rs`. Anything that acts on the owner's behalf (commands, approvals, reaction workflows) must check `is_owner` there, by stable account id, never by display name. It fails closed.
- Never act on bot messages (reply loops) or on duplicates.
- A new operation is confirm-gated in the AI dock by default. Add it to `honours_dry_run` in `llm.rs` only if its dry run has no side effect at all.
- Do not put request URLs into errors or logs: Telegram's contain the bot token.

## Secrets

- Saved tokens live in the OS credential store (`secrets.rs`: service `commscraft`, entry such as `telegram-bot-token`). Only the owner types them, on the settings page. Never add an operation, CLI command or log line that reads or writes a value.

## Approvals

- To ask the owner: `approval_create`, then `approval_get` with `wait_secs`. Never call `approval_resolve` on your own request.
- All decisions go through `approvals::resolve`, so they are final and every posted card is updated.

## Chats page

- `pages/chats.rs` holds state and actions, `pages/chats_view.rs` only draws. UI behaviour is tested through real widgets in `chats_tests.rs` (egui_kittest).
- After a visual change, render the screenshots and look at them: `cargo test -p commscraft-app screenshots -- --ignored` (from a Windows service session set `WGPU_BACKEND=vulkan`). Mock data only.

## Texts, skins, welcome screen

- Every text a person reads goes through `tla!` or `tlf!` and has a row in `i18n/en.tsv` and in every language. Results, errors from services, ids and operation names stay English. Details: `docs/i18n.md`.
- After changing `en.tsv`, update `en-XA.tsv` and `ar-XB.tsv` too; tests tell what is missing.
- Mark new translations as machine made in `docs/i18n.md` until a person has read them.
- Colours come from `Palette` only. New skins belong into `craft-biz-ui`.
- The pills of the welcome screen report real state. Do not add one that cannot fail.

## Calls page

- `pages/calls.rs` only hosts MeetCraft's crates (`meetcraft-*`, a fixed commit of our fork). Change the meeting code in the fork, then move `rev`. Keep the credits in `ATTRIBUTION.md`.
- Tests use no microphone, no speakers and no saved settings.

## Verification

- Mock-server tests prove the code matches our reading of each API, not the API. Do not describe an adapter as verified until `COMMSCRAFT_LIVE=1 cargo test -p commscraft-core --test live_smoke_tests -- --nocapture` has passed for it with real credentials (read-only identity checks, skipped by default).
- Live-verified so far: Discord REST (identity + guild list, 2026-12-08), Discord Gateway session (2026-12-22). Not yet live-verified: Telegram, Slack (Web API, Socket Mode), Matrix, Bluesky, Mastodon, Signal, Teams, WhatsApp.
