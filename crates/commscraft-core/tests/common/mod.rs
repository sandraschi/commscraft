//! Helpers shared by the integration tests.

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub type Log = Arc<Mutex<Vec<String>>>;

/// Mock HTTP server that records every raw request.
pub async fn spawn_http(
    handler: impl Fn(&str) -> (u16, Value) + Send + Sync + 'static,
) -> Result<(String, Log), std::io::Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let log: Log = Arc::default();
    let seen = Arc::clone(&log);
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (seen, handler) = (Arc::clone(&seen), Arc::clone(&handler));
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut buf = vec![0u8; 16_384];
                while let Ok(n) = stream.read(&mut buf).await {
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw).to_string();
                    let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let want = head
                            .lines()
                            .filter_map(|l| l.split_once(':'))
                            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                            .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        body.len() >= want
                    });
                    if done || n == 0 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&raw).to_string();
                let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
                seen.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(text);
                let (status, body) = handler(&path);
                let body = body.to_string();
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    Ok((format!("http://{addr}"), log))
}

pub fn requests(log: &Log) -> Vec<String> {
    log.lock().unwrap_or_else(PoisonError::into_inner).clone()
}
