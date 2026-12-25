# CommsCraft

Your chats, notifications and calls in one place, on your own computer: a desktop app, a command line tool and an MCP server for everything **except email** (`email-mcp` / `emailops` stays separate).

## Status

Version 0.12.0, pre-release. As of 2026-12-25:

- **Checked against the real service:** Discord (sign-in, server list, live connection). **Tested against local mock servers only:** Telegram, Slack, Matrix, Bluesky, Mastodon, Signal.
- **Send only:** Microsoft Teams and WhatsApp.
- **New on `main`, not in the 0.12.0 download:** the Calls page, the welcome screen, 11 more skins and six more languages. A call between two computers has not been tried yet.

Every feature with its status is in [docs/FEATURES.md](docs/FEATURES.md), every change in [CHANGELOG.md](CHANGELOG.md).

## Screenshots

![Welcome screen with demo data](docs/screenshots/welcome-dark.png)

![Chats page with demo data](docs/screenshots/chats-dark.png)

## What it does

- Shows Discord, Telegram, Slack and Matrix conversations in one list, with unread counts, and sends your replies.
- Lists what waits for you: approvals, mentions, direct messages, failed CI runs.
- Lets you approve an agent's request from your phone, by button or short command.
- Starts and joins calls with sound, video, chat and screen sharing; others can join in a browser. Uses [MeetCraft](https://github.com/libr3andr3/meetcraft) by yaya.tech and needs a meeting server ([docs/CALLS.md](docs/CALLS.md)).
- Summarizes unread conversations with a model on your own computer (Ollama or LM Studio).
- Sends notices to the right channel, by repo or topic, without repeating itself.
- Keeps a record of everything sent, retries what failed, and can be limited to targets you allow.
- Speaks English, German, French, Spanish, Japanese, Korean and Chinese (machine translations, not yet reviewed: [docs/i18n.md](docs/i18n.md)), in 15 skins.

The app opens no port on your computer, and tokens are kept in the credential store of your system.

## Download and install

From the [v0.12.0 release](https://github.com/sandraschi/commscraft/releases/tag/v0.12.0), for Windows:

| File | What it is |
|---|---|
| `commscraft-0.12.0-setup.exe` | Installer for the current user, no administrator needed |
| `commscraft.exe` | The app alone |
| `commscraft-mcp.exe` | MCP server and command line tool |
| `SHA256SUMS.txt` | Checksums |

For other systems, build from source.

## Quick start

1. Start CommsCraft. The welcome screen says what is ready and what is missing.
2. Choose **Connect an account** and paste a Telegram, Discord or Slack bot token.
3. Send your bot a message and click **This is me** under **Bridge & Rules > My Accounts**, so it obeys you and nobody else.
4. Open **Chats**, pick a conversation and reply.

The full tour is in [HELP.md](HELP.md), also under **Help** in the app.

## For agents (MCP)

```json
{
  "mcpServers": {
    "commscraft": { "command": "commscraft-mcp", "args": ["--mcp"] }
  }
}
```

Three tools: `commscraft_ops`, `commscraft_discord` and `commscraft_skill_read`. All operations are in [docs/TOOLS.md](docs/TOOLS.md).

## Documentation

| Document | Content |
|---|---|
| [HELP.md](HELP.md) | User guide: first steps, functions, usage, tips, pitfalls |
| [docs/FEATURES.md](docs/FEATURES.md) | Every feature: implemented, partial or planned |
| [docs/CALLS.md](docs/CALLS.md) | Calls and the meeting server |
| [docs/CONFIGURATION.md](docs/CONFIGURATION.md) | Settings, tokens, files, language |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | What you see and what to do |
| [docs/TOOLS.md](docs/TOOLS.md) | MCP tools and operations |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | The three tiers and the principles |
| [docs/TESTING.md](docs/TESTING.md) | Tests, live checks, measured results |
| [docs/i18n.md](docs/i18n.md) | Languages and their review status |
| [docs/PRD.md](docs/PRD.md) | What the product is meant to be |
| [docs/TIERED_PLAN.md](docs/TIERED_PLAN.md) | Roadmap |
| [CHANGELOG.md](CHANGELOG.md), [CHANGELOG_LATEST.md](CHANGELOG_LATEST.md) | All changes, and the next release |
| [BUILD_LOG.md](BUILD_LOG.md) | Release builds and their problems |
| [AGENTS.md](AGENTS.md), [llms.txt](llms.txt) | Rules and pointers for coding agents |
| [ATTRIBUTION.md](ATTRIBUTION.md) | Whose work is in here |

## Part of the Craft family

Works with **DevCraft** (fleet status, todos, approvals), **SMBCraft** (invoices, tasks), **Memops** (notes) and **MeetCraft** (calls). What each does is in [HELP.md](HELP.md), section 7.

## Build from source

Needs a current stable Rust.

```powershell
cargo run --release -p commscraft-app
cargo build --release -p commscraft-mcp
cargo test --workspace
```

On Linux also: `libxkbcommon-dev libwayland-dev libgtk-3-dev libasound2-dev`, and `fonts-noto-cjk` for Chinese, Japanese and Korean.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
