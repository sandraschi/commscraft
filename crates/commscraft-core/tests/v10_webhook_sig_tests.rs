use commscraft_core::webhook_sig::{
    encode_base64, encode_hex, hmac_sha256, sha256, sign_sha256_hex, sign_teams_hmac,
    verify_webhook_signature,
};
use commscraft_core::{CommsConfig, CommsEngine};
use serde_json::json;

#[test]
fn sha256_and_hmac_match_standard_vectors() {
    // FIPS 180-4 SHA-256("abc")
    assert_eq!(
        encode_hex(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
    assert_eq!(
        encode_hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn whatsapp_and_teams_signatures_verify_and_fail_closed() {
    let raw = r#"{"text":"hello teams","from":{"id":"u1","name":"Sandra"}}"#;

    // WhatsApp sha256=<hex>
    let wa_secret = "wa-app-secret-123";
    let wa_sig = sign_sha256_hex(wa_secret.as_bytes(), raw.as_bytes());
    assert!(verify_webhook_signature("whatsapp", raw.as_bytes(), &wa_sig, wa_secret).is_ok());
    assert!(verify_webhook_signature("whatsapp", raw.as_bytes(), &wa_sig, "wrong-secret").is_err());
    assert!(verify_webhook_signature("whatsapp", b"tampered", &wa_sig, wa_secret).is_err());
    assert!(verify_webhook_signature("whatsapp", raw.as_bytes(), "HMAC abc=", wa_secret).is_err());

    // Teams HMAC <base64> with base64-encoded secret (Microsoft Teams standard)
    let raw_key = b"super-secret-teams-key-bytes-012";
    let teams_secret_b64 = encode_base64(raw_key);
    let teams_sig = sign_teams_hmac(raw_key, raw.as_bytes());
    assert!(
        verify_webhook_signature("teams", raw.as_bytes(), &teams_sig, &teams_secret_b64).is_ok()
    );
    assert!(verify_webhook_signature("teams", b"tampered", &teams_sig, &teams_secret_b64).is_err());
}

#[tokio::test]
async fn ingest_webhook_verifies_signature_and_rejects_missing_or_bad_sig() {
    let engine =
        CommsEngine::open_in_memory(CommsConfig::for_test(std::path::PathBuf::from(":memory:")))
            .unwrap_or_else(|e| {
                unreachable!("in-memory engine failed: {e}");
            });
    let raw = r#"{"text":"Build passed","channelId":"teams-1","from":{"id":"u1","name":"CI"}}"#;
    let secret = "my-relay-secret";
    let sig = sign_sha256_hex(secret.as_bytes(), raw.as_bytes());

    // Valid signed webhook via raw_body
    let ok = engine
        .dispatch_ops(
            "ingest_webhook",
            &json!({
                "source": "teams",
                "raw_body": raw,
                "signature": sig,
                "secret": secret,
                "dry_run": false,
            }),
        )
        .await;
    assert_eq!(ok["success"], true);
    assert_eq!(ok["signature_verified"], true);
    assert_eq!(ok["stored_count"], 1);

    // Bad signature fails closed
    let bad = engine
        .dispatch_ops(
            "ingest_webhook",
            &json!({
                "source": "teams",
                "raw_body": raw,
                "signature": "sha256=0000000000000000000000000000000000000000000000000000000000000000",
                "secret": secret,
            }),
        )
        .await;
    assert_eq!(bad["success"], false);

    // Secret configured but signature missing fails closed
    let missing_sig = engine
        .dispatch_ops(
            "ingest_webhook",
            &json!({
                "source": "teams",
                "raw_body": raw,
                "secret": secret,
            }),
        )
        .await;
    assert_eq!(missing_sig["success"], false);
}
