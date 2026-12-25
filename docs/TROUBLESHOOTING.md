# Troubleshooting

| You see | Reason and remedy |
|---|---|
| "No account connected" on the welcome screen | Open **Adapters & Settings** and paste a bot token. |
| The bot ignores `!` commands and reactions | Your account is not listed as owner. Send the bot a message, then click **This is me** under **Bridge & Rules > My Accounts**. |
| Discord connects but messages are empty | Switch on the Message Content intent for the bot in Discord's developer portal. |
| Telegram chats are missing | Telegram offers no list of chats. A chat appears once someone writes to the bot. |
| `not_allowed` when sending | The adapter has at least one allowlist rule and this target is not in it. Add it under **Outbox & Allowlist**. |
| `not_implemented` for Teams or WhatsApp | These two can only send. |
| AI features do not work | Pick an installed model under **Adapters & Settings**; Ollama or LM Studio must be running. |
| Nothing arrives, nothing is sent on schedule | Listeners and schedules run only while the app is open. |
| A call hears itself | There is no echo cancellation. Use headphones. |
| Calls cannot reach the server | The address belongs into **Settings** on the Calls page, and everyone in the call must be able to reach it. See [CALLS.md](CALLS.md). |
| Boxes instead of Chinese, Japanese or Korean | Install a font for them, for example `fonts-noto-cjk` on Linux. |
| The welcome screen is gone | **Help > Welcome Screen...** brings it back, with the box for showing it at start. |
