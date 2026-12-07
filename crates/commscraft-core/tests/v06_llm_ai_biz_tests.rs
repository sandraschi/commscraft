#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;
use std::sync::Arc;

use commscraft_core::ai_workflows::{daily_briefing, draft_reply, triage_inbox};
use commscraft_core::biz::{build_invoice_reminder_draft, route_biz_event};
use commscraft_core::config::CommsConfig;
use commscraft_core::llm::{
    build_chat_preprompt, chat_complete, chat_tool_definitions, is_read_only_call, ChatMessage,
    LlmProvider, LlmSettings,
};
use commscraft_core::model::AdapterKind;
use commscraft_core::notify::RateLimiter;
use commscraft_core::store::CommsStore;
use commscraft_core::CommsEngine;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type TestResult = Result<(), Box<dyn std::error::Error>>;

async fn spawn_mock_http(
    handler: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static,
) -> Result<String, std::io::Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let h = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16_384];
                if let Ok(n) = stream.read(&mut buf).await {
                    let raw = String::from_utf8_lossy(&buf[..n]);
                    let first_line = raw.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let path = parts.next().unwrap_or("/");
                    let (status, body) = h(method, path);
                    let resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                }
            });
        }
    });
    Ok(format!("http://{addr}"))
}

#[test]
fn preprompt_assembles_six_parts_in_order_and_estimates_tokens() {
    let pre = build_chat_preprompt(
        r#"{"version":"0.6.0"}"#,
        r#"{"page":"Today"}"#,
        "Be concise.",
        32_000,
    );
    assert!(!pre.truncated);
    assert!(pre.estimated_tokens > 50);
    assert!(pre.full_text.contains("commscraft v"));
    assert!(pre.full_text.contains("### Skill: commscraft"));
    assert!(pre.full_text.contains("## Live Status"));
    assert!(pre.full_text.contains("Be concise."));
    assert_eq!(pre.parts[0].0, "Header");
    assert_eq!(pre.parts[1].0, "Skills");
}

#[test]
fn read_only_classification_protects_all_writes() {
    assert!(is_read_only_call("commscraft_skill_read", &json!({})));
    assert!(is_read_only_call(
        "commscraft_ops",
        &json!({"operation": "status"})
    ));
    assert!(is_read_only_call(
        "commscraft_ops",
        &json!({"operation": "send", "dry_run": true})
    ));
    assert!(!is_read_only_call(
        "commscraft_ops",
        &json!({"operation": "send", "dry_run": false})
    ));
    assert!(!is_read_only_call(
        "commscraft_ops",
        &json!({"operation": "approval_resolve"})
    ));
    assert!(is_read_only_call(
        "commscraft_discord",
        &json!({"operation": "guilds"})
    ));
    assert!(!is_read_only_call(
        "commscraft_discord",
        &json!({"operation": "ban"})
    ));
}

#[test]
fn llm_provider_local_privacy_detection() {
    assert!(LlmProvider::Ollama.is_local("http://127.0.0.1:11434/v1"));
    assert!(LlmProvider::LmStudio.is_local("http://localhost:1234/v1"));
    assert!(LlmProvider::OpenAiCompat.is_local("http://127.0.0.1:8080/v1"));
    assert!(!LlmProvider::OpenAiCompat.is_local("https://api.openai.com/v1"));
}

#[tokio::test]
async fn chat_complete_parses_content_and_native_tool_calls() -> TestResult {
    let base = spawn_mock_http(|_, _| {
        (
            200,
            json!({
                "choices": [{
                    "message": {
                        "content": "Checking status now.",
                        "tool_calls": [{
                            "id": "call_1",
                            "type": "function",
                            "function": {
                                "name": "commscraft_ops",
                                "arguments": "{\"operation\":\"status\"}"
                            }
                        }]
                    }
                }]
            })
            .to_string(),
        )
    })
    .await?;

    let settings = LlmSettings::local_ollama(base, "llama3.2");
    let tools = chat_tool_definitions();
    let resp = chat_complete(
        &settings,
        "system",
        &[ChatMessage {
            role: "user".to_string(),
            content: "status?".to_string(),
            tool_call_id: None,
        }],
        Some(&tools),
    )
    .await?;

    assert_eq!(resp.content, "Checking status now.");
    assert_eq!(resp.tool_calls.len(), 1);
    assert_eq!(resp.tool_calls[0].name, "commscraft_ops");
    assert_eq!(resp.tool_calls[0].arguments["operation"], json!("status"));
    Ok(())
}

