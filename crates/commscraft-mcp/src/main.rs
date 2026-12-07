#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

mod mcp;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use commscraft_core::{CommsConfig, CommsEngine, APP_VERSION};
use serde_json::{json, Value};

#[derive(Parser)]
#[command(
    name = "commscraft-mcp",
    version = APP_VERSION,
    about = "commscraft: Pure-Rust unified non-email comms MCP server & CLI"
)]
struct Cli {
    /// Run as pure stdio MCP 2024-11-05 server
    #[arg(long)]
    mcp: bool,

    /// Override SQLite database path
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Emit compact JSON output
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run as pure stdio MCP 2024-11-05 server
    Mcp,
    /// Show commscraft status and adapter health
    Status,
    /// Invoke a tool directly (`commscraft_ops` or `commscraft_discord`)
    Tool {
        /// Tool name (`commscraft_ops` or `commscraft_discord`)
        name: String,
        /// Operation name (e.g. `status`, `adapters`, `notify_send`, `guilds`)
        #[arg(long, default_value = "status")]
        operation: String,
        /// Optional JSON object of arguments
        #[arg(long)]
        args: Option<String>,
        /// Optional adapter override
        #[arg(long)]
        adapter: Option<String>,
        /// Optional channel_id / target_id
        #[arg(long)]
        channel_id: Option<String>,
        /// Optional text / content
        #[arg(long)]
        text: Option<String>,
        /// Dry-run flag
        #[arg(long)]
        dry_run: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(err) => {
            eprintln!("failed to start tokio runtime: {err}");
            return ExitCode::FAILURE;
        }
    };

    let mut cfg = CommsConfig::load();
    if let Some(db) = cli.db {
        cfg.db_path = db;
    }
    let engine = match CommsEngine::open(cfg) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("failed to open commscraft store: {err}");
            return ExitCode::FAILURE;
        }
    };

    if cli.mcp || matches!(cli.command, Some(Commands::Mcp)) {
        return match rt.block_on(mcp::run_mcp_stdio(&engine)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("mcp error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    let output: Value = match cli.command {
        None | Some(Commands::Status) => rt.block_on(engine.dispatch_ops("status", &json!({}))),
        Some(Commands::Mcp) => json!({ "success": true }),
        Some(Commands::Tool {
            name,
            operation,
            args,
            adapter,
            channel_id,
            text,
            dry_run,
        }) => {
            let mut payload = match args {
                Some(raw) => match serde_json::from_str::<Value>(&raw) {
                    Ok(v) => v,
                    Err(err) => {
                        eprintln!("invalid --args JSON: {err}");
                        return ExitCode::FAILURE;
                    }
                },
                None => json!({}),
            };
            if let Some(obj) = payload.as_object_mut() {
                obj.entry("operation").or_insert_with(|| json!(operation));
                if let Some(a) = adapter {
                    obj.insert("adapter".to_string(), json!(a));
                }
                if let Some(ch) = channel_id {
                    obj.insert("channel_id".to_string(), json!(ch));
                    obj.entry("target_id").or_insert_with(|| json!(ch));
                }
                if let Some(t) = text {
                    obj.insert("text".to_string(), json!(t));
                    obj.entry("content").or_insert_with(|| json!(t));
                }
                if dry_run {
                    obj.insert("dry_run".to_string(), json!(true));
                }
            }
            rt.block_on(mcp::call_tool(&engine, &name, &payload))
        }
    };

    let rendered = if cli.json {
        serde_json::to_string(&output)
    } else {
        serde_json::to_string_pretty(&output)
    };
    match rendered {
        Ok(s) => println!("{s}"),
        Err(err) => {
            eprintln!("failed to serialize output: {err}");
            return ExitCode::FAILURE;
        }
    }
    if output.get("success").and_then(Value::as_bool) == Some(false) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use commscraft_core::CommsConfig;
    use std::path::PathBuf;

    fn test_engine() -> Result<CommsEngine, String> {
        CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
            .map_err(|e| e.to_string())
    }

    #[test]
    fn tools_list_exposes_two_portmanteau_tools() {
        let list = mcp::tools_list();
        let tools = list
            .get("tools")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        assert_eq!(tools, 2);
    }

    #[tokio::test]
    async fn jsonrpc_initialize_and_tools_list_and_call() {
        let Ok(engine) = test_engine() else {
            return;
        };
        let init = mcp::handle_jsonrpc_message(
            &engine,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        )
        .await;
        assert!(init.is_some());
        if let Some(resp) = init {
            assert_eq!(
                resp["result"]["protocolVersion"],
                json!(mcp::MCP_PROTOCOL_VERSION)
            );
        }

        let notif = mcp::handle_jsonrpc_message(
            &engine,
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        )
        .await;
        assert!(notif.is_none());

        let call = mcp::handle_jsonrpc_message(
            &engine,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "commscraft_ops",
                    "arguments": { "operation": "status" }
                }
            }),
        )
        .await;
        assert!(call.is_some());
        if let Some(resp) = call {
            assert_eq!(resp["result"]["isError"], json!(false));
        }
    }

    #[tokio::test]
    async fn unknown_tool_returns_structured_error() {
        let Ok(engine) = test_engine() else {
            return;
        };
        let res = mcp::call_tool(&engine, "nope", &json!({})).await;
        assert_eq!(res["success"], json!(false));
        assert_eq!(res["code"], json!("unknown_tool"));
    }
}
