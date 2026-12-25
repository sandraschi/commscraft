# Testing and verification

## Commands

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

## Live verification

```powershell
$env:COMMSCRAFT_LIVE = "1"
cargo test -p commscraft-core --test live_smoke_tests -- --nocapture
```

Read-only identity and auth checks per adapter (Discord, Telegram, Slack Web API + Socket Mode URL, Matrix, Bluesky, Mastodon). Skipped unless `COMMSCRAFT_LIVE=1`, and each adapter is skipped when its credentials are missing. Nothing is sent or posted. Status: Discord REST passed on 2026-12-08 and a Discord Gateway session on 2026-12-22; the rest are pending credentials. Not covered yet: Slack Socket Mode session, Signal, Teams, WhatsApp (no read-only call available).

## Verification of the v0.12.0 release

- `cargo test --workspace`: **168 passed, 0 failed, 2 ignored** (includes Matrix `/sync` supervised listener, Matrix Chats history & own-message detection, Matrix media upload `matrix_upload_send`, Chats, Needs me, phone approvals, OS credential store & AI model picker, MCP protocol negotiation, HMAC-SHA256 webhook verification, contacts/templates/snapshot-import/webhook-ingest, supervised listeners, FTS5 search, outbox retry, broadcast, scheduled jobs, LLM/confirm-gate, Craft-Biz bridge, `HELP.md` 7-section ASCII check, headless UI widget/page/Help Center renders, 64x64 RGBA icon, and tofu glyph guard; 2 ignored tests are opt-in OS credential store / wgpu screenshot tests)
- `cargo xtask layers`: **OK** (L1 clean, zero sibling path deps, `#![forbid(unsafe_code)]`, 97 `.rs` files all < 600 lines, max 593)
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: clean
- `cargo fmt --all --check`: clean
- `commscraft --smoke`: `ok=true version=0.12.0 pages=12`
- Release artifacts (`just release-dry` -> gitignored `dist/` + `SHA256SUMS.txt`):
  - `commscraft-mcp.exe`: **10.82 MB**
  - `commscraft.exe`: **26.34 MB**
  - `commscraft-0.12.0-setup.exe` (current-user LZMA NSIS): **10.18 MB**
