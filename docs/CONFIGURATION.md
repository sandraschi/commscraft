# Configuration

- Precedence: process env, then `./.env`, then optional extra env files listed in `COMMSCRAFT_LEGACY_ENV_FILES` (path-list separated; opt-in, read-only). Other repos' `.env` files are never read implicitly.
- Sibling binaries (`devcraft-mcp`, `smbcraft-mcp`): `DEVCRAFT_MCP_BIN` / `SMBCRAFT_MCP_BIN`, then `%LOCALAPPDATA%\Programs\<Craft>`, then `PATH`.
- `devcraft_sync_routes` needs `repos_root` (or `COMMSCRAFT_REPOS_ROOT`); `migrate_legacy` takes explicit DB paths or `COMMSCRAFT_LEGACY_DISCORD_DB` / `COMMSCRAFT_LEGACY_COMMS_DB`.

## Files the app keeps

In `%LOCALAPPDATA%\commscraft` on Windows (the local data folder of your system elsewhere):

| File | Content |
|---|---|
| `ui.json` | Skin, zoom, sidebar, notifications, language |
| `calls.json` | Settings of the Calls page |
| `welcome_hide.flag` | Exists when the welcome screen should stay away at start |

Tokens saved in the app are in the credential store of the system, not in these files.

## Language and appearance

**Adapters & Settings > Appearance & Zoom** has the 15 skins, the language and the zoom. "Same as the system" follows the language of the system when the app has it, otherwise English. More about languages: [i18n.md](i18n.md).
