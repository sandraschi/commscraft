#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;
use std::sync::Arc;

use commscraft_core::config::CommsConfig;
use commscraft_core::model::AdapterKind;
use commscraft_core::templates::{extract_vars, render_template};
use commscraft_core::CommsEngine;
use serde_json::{json, Map, Value};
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

fn mem_engine() -> Result<CommsEngine, commscraft_core::CommsError> {
    CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
}

fn vars(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

#[test]
fn template_render_is_single_pass_and_reports_every_placeholder() -> TestResult {
    let body = "Hi {{name}}, ref {{  ticket.id}} and {{ name }}. Literal {{not a var}}.";
    assert_eq!(extract_vars(body), vec!["name", "ticket.id"]);

    // Irregular spacing is substituted, not silently left behind.
    let (out, missing) = render_template(
        body,
        &vars(json!({"name": "Joe Mocky", "ticket.id": 42})),
        true,
    )?;
    assert_eq!(
        out,
        "Hi Joe Mocky, ref 42 and Joe Mocky. Literal {{not a var}}."
    );
    assert!(missing.is_empty());

    // A value containing a placeholder is never expanded again.
    let (out, _) = render_template("{{a}}", &vars(json!({"a": "{{b}}", "b": "SECRET"})), true)?;
    assert_eq!(out, "{{b}}");

    // Strict mode errors; lenient mode keeps the placeholder and lists it.
    assert!(render_template("{{x}} {{y}}", &Map::new(), true).is_err());
    let (out, missing) = render_template("{{x}} {{y}} {{x}}", &Map::new(), false)?;
    assert_eq!(out, "{{x}} {{y}} {{x}}");
    assert_eq!(missing, vec!["x", "y"]);

    // Unterminated braces pass through untouched.
    let (out, _) = render_template("tail {{open", &Map::new(), false)?;
    assert_eq!(out, "tail {{open");
    Ok(())
}

#[tokio::test]
async fn contacts_upsert_list_resolve_delete() -> TestResult {
    let engine = mem_engine()?;
    let up = engine
        .dispatch_ops(
            "contact_upsert",
            &json!({
                "id": "joe",
                "display_name": "Joe Mocky",
                "tags": ["team", "ops"],
                "handles": {"discord": "joe#1234", "slack": "U0JOE"}
            }),
        )
        .await;
    assert_eq!(up["success"], json!(true));
    engine
        .dispatch_ops(
            "contact_upsert",
            &json!({"id": "hannes", "name": "Hannes Mockinger", "tags": "friends, ops"}),
        )
        .await;

    let all = engine.dispatch_ops("contact_list", &json!({})).await;
    assert_eq!(all["count"], json!(2));
    let ops = engine
        .dispatch_ops("contact_list", &json!({"tag": "OPS"}))
        .await;
    assert_eq!(ops["count"], json!(2));
    let friends = engine
        .dispatch_ops("contact_list", &json!({"tag": "friends"}))
        .await;
    assert_eq!(friends["count"], json!(1));

    let by_handle = engine
        .dispatch_ops(
            "contact_resolve",
            &json!({"query": "u0joe", "adapter": "slack"}),
        )
        .await;
    assert_eq!(by_handle["count"], json!(1));
    assert_eq!(by_handle["matches"][0]["id"], json!("joe"));
    let wrong_adapter = engine
        .dispatch_ops(
            "contact_resolve",
            &json!({"query": "u0joe", "adapter": "discord"}),
        )
        .await;
    assert_eq!(wrong_adapter["count"], json!(0));

    let del = engine
        .dispatch_ops("contact_delete", &json!({"id": "joe"}))
        .await;
    assert_eq!(del["deleted"], json!(true));
    let missing = engine
        .dispatch_ops("contact_upsert", &json!({"id": "x"}))
        .await;
    assert_eq!(missing["success"], json!(false));
    assert_eq!(missing["code"], json!("invalid_input"));
    Ok(())
}

#[tokio::test]
async fn template_crud_render_not_found_and_send_gates() -> TestResult {
    let engine = mem_engine()?;
    let up = engine
        .dispatch_ops(
            "template_upsert",
            &json!({"id": "standup", "adapter": "slack", "body": "Standup in {{mins}} min, {{who}}"}),
        )
        .await;
    assert_eq!(up["success"], json!(true));
    assert_eq!(up["variables"], json!(["mins", "who"]));

    let list = engine.dispatch_ops("template_list", &json!({})).await;
    assert_eq!(list["count"], json!(1));
    assert_eq!(list["templates"][0]["default_adapter"], json!("slack"));

    let r = engine
        .dispatch_ops(
            "template_render",
            &json!({"id": "standup", "vars": {"mins": 5, "who": "team"}}),
        )
        .await;
    assert_eq!(r["rendered"], json!("Standup in 5 min, team"));

    let nf = engine
        .dispatch_ops("template_render", &json!({"id": "nope"}))
        .await;
    assert_eq!(nf["code"], json!("not_found"));

    // Dry run renders without touching the outbox.
    let dry = engine
        .dispatch_ops(
            "template_send",
            &json!({"id": "standup", "target_id": "C1", "vars": {"mins": 5, "who": "team"}, "dry_run": true}),
        )
        .await;
    assert_eq!(dry["success"], json!(true));
    assert_eq!(dry["adapter"], json!("slack"));
    assert!(engine.store.list_outbox(None, 10)?.is_empty());

    // Missing variables block the send.
    let bad = engine
        .dispatch_ops(
            "template_send",
            &json!({"id": "standup", "target_id": "C1"}),
        )
        .await;
    assert_eq!(bad["code"], json!("invalid_input"));

    // Allowlist is enforced.
    engine
        .store
        .upsert_allowlist(AdapterKind::Slack, "C-ALLOWED", "#ok", true)?;
    let blocked = engine
        .dispatch_ops(
            "template_send",
            &json!({"id": "standup", "target_id": "C-OTHER", "vars": {"mins": 1, "who": "x"}}),
        )
        .await;
    assert_eq!(blocked["code"], json!("not_allowed"));

    let del = engine
        .dispatch_ops("template_delete", &json!({"id": "standup"}))
        .await;
    assert_eq!(del["deleted"], json!(true));
    Ok(())
}

#[tokio::test]
async fn template_send_delivers_through_outbox_against_mock_discord() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/channels/100/messages") => (200, json!({"id": "m-tpl-1"}).to_string()),
        _ => (404, json!({}).to_string()),
    })
    .await?;
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_token = Some("tok".to_string());
    cfg.discord_api_base = base;
    let engine = CommsEngine::open_in_memory(cfg)?;

    engine
        .dispatch_ops(
            "template_upsert",
            &json!({"id": "ship", "body": "Shipped {{version}}"}),
        )
        .await;
    let sent = engine
        .dispatch_ops(
            "template_send",
            &json!({"id": "ship", "channel_id": "100", "vars": {"version": "v0.10.0"}}),
        )
        .await;
    assert_eq!(sent["success"], json!(true), "{sent}");
    assert_eq!(sent["rendered"], json!("Shipped v0.10.0"));

    let outbox = engine.store.list_outbox(Some("sent"), 10)?;
    assert_eq!(outbox.len(), 1);
    assert_eq!(outbox[0].text, "Shipped v0.10.0");
    Ok(())
}

