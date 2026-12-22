use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::model::AdapterKind;

/// Runtime configuration resolved with this precedence:
/// 1. Explicit override (builder / test)
/// 2. Process environment variables
/// 3. Repo `.env` file
/// 4. Optional extra env files listed in `COMMSCRAFT_LEGACY_ENV_FILES` (opt-in, read-only)
/// 5. For bot tokens, the operating system's credential store (`secrets.rs`)
#[derive(Debug, Clone)]
pub struct CommsConfig {
    pub db_path: PathBuf,
    pub retention_days: i64,
    pub discord_token: Option<String>,
    pub discord_api_base: String,
    pub discord_gateway_url: String,
    /// Chat accounts allowed to run commands and resolve approvals (`COMMSCRAFT_OWNER_IDS`),
    /// in addition to the owners stored in the database.
    pub owner_ids: Vec<(AdapterKind, String)>,
    pub discord_guild_id: Option<String>,
    pub discord_notify_channel_id: Option<String>,
    pub discord_approvals_channel_id: Option<String>,
    pub telegram_token: Option<String>,
    pub telegram_api_base: String,
    pub slack_bot_token: Option<String>,
    pub slack_app_token: Option<String>,
    pub slack_webhook_url: Option<String>,
    pub slack_api_base: String,
    pub matrix_homeserver: Option<String>,
    pub matrix_access_token: Option<String>,
    pub bluesky_pds_url: String,
    pub bluesky_handle: Option<String>,
    pub bluesky_app_password: Option<String>,
    pub mastodon_instance_url: Option<String>,
    pub mastodon_access_token: Option<String>,
    pub teams_webhook_url: Option<String>,
    pub whatsapp_api_base: String,
    pub whatsapp_phone_number_id: Option<String>,
    pub whatsapp_access_token: Option<String>,
    pub signal_rest_url: Option<String>,
    pub signal_sender_number: Option<String>,
    pub devcraft_bin: Option<PathBuf>,
    pub smbcraft_bin: Option<PathBuf>,
    pub memops_url: String,
    pub ollama_base_url: String,
    pub ollama_model: String,
}

impl CommsConfig {
    pub fn load() -> Self {
        let files = env_files();
        let get = |key: &str| lookup(key, &files);
        // A token saved on the settings page is used when the environment has none.
        let token = |key: &str| get(key).or_else(|| crate::secrets::stored(key));

        let db_path = get("COMMSCRAFT_DB")
            .map(PathBuf::from)
            .unwrap_or_else(default_db_path);

        let retention_days = get("COMMSCRAFT_RETENTION_DAYS")
            .and_then(|s| s.parse::<i64>().ok())
            .map(|d| d.clamp(1, 365))
            .unwrap_or(7);

        let devcraft_bin = resolve_devcraft_bin(get("DEVCRAFT_MCP_BIN"));
        let smbcraft_bin = crate::biz::resolve_smbcraft_bin(get("SMBCRAFT_MCP_BIN").as_deref());

        Self {
            db_path,
            retention_days,
            discord_token: get("DISCORD_TOKEN").or_else(|| token("DISCORD_BOT_TOKEN")),
            discord_api_base: get("DISCORD_API_BASE")
                .unwrap_or_else(|| "https://discord.com/api/v10".to_string()),
            discord_gateway_url: get("DISCORD_GATEWAY_URL")
                .unwrap_or_else(|| crate::adapters::discord_ws::DISCORD_GATEWAY_URL.to_string()),
            owner_ids: parse_owner_ids(&get("COMMSCRAFT_OWNER_IDS").unwrap_or_default()),
            discord_guild_id: get("DISCORD_GUILD_ID"),
            discord_notify_channel_id: get("DISCORD_NOTIFY_CHANNEL_ID"),
            discord_approvals_channel_id: get("DISCORD_APPROVALS_CHANNEL_ID"),
            telegram_token: token("TELEGRAM_BOT_TOKEN"),
            telegram_api_base: get("TELEGRAM_API_BASE")
                .unwrap_or_else(|| "https://api.telegram.org".to_string()),
            slack_bot_token: token("SLACK_BOT_TOKEN"),
            slack_app_token: token("SLACK_APP_TOKEN"),
            slack_webhook_url: get("SLACK_WEBHOOK_URL"),
            slack_api_base: get("SLACK_API_BASE")
                .unwrap_or_else(|| "https://slack.com/api".to_string()),
            matrix_homeserver: get("MATRIX_HOMESERVER"),
            matrix_access_token: get("MATRIX_ACCESS_TOKEN"),
            bluesky_pds_url: get("BLUESKY_PDS_URL")
                .unwrap_or_else(|| "https://bsky.social".to_string()),
            bluesky_handle: get("BLUESKY_HANDLE"),
            bluesky_app_password: get("BLUESKY_APP_PASSWORD"),
            mastodon_instance_url: get("MASTODON_INSTANCE_URL"),
            mastodon_access_token: get("MASTODON_ACCESS_TOKEN"),
            teams_webhook_url: get("TEAMS_WEBHOOK_URL"),
            whatsapp_api_base: get("WHATSAPP_API_BASE")
                .unwrap_or_else(|| "https://graph.facebook.com/v21.0".to_string()),
            whatsapp_phone_number_id: get("WHATSAPP_PHONE_NUMBER_ID"),
            whatsapp_access_token: get("WHATSAPP_ACCESS_TOKEN"),
            signal_rest_url: get("SIGNAL_REST_URL"),
            signal_sender_number: get("SIGNAL_SENDER_NUMBER"),
            devcraft_bin,
            smbcraft_bin,
            memops_url: get("MEMOPS_URL").unwrap_or_else(|| "http://localhost:10705".to_string()),
            ollama_base_url: get("OLLAMA_BASE_URL")
                .or_else(|| get("DISCORD_SAMPLING_BASE_URL"))
                .unwrap_or_else(|| "http://127.0.0.1:11434/v1".to_string()),
            ollama_model: get("OLLAMA_MODEL")
                .or_else(|| get("DISCORD_SAMPLING_MODEL"))
                .unwrap_or_else(|| "llama3.2".to_string()),
        }
    }

