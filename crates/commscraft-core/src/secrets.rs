//! Bot tokens in the operating system's credential store: Windows Credential Manager,
//! macOS Keychain, or the Secret Service on Linux.
//!
//! The environment and `.env` win over a stored token. No operation of the MCP server or CLI
//! reads or writes these entries; only the settings page does.

use crate::error::{CommsError, CommsResult};

const SERVICE: &str = "commscraft";
const MAX_LEN: usize = 2000;

/// A token the settings page can store. `key` is also its environment variable.
pub struct Token {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}

pub const TOKENS: [Token; 4] = [
    Token {
        key: "TELEGRAM_BOT_TOKEN",
        label: "Telegram bot",
        help: "In Telegram, write /newbot to @BotFather",
    },
    Token {
        key: "DISCORD_BOT_TOKEN",
        label: "Discord bot",
        help: "discord.com/developers, Bot, with the Message Content intent switched on",
    },
    Token {
        key: "SLACK_BOT_TOKEN",
        label: "Slack bot",
        help: "Starts with xoxb-",
    },
    Token {
        key: "SLACK_APP_TOKEN",
        label: "Slack app-level token",
        help: "Starts with xapp-, needed to receive messages",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenSource {
    Environment,
    Stored,
    Missing,
}

fn entry(key: &str) -> CommsResult<keyring::Entry> {
    if !TOKENS.iter().any(|t| t.key == key) {
        return Err(CommsError::InvalidInput(format!(
            "{key} is not a token CommsCraft stores"
        )));
    }
    // Fleet naming: service is the app, entry is lower case, `telegram-bot-token`.
    let name = key.to_ascii_lowercase().replace('_', "-");
    keyring::Entry::new(SERVICE, &name).map_err(|e| store_error(&e))
}

fn store_error(e: &keyring::Error) -> CommsError {
    CommsError::Io(format!("credential store: {e}"))
}

/// The stored token. A missing or unreachable store counts as "not stored", so CommsCraft
/// also starts on a machine without one.
pub fn stored(key: &str) -> Option<String> {
    let value = entry(key).ok()?.get_password().ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub fn store(key: &str, value: &str) -> CommsResult<()> {
    let value = check(value)?;
    entry(key)?.set_password(value).map_err(|e| store_error(&e))
}

/// Returns whether there was a stored token.
pub fn remove(key: &str) -> CommsResult<bool> {
    match entry(key)?.delete_credential() {
        Ok(()) => Ok(true),
        Err(keyring::Error::NoEntry) => Ok(false),
        Err(e) => Err(store_error(&e)),
    }
}

/// Catches a bad paste. The error never repeats the value.
pub fn check(value: &str) -> CommsResult<&str> {
    let value = value.trim();
    let clean = value.chars().all(|c| c.is_ascii_graphic());
    if value.is_empty() || value.len() > MAX_LEN || !clean {
        return Err(CommsError::InvalidInput(
            "that does not look like a token: it must be one word without spaces".to_string(),
        ));
    }
    Ok(value)
}

pub fn source(key: &str) -> TokenSource {
    let from_env = |k: &str| crate::config::env_value(k).is_some();
    if from_env(key) || (key == "DISCORD_BOT_TOKEN" && from_env("DISCORD_TOKEN")) {
        TokenSource::Environment
    } else if stored(key).is_some() {
        TokenSource::Stored
    } else {
        TokenSource::Missing
    }
}
