//! Opt-in LIVE smoke tests against the real services.
//!
//! Every other adapter test in this repo talks to a local mock server written alongside the
//! adapter, so it proves the code matches our reading of each API, not the API itself. These
//! tests close that gap with strictly read-only calls (identity / auth checks only, never a
//! send, post, reaction or delete).
//!
//! They are skipped unless `COMMSCRAFT_LIVE=1` is set, and each adapter is also skipped when its
//! credentials are not configured. Run with:
//!
//! ```text
//! $env:COMMSCRAFT_LIVE = "1"; cargo test -p commscraft-core --test live_smoke_tests -- --nocapture
//! ```
//!
//! Credentials come from the normal config precedence (process env, then `.env`). Secrets are
//! never printed.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::sync::Arc;
use std::time::Duration;

use commscraft_core::adapters::bluesky::BlueskyClient;
use commscraft_core::adapters::discord::DiscordClient;
use commscraft_core::adapters::mastodon::MastodonClient;
use commscraft_core::adapters::matrix::MatrixClient;
use commscraft_core::adapters::slack::SlackClient;
use commscraft_core::adapters::slack_ws::open_socket_mode_url;
use commscraft_core::adapters::telegram::TelegramClient;
use commscraft_core::config::CommsConfig;
use commscraft_core::listeners::{run_listener, ListenerState, StatusBoard};
use commscraft_core::{AdapterKind, CommsEngine};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Returns the live config, or `None` (with a note on stderr) when live tests are not enabled.
fn live_config(adapter: &str) -> Option<CommsConfig> {
    if std::env::var("COMMSCRAFT_LIVE").ok().as_deref() != Some("1") {
        eprintln!("SKIP {adapter}: set COMMSCRAFT_LIVE=1 to run live smoke tests");
        return None;
    }
    Some(CommsConfig::load())
}

fn skip_unconfigured(adapter: &str, why: &str) {
    eprintln!("SKIP {adapter}: not configured ({why})");
}

#[tokio::test]
async fn live_discord_identity_and_guilds() -> TestResult {
    let Some(cfg) = live_config("discord") else {
        return Ok(());
    };
    if cfg.discord_token.is_none() {
        skip_unconfigured("discord", "DISCORD_BOT_TOKEN");
        return Ok(());
    }
    let client = DiscordClient::from_config(&cfg)?;
    let me = client.get_me().await?;
    assert!(me.get("id").is_some(), "discord /users/@me returned no id");
    let guilds = client.list_guilds().await?;
    assert!(guilds.is_array(), "discord guild list was not an array");
    eprintln!(
        "OK discord: bot id present, {} guild(s) visible",
        guilds.as_array().map(Vec::len).unwrap_or(0)
    );
    Ok(())
}

#[tokio::test]
async fn live_telegram_get_me() -> TestResult {
    let Some(cfg) = live_config("telegram") else {
        return Ok(());
    };
    if cfg.telegram_token.is_none() {
        skip_unconfigured("telegram", "TELEGRAM_BOT_TOKEN");
        return Ok(());
    }
    let client = TelegramClient::from_config(&cfg)?;
    let me = client.get_me().await?;
    assert!(!me.is_null(), "telegram getMe returned null");
    eprintln!("OK telegram: getMe succeeded");
    Ok(())
}

#[tokio::test]
async fn live_slack_auth_and_socket_mode_url() -> TestResult {
    let Some(cfg) = live_config("slack") else {
        return Ok(());
    };
    if cfg.slack_bot_token.is_some() {
        let client = SlackClient::from_config(&cfg)?;
        let auth = client.auth_test().await?;
        assert!(!auth.is_null(), "slack auth.test returned null");
        eprintln!("OK slack: auth.test succeeded");
    } else {
        skip_unconfigured("slack web api", "SLACK_BOT_TOKEN");
    }
    if let Some(app_token) = cfg.slack_app_token.as_deref() {
        // Only asks Slack for a one-time wss URL; no socket is opened.
        let url = open_socket_mode_url(&cfg.slack_api_base, app_token).await?;
        assert!(
            url.starts_with("wss://"),
            "unexpected Socket Mode URL scheme"
        );
        eprintln!("OK slack: apps.connections.open returned a wss URL");
    } else {
        skip_unconfigured("slack socket mode", "SLACK_APP_TOKEN");
    }
    Ok(())
}

