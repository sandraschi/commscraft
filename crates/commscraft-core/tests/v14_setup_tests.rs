#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

mod common;

use std::path::PathBuf;

use common::{requests, spawn_http};
use commscraft_core::llm::{is_cloud_model, is_installed, is_read_only_call, MODEL_SETTING};
use commscraft_core::secrets;
use commscraft_core::{CommsConfig, CommsEngine, CommsStore};
use serde_json::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_bad_paste_is_refused_without_repeating_it() {
    assert!(secrets::check(" 123:abc-DEF_9\n").is_ok_and(|t| t == "123:abc-DEF_9"));
    for bad in ["", "   ", "two words", "tok\u{e9}n", "a\nb"] {
        let error = secrets::check(bad).err().map(|e| e.to_string());
        assert!(
            error.is_some_and(|e| bad.trim().is_empty() || !e.contains(bad)),
            "{bad:?}"
        );
    }
    assert!(secrets::store("SOMETHING_ELSE", "x").is_err());
}

/// Uses the real credential store of this machine:
/// `cargo test -p commscraft-core --test v14_setup_tests -- --ignored`
#[test]
#[ignore = "writes to the operating system's credential store"]
fn real_credential_store_round_trip() -> TestResult {
    let key = "SLACK_APP_TOKEN";
    if secrets::stored(key).is_some() {
        println!("skipped: a real {key} is stored here");
        return Ok(());
    }
    secrets::store(key, "xapp-mock-value")?;
    let read = secrets::stored(key);
    assert!(secrets::remove(key)?);
    assert_eq!(read.as_deref(), Some("xapp-mock-value"));
    assert_eq!(secrets::stored(key), None);
    assert!(!secrets::remove(key)?);
    Ok(())
}

#[tokio::test]
async fn models_are_listed_and_a_missing_one_is_explained() -> TestResult {
    let (base, log) = spawn_http(|path| {
        if path.ends_with("/models") {
            let ids = ["mock-chat:12b", "mock-embed-text:latest", "big:cloud"];
            let data: Vec<_> = ids.iter().map(|id| json!({ "id": id })).collect();
            (200, json!({ "data": data }))
        } else {
            (404, json!({ "error": { "message": "model not found" } }))
        }
    })
    .await?;
    let mut c = CommsConfig::for_test(PathBuf::from(":memory:"));
    c.ollama_base_url = format!("{base}/v1");
    let e = CommsEngine::open_in_memory(c)?;
    let r = e.dispatch_ops("ai_models", &json!({})).await;
    assert_eq!(r["models"], json!(["big:cloud", "mock-chat:12b"]), "{r}");
    assert!(requests(&log)[0].starts_with("GET /v1/models"));

    let r = e
        .dispatch_ops("ai_draft_reply", &json!({ "context": "hi" }))
        .await;
    assert_eq!(r["code"], json!("not_configured"), "{r}");
    let error = r["error"].as_str().unwrap_or_default();
    assert!(error.contains("choose another under Adapters & Settings"));

    let installed = ["a:latest".to_string(), "b:7b".to_string()];
    assert!(is_installed("a", &installed) && is_installed("b:7b", &installed));
    assert!(!is_installed("b", &installed));
    assert!(is_cloud_model("big:cloud") && !is_cloud_model("a:latest"));
    let call = json!({ "operation": "ai_models" });
    assert!(is_read_only_call("commscraft_ops", &call));
    Ok(())
}

#[test]
fn the_chosen_model_survives_a_restart() -> TestResult {
    let db = std::env::temp_dir().join(format!("commscraft-model-{}.db", std::process::id()));
    CommsStore::open(&db)?.set_setting(MODEL_SETTING, "mock-chat:12b")?;
    let e = CommsEngine::open(CommsConfig::for_test(db.clone()))?;
    let model = e.config.ollama_model.clone();
    drop(e);
    for ext in ["db", "db-wal", "db-shm"] {
        let _ = std::fs::remove_file(db.with_extension(ext));
    }
    assert_eq!(model, "mock-chat:12b");
    Ok(())
}