#[tokio::test]
async fn chat_complete_returns_real_error_never_fallback_text() -> TestResult {
    let base = spawn_mock_http(|_, _| (500, "model crashed".to_string())).await?;
    let settings = LlmSettings::local_ollama(base, "llama3.2");
    let err = chat_complete(
        &settings,
        "sys",
        &[ChatMessage {
            role: "user".to_string(),
            content: "hi".to_string(),
            tool_call_id: None,
        }],
        None,
    )
    .await;
    assert!(err.is_err());
    if let Err(e) = err {
        assert_eq!(e.code(), "http_error");
    }

    let no_model = LlmSettings::local_ollama("http://127.0.0.1:11434/v1", "  ");
    let err2 = chat_complete(&no_model, "sys", &[], None).await;
    assert!(err2.is_err());
    if let Err(e) = err2 {
        assert_eq!(e.code(), "not_configured");
    }
    Ok(())
}

#[tokio::test]
async fn ai_workflows_triage_draft_and_briefing_with_mock_llm() -> TestResult {
    let base = spawn_mock_http(|_, _| {
        (
            200,
            json!({
                "choices": [{
                    "message": {
                        "content": "## Urgent\n- Reply to Acme invoice \u{2014} due today."
                    }
                }]
            })
            .to_string(),
        )
    })
    .await?;

    let store = CommsStore::open_in_memory()?;
    store.store_inbound(
        AdapterKind::Discord,
        "100",
        "u1",
        "sandra",
        "Acme invoice due today",
        7,
    )?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.ollama_base_url = base;
    cfg.ollama_model = "llama3.2".to_string();

    let tri = triage_inbox(&store, &cfg, 10).await?;
    assert_eq!(tri["success"], json!(true));
    assert_eq!(tri["message_count"], json!(1));
    assert!(!tri["triage"].as_str().unwrap_or("").contains('\u{2014}'));

    let draft = draft_reply(&cfg, "Invoice overdue", "Send polite reminder", "formal").await?;
    assert_eq!(draft["success"], json!(true));
    assert_eq!(draft["tone"], json!("formal"));

    let brief = daily_briefing(&store, &cfg, Some(&json!({"overdue_invoices": 2}))).await?;
    assert_eq!(brief["success"], json!(true));
    assert_eq!(brief["counts"]["inbox"], json!(1));
    Ok(())
}

#[tokio::test]
async fn craft_biz_event_routing_and_invoice_reminder_draft() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let limiter = RateLimiter::default();

    let res = route_biz_event(
        &store,
        &cfg,
        &limiter,
        "invoice_overdue",
        "INV-42",
        "Invoice INV-42 overdue",
        "Acme GmbH EUR 1200",
        "100",
        true,
    )
    .await?;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["dry_run"], json!(true));
    assert_eq!(res["dedupe_key"], json!("biz:invoice_overdue:INV-42"));

    let draft = build_invoice_reminder_draft(&json!({
        "number": "INV-42",
        "client_name": "Acme GmbH",
        "total": 1200,
        "due_date": "2026-12-01"
    }));
    assert!(draft.contains("Acme GmbH"));
    assert!(draft.contains("INV-42"));
    Ok(())
}

#[tokio::test]
async fn engine_dispatches_biz_notify_event_and_triage_empty_inbox() -> TestResult {
    let engine = CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))?;
    let tri = engine.dispatch_ops("ai_triage_inbox", &json!({})).await;
    assert_eq!(tri["success"], json!(true));
    assert_eq!(tri["message_count"], json!(0));

    let biz = engine
        .dispatch_ops(
            "biz_notify_event",
            &json!({
                "event_kind": "contract_signed",
                "entity_id": "CTR-7",
                "title": "Signed with Vienna Labs",
                "body": "Annual support retainer",
                "channel_id": "100",
                "dry_run": true
            }),
        )
        .await;
    assert_eq!(biz["success"], json!(true));
    assert_eq!(biz["dedupe_key"], json!("biz:contract_signed:CTR-7"));
    Ok(())
}