#[tokio::test]
async fn live_matrix_whoami_and_rooms() -> TestResult {
    let Some(cfg) = live_config("matrix") else {
        return Ok(());
    };
    if cfg.matrix_homeserver.is_none() || cfg.matrix_access_token.is_none() {
        skip_unconfigured("matrix", "MATRIX_HOMESERVER + MATRIX_ACCESS_TOKEN");
        return Ok(());
    }
    let client = MatrixClient::from_config(&cfg)?;
    let who = client.whoami().await?;
    assert!(
        who.get("user_id").is_some(),
        "matrix whoami returned no user_id"
    );
    let rooms = client.joined_rooms().await?;
    eprintln!("OK matrix: whoami ok, {} joined room(s)", rooms.len());
    Ok(())
}

#[tokio::test]
async fn live_bluesky_create_session() -> TestResult {
    let Some(cfg) = live_config("bluesky") else {
        return Ok(());
    };
    if cfg.bluesky_handle.is_none() || cfg.bluesky_app_password.is_none() {
        skip_unconfigured("bluesky", "BLUESKY_HANDLE + BLUESKY_APP_PASSWORD");
        return Ok(());
    }
    let client = BlueskyClient::from_config(&cfg)?;
    // Session object holds tokens: assert success only, never print it.
    let _session = client.create_session().await?;
    eprintln!("OK bluesky: createSession succeeded");
    Ok(())
}

#[tokio::test]
async fn live_mastodon_verify_credentials() -> TestResult {
    let Some(cfg) = live_config("mastodon") else {
        return Ok(());
    };
    if cfg.mastodon_instance_url.is_none() || cfg.mastodon_access_token.is_none() {
        skip_unconfigured("mastodon", "MASTODON_INSTANCE_URL + MASTODON_ACCESS_TOKEN");
        return Ok(());
    }
    let client = MastodonClient::from_config(&cfg)?;
    let me = client.verify_credentials().await?;
    assert!(
        me.get("id").is_some(),
        "mastodon verify_credentials returned no id"
    );
    eprintln!("OK mastodon: verify_credentials succeeded");
    Ok(())
}

/// Logs in to the real Gateway and listens. The engine is in memory with no owner and no
/// rules, so nothing can be sent or executed whatever arrives.
#[tokio::test]
async fn live_discord_gateway_reaches_connected() -> TestResult {
    let Some(mut cfg) = live_config("discord gateway") else {
        return Ok(());
    };
    if cfg.discord_token.is_none() {
        skip_unconfigured("discord gateway", "DISCORD_BOT_TOKEN");
        return Ok(());
    }
    cfg.owner_ids.clear();
    let engine = Arc::new(CommsEngine::open_in_memory(cfg)?);
    let board = StatusBoard::default();
    let task = tokio::spawn(run_listener(
        engine,
        AdapterKind::Discord,
        board.clone(),
        Arc::new(|| {}),
    ));
    let mut state = board.get(AdapterKind::Discord).state;
    for _ in 0..80 {
        state = board.get(AdapterKind::Discord).state;
        if matches!(
            state,
            ListenerState::Connected | ListenerState::Failed { .. }
        ) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    // Stay past the first heartbeat so an unacknowledged one would show up as a reconnect.
    if state == ListenerState::Connected {
        tokio::time::sleep(Duration::from_secs(50)).await;
    }
    let end = board.get(AdapterKind::Discord);
    task.abort();
    assert_eq!(end.state, ListenerState::Connected, "{end:?}");
    assert_eq!(end.reconnects, 0, "{end:?}");
    eprintln!("OK discord gateway: connected and stable past a heartbeat");
    Ok(())
}