    pub fn for_test(db_path: PathBuf) -> Self {
        Self {
            db_path,
            retention_days: 7,
            discord_token: None,
            discord_api_base: "https://discord.com/api/v10".to_string(),
            discord_gateway_url: "ws://127.0.0.1:1".to_string(),
            owner_ids: Vec::new(),
            discord_guild_id: None,
            discord_notify_channel_id: None,
            discord_approvals_channel_id: None,
            telegram_token: None,
            telegram_api_base: "https://api.telegram.org".to_string(),
            slack_bot_token: None,
            slack_app_token: None,
            slack_webhook_url: None,
            slack_api_base: "https://slack.com/api".to_string(),
            matrix_homeserver: None,
            matrix_access_token: None,
            bluesky_pds_url: "https://bsky.social".to_string(),
            bluesky_handle: None,
            bluesky_app_password: None,
            mastodon_instance_url: None,
            mastodon_access_token: None,
            teams_webhook_url: None,
            whatsapp_api_base: "https://graph.facebook.com/v21.0".to_string(),
            whatsapp_phone_number_id: None,
            whatsapp_access_token: None,
            signal_rest_url: None,
            signal_sender_number: None,
            devcraft_bin: None,
            smbcraft_bin: None,
            memops_url: "http://127.0.0.1:1".to_string(),
            ollama_base_url: "http://127.0.0.1:1/v1".to_string(),
            ollama_model: "llama3.2".to_string(),
        }
    }
}

/// Values from `.env` and the opt-in legacy files, highest precedence last.
fn env_files() -> HashMap<String, String> {
    // Extra files are read only when listed in COMMSCRAFT_LEGACY_ENV_FILES (platform path-list
    // separator), so no other repo's secrets are ever read implicitly.
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(list) = std::env::var_os("COMMSCRAFT_LEGACY_ENV_FILES") {
        paths.extend(std::env::split_paths(&list));
    }
    paths.push(PathBuf::from(".env"));
    paths
        .iter()
        .filter(|p| p.is_file())
        .flat_map(|p| parse_dotenv(p))
        .collect()
}

fn lookup(key: &str, files: &HashMap<String, String>) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| files.get(key).cloned().filter(|v| !v.is_empty()))
}

/// A setting from the process environment or an env file.
pub fn env_value(key: &str) -> Option<String> {
    lookup(key, &env_files())
}

/// Parse `discord:123,telegram:456,slack:U1`. Entries without a known adapter are dropped.
pub fn parse_owner_ids(raw: &str) -> Vec<(AdapterKind, String)> {
    raw.split(',')
        .filter_map(|part| {
            let (adapter, id) = part.trim().split_once(':')?;
            let id = id.trim();
            (!id.is_empty()).then_some((adapter.trim().parse().ok()?, id.to_string()))
        })
        .collect()
}

pub fn parse_dotenv(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(content) = std::fs::read_to_string(path) else {
        return map;
    };
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_string();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim()
                .to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

/// Per-user data directory for commscraft: `%LOCALAPPDATA%\commscraft` on Windows,
/// `~/.local/share/commscraft` on Linux, `~/Library/Application Support/commscraft` on macOS.
pub fn app_data_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("commscraft"))
}

fn default_db_path() -> PathBuf {
    app_data_dir()
        .map(|d| d.join("commscraft.sqlite3"))
        .unwrap_or_else(|| PathBuf::from("data").join("commscraft.sqlite3"))
}

fn resolve_devcraft_bin(explicit: Option<String>) -> Option<PathBuf> {
    resolve_sibling_bin(explicit.as_deref(), "devcraft-mcp", "DevCraft")
}

/// Locate a sibling craft executable without machine-specific paths: explicit override first,
/// then the per-user install dir (`%LOCALAPPDATA%\Programs\<install_dir>`), then `PATH`.
pub fn resolve_sibling_bin(
    explicit: Option<&str>,
    bin_stem: &str,
    install_dir: &str,
) -> Option<PathBuf> {
    if let Some(raw) = explicit {
        let p = PathBuf::from(raw.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let file_name = if cfg!(windows) {
        format!("{bin_stem}.exe")
    } else {
        bin_stem.to_string()
    };
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(local)
            .join("Programs")
            .join(install_dir)
            .join(&file_name);
        if p.is_file() {
            return Some(p);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(&file_name))
        .find(|p| p.is_file())
}