#[tokio::test]
async fn export_then_import_snapshot_round_trips_config() -> TestResult {
    let src = mem_engine()?;
    src.store
        .upsert_allowlist(AdapterKind::Discord, "111", "#general", true)?;
    src.store
        .upsert_notify_route("repo:commscraft", AdapterKind::Discord, "222", "ci")?;
    src.store.upsert_rule(
        Some("r1"),
        "deploy keyword",
        AdapterKind::Slack,
        "keyword",
        "deploy",
        "notify",
        true,
    )?;
    src.dispatch_ops(
        "contact_upsert",
        &json!({"id": "joe", "display_name": "Joe Mocky", "handles": {"discord": "joe"}}),
    )
    .await;
    src.dispatch_ops(
        "template_upsert",
        &json!({"id": "t1", "adapter": "telegram", "body": "Hi {{n}}"}),
    )
    .await;

    let exported = src.dispatch_ops("export_snapshot", &json!({})).await;
    let snapshot = exported["snapshot"].clone();
    assert!(snapshot.is_object());

    let dst = mem_engine()?;
    // Default is dry run: counts only, nothing written.
    let dry = dst
        .dispatch_ops("import_snapshot", &json!({"snapshot": snapshot}))
        .await;
    assert_eq!(dry["dry_run"], json!(true));
    assert_eq!(dry["imported"]["allowlist"], json!(1));
    assert_eq!(dry["imported"]["contacts"], json!(1));
    assert!(dst.store.list_allowlist(None)?.is_empty());

    let real = dst
        .dispatch_ops(
            "import_snapshot",
            &json!({"snapshot": snapshot, "dry_run": false}),
        )
        .await;
    assert_eq!(real["success"], json!(true), "{real}");
    assert_eq!(dst.store.list_allowlist(None)?.len(), 1);
    assert_eq!(dst.store.list_notify_routes()?.len(), 1);
    let rules = dst.store.list_rules()?;
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].id, "r1");
    assert_eq!(rules[0].adapter, AdapterKind::Slack);
    assert_eq!(dst.store.list_contacts(None)?.len(), 1);
    let tpls = dst.store.list_templates()?;
    assert_eq!(tpls.len(), 1);
    assert_eq!(tpls[0].default_adapter, AdapterKind::Telegram);

    // Importing twice is idempotent (upserts, not duplicates).
    dst.dispatch_ops(
        "import_snapshot",
        &json!({"snapshot": snapshot, "dry_run": false}),
    )
    .await;
    assert_eq!(dst.store.list_allowlist(None)?.len(), 1);
    assert_eq!(dst.store.list_rules()?.len(), 1);

    let none = dst.dispatch_ops("import_snapshot", &json!({})).await;
    assert_eq!(none["code"], json!("invalid_input"));
    Ok(())
}

