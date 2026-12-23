#![forbid(unsafe_code)]
#![recursion_limit = "256"]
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
enum SkillAction {
    /// List bundled skills
    List,
    /// Print one bundled skill body
    Show { name: String },
    /// Export bundled skills to a directory
    Export {
        #[arg(long)]
        to: PathBuf,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum Commands {
    /// Run as pure stdio MCP 2024-11-05 server
    Mcp,
    /// Show commscraft status and adapter health
    Status,
    /// Bundled skills: list, show, or export
    Skills {
        #[command(subcommand)]
        action: SkillAction,
    },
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
        Some(Commands::Skills { action }) => match action {
            SkillAction::List => json!({
                "success": true,
                "skills": commscraft_core::skills::BUNDLED_SKILLS
                    .iter()
                    .map(|s| json!({ "name": s.name, "uri": s.uri, "description": s.description }))
                    .collect::<Vec<_>>()
            }),
            SkillAction::Show { name } => match commscraft_core::skills::get_skill(&name) {
                Some(s) => json!({ "success": true, "name": s.name, "uri": s.uri, "body": s.body }),
                None => json!({
                    "success": false,
                    "code": "invalid_input",
                    "error": format!("unknown skill '{name}'")
                }),
            },
            SkillAction::Export { to, force } => {
                match commscraft_core::skills::export_skills_to(&to, force) {
                    Ok(paths) => json!({
                        "success": true,
                        "written": paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>()
                    }),
                    Err(err) => json!({
                        "success": false,
                        "code": err.code(),
                        "error": err.to_string()
                    }),
                }
            }
        },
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
    fn tools_list_exposes_three_tools_including_skill_read() {
        let list = mcp::tools_list();
        let tools = list
            .get("tools")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        assert_eq!(tools, 3);
    }

    #[test]
    fn negotiate_protocol_echoes_supported_revisions_and_falls_back() {
        let p = |v: &str| json!({ "protocolVersion": v });
        assert_eq!(
            mcp::negotiate_protocol(Some(&p("2024-11-05"))),
            "2024-11-05"
        );
        assert_eq!(
            mcp::negotiate_protocol(Some(&p("2025-06-18"))),
            "2025-06-18"
        );
        assert_eq!(
            mcp::negotiate_protocol(Some(&p("2025-11-25"))),
            "2025-11-25"
        );
        assert_eq!(
            mcp::negotiate_protocol(Some(&p("1999-01-01"))),
            mcp::MCP_PROTOCOL_VERSION
        );
        assert_eq!(mcp::negotiate_protocol(None), mcp::MCP_PROTOCOL_VERSION);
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

    #[tokio::test]
    async fn resources_list_and_read_expose_bundled_skill() {
        let Ok(engine) = test_engine() else {
            return;
        };
        let listed = mcp::handle_jsonrpc_message(
            &engine,
            &json!({"jsonrpc": "2.0", "id": 10, "method": "resources/list", "params": {}}),
        )
        .await;
        assert!(listed.is_some());
        if let Some(resp) = listed {
            assert_eq!(
                resp["result"]["resources"][0]["uri"],
                json!("skill://commscraft")
            );
        }

        let read = mcp::handle_jsonrpc_message(
            &engine,
            &json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "resources/read",
                "params": { "uri": "skill://commscraft" }
            }),
        )
        .await;
        assert!(read.is_some());
        if let Some(resp) = read {
            let text = resp["result"]["contents"][0]["text"].as_str().unwrap_or("");
            assert!(text.contains("commscraft_ops"));
            assert!(text.contains("commscraft_discord"));
        }

        let missing = mcp::handle_jsonrpc_message(
            &engine,
            &json!({
                "jsonrpc": "2.0",
                "id": 12,
                "method": "resources/read",
                "params": { "uri": "skill://nope" }
            }),
        )
        .await;
        assert!(missing.is_some());
        if let Some(resp) = missing {
            assert_eq!(resp["error"]["code"], json!(-32002));
        }

        let skill_tool = mcp::call_tool(&engine, "commscraft_skill_read", &json!({})).await;
        assert_eq!(skill_tool["success"], json!(true));
        let skill_body = mcp::call_tool(
            &engine,
            "commscraft_skill_read",
            &json!({"name": "commscraft"}),
        )
        .await;
        assert_eq!(skill_body["success"], json!(true));
    }

    #[test]
    fn bundled_skill_matches_exposed_mcp_tools_and_exports() {
        let tools = mcp::tools_list();
        let names: Vec<&str> = tools["tools"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|t| t["name"].as_str()).collect())
            .unwrap_or_default();
        let skill = commscraft_core::skills::get_skill("commscraft");
        assert!(skill.is_some());
        if let Some(s) = skill {
            for name in names {
                assert!(
                    s.body.contains(name),
                    "SKILL.md missing tool reference '{name}'"
                );
            }
        }

        let tmp = std::env::temp_dir().join(format!("commscraft-skills-{}", std::process::id()));
        let first = commscraft_core::skills::export_skills_to(&tmp, false);
        assert!(first.is_ok());
        let second = commscraft_core::skills::export_skills_to(&tmp, false);
        assert!(second.is_err());
        let forced = commscraft_core::skills::export_skills_to(&tmp, true);
        assert!(forced.is_ok());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
