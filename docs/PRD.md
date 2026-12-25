# CommsCraft: product requirements

> CommsCraft is for a person's own accounts and the conversations they may read. It is not for piracy, for breaking DRM or for metadata from grey sources, and it gives no advice on torrents or piracy sites.

## Part 1: for people

Messages arrive in half a dozen apps, and agents add their own. CommsCraft puts chats, notices, approvals and calls into one window on the person's own computer, and gives agents the same functions through MCP.

It deliberately does not do email, sends on its own only what the person set up as a job or rule, and does not obey anyone but its listed owner.

## Part 2: requirements and status

Status as of 2026-12-25 (version 0.12.0 plus unreleased work on `main`).

| Area | Requirement | Status |
|---|---|---|
| Chats | One list with unread counts; a failed send keeps the text | Implemented for Discord, Telegram, Slack, Matrix |
| Needs me | Approvals, mentions, direct messages and failed CI in one list | Implemented |
| Safety | Commands, approvals and workflows only from owners, by account id; decisions are final | Implemented |
| Sending | Allowlist, dry run, ledger, retry | Implemented |
| Secrets | In the system's credential store; no operation or log shows them | Implemented |
| Calls | Sound, video, chat, screen sharing, browser guests; nothing runs before the page is opened | Partial: see [CALLS.md](CALLS.md) |
| Teams, WhatsApp | Read and send | Partial: send only |
| Languages | Every interface text in every offered language | Implemented; translations not reviewed by people |
| Appearance | Readable in every skin (contrast 4.5 for text), zoom 60 to 250 percent | Implemented and tested |
| Welcome screen | Three starters, three pills from real state, can be switched off | Implemented |
| Ports | The app and the MCP server open none | Implemented; the meeting server is a separate program |

A release needs: all tests, lint, format and layer checks clean, and plain exes among the downloads.