#[tokio::test]
async fn ingest_webhook_parses_sources_stores_and_matches_rules() -> TestResult {
    let engine = mem_engine()?;
    engine.store.upsert_rule(
        Some("wa-urgent"),
        "urgent",
        AdapterKind::WhatsApp,
        "keyword",
        "urgent",
        "notify",
        true,
    )?;

    let wa = json!({
        "entry": [{"changes": [{"value": {
            "metadata": {"phone_number_id": "PN1"},
            "contacts": [{"wa_id": "4366012345", "profile": {"name": "Joe Mocky"}}],
            "messages": [
                {"from": "4366012345", "text": {"body": "URGENT: server down"}},
                {"from": "4366012345", "type": "image"}
            ]
        }}]}]
    });
    let res = engine
        .dispatch_ops(
            "ingest_webhook",
            &json!({"source": "whatsapp", "payload": wa}),
        )
        .await;
    assert_eq!(res["success"], json!(true), "{res}");
    assert_eq!(res["parsed_count"], json!(1));
    assert_eq!(res["stored_count"], json!(1));
    assert_eq!(res["messages"][0]["author_name"], json!("Joe Mocky"));
    assert_eq!(
        res["rule_matches"][0]["matches"][0]["rule_id"],
        json!("wa-urgent")
    );
    let inbox = engine
        .store
        .list_inbound(Some(AdapterKind::WhatsApp), None, 10)?;
    assert_eq!(inbox.len(), 1);

    let teams = engine
        .dispatch_ops(
            "ingest_webhook",
            &json!({"source": "teams", "dry_run": true, "payload": {
                "text": "hello", "from": {"id": "u1", "name": "Hannes Mockinger"}
            }}),
        )
        .await;
    assert_eq!(teams["parsed_count"], json!(1));
    assert_eq!(teams["stored_count"], json!(0));

    let generic_no_adapter = engine
        .dispatch_ops(
            "ingest_webhook",
            &json!({"source": "generic", "payload": {"text": "hi"}}),
        )
        .await;
    assert_eq!(generic_no_adapter["code"], json!("invalid_input"));

    let bad_source = engine
        .dispatch_ops("ingest_webhook", &json!({"source": "irc", "payload": {}}))
        .await;
    assert_eq!(bad_source["code"], json!("invalid_input"));
    Ok(())
}
