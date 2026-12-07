use std::io::Write;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};

use chrono::Utc;
use commscraft_core::llm::{
    build_chat_preprompt, chat_complete, chat_tool_definitions, is_read_only_call, ChatMessage,
    LlmProvider, LlmSettings, PrepromptBreakdown, ToolCallRequest,
};
use commscraft_core::CommsEngine;
use serde_json::{json, Value};

use crate::skins::{card_frame, Palette};

pub struct ChatReply {
    pub content: String,
    pub tool_calls: Vec<ToolCallRequest>,
    pub error: Option<String>,
}

pub struct ChatDock {
    pub open: bool,
    pub maximized: bool,
    pub tools_enabled: bool,
    pub show_prompt_modal: bool,
    pub settings: LlmSettings,
    pub user_extra_prompt: String,
    pub draft: String,
    pub messages: Vec<ChatMessage>,
    pub pending_confirm: Option<ToolCallRequest>,
    pub last_error: Option<String>,
    pub busy: bool,
    pub last_preprompt: Option<PrepromptBreakdown>,
    tx: mpsc::Sender<ChatReply>,
    rx: mpsc::Receiver<ChatReply>,
}

impl ChatDock {
    pub fn new(base_url: String, model: String) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            open: false,
            maximized: false,
            tools_enabled: true,
            show_prompt_modal: false,
            settings: LlmSettings::local_ollama(base_url, model),
            user_extra_prompt: String::new(),
            draft: String::new(),
            messages: Vec::new(),
            pending_confirm: None,
            last_error: None,
            busy: false,
            last_preprompt: None,
            tx,
            rx,
        }
    }

    pub fn poll(&mut self, engine: &Arc<CommsEngine>, runtime: &Arc<tokio::runtime::Runtime>) {
        while let Ok(reply) = self.rx.try_recv() {
            self.busy = false;
            if let Some(err) = reply.error {
                self.last_error = Some(err);
                continue;
            }
            self.last_error = None;
            if !reply.content.is_empty() {
                let msg = ChatMessage {
                    role: "assistant".to_string(),
                    content: reply.content,
                    tool_call_id: None,
                };
                append_transcript_line(&msg);
                self.messages.push(msg);
            }
            if let Some(tc) = reply.tool_calls.into_iter().next() {
                if is_read_only_call(&tc.name, &tc.arguments) {
                    let res = execute_chat_tool(engine, runtime, &tc);
                    let tool_msg = ChatMessage {
                        role: "tool".to_string(),
                        content: format!(
                            "[read-only tool {}]\n{}",
                            tc.name,
                            serde_json::to_string_pretty(&res).unwrap_or_default()
                        ),
                        tool_call_id: Some(tc.id),
                    };
                    append_transcript_line(&tool_msg);
                    self.messages.push(tool_msg);
                } else {
                    self.pending_confirm = Some(tc);
                }
            }
        }
    }

    pub fn send_user_message(
        &mut self,
        engine: &Arc<CommsEngine>,
        runtime: &Arc<tokio::runtime::Runtime>,
        live_status_json: &str,
        selection_json: &str,
    ) {
        let text = self.draft.trim().to_string();
        if text.is_empty() || self.busy {
            return;
        }
        self.draft.clear();
        let user_msg = ChatMessage {
            role: "user".to_string(),
            content: text,
            tool_call_id: None,
        };
        append_transcript_line(&user_msg);
        self.messages.push(user_msg);

        let preprompt = build_chat_preprompt(
            live_status_json,
            selection_json,
            &self.user_extra_prompt,
            32_000,
        );
        let sys_text = preprompt.full_text.clone();
        self.last_preprompt = Some(preprompt);
        self.busy = true;
        self.last_error = None;

        let settings = self.settings.clone();
        let history = self.messages.clone();
        let tools = if self.tools_enabled {
            Some(chat_tool_definitions())
        } else {
            None
        };
        let tx = self.tx.clone();
        let _ = engine;
        runtime.spawn(async move {
            match chat_complete(&settings, &sys_text, &history, tools.as_deref()).await {
                Ok(resp) => {
                    let _ = tx.send(ChatReply {
                        content: resp.content,
                        tool_calls: resp.tool_calls,
                        error: None,
                    });
                }
                Err(err) => {
                    let _ = tx.send(ChatReply {
                        content: String::new(),
                        tool_calls: Vec::new(),
                        error: Some(err.to_string()),
                    });
                }
            }
        });
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        pal: Palette,
        engine: &Arc<CommsEngine>,
        runtime: &Arc<tokio::runtime::Runtime>,
        live_status_json: &str,
        selection_json: &str,
    ) {
        if !self.open {
            return;
        }
        let half = ui.ctx().content_rect().width() * 0.55;
        let width = if self.maximized {
            half.clamp(460.0, 920.0)
        } else {
            370.0
        };

        egui::Panel::right("commscraft_chat_dock")
            .resizable(true)
            .default_size(width)
            .min_size(300.0)
            .max_size(960.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.rail)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("CommsCraft Chat [Ctrl+J]").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("X").clicked() {
                            self.open = false;
                        }
                        if ui
                            .small_button(if self.maximized { "Restore" } else { "Max" })
                            .clicked()
                        {
                            self.maximized = !self.maximized;
                        }
                        if ui.small_button("Clear").clicked() {
                            self.messages.clear();
                            self.pending_confirm = None;
                            self.last_error = None;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} | {}",
                            self.settings.provider.label(),
                            self.settings.model
                        ))
                        .size(12.0)
                        .color(pal.muted),
                    );
                    ui.checkbox(&mut self.tools_enabled, "Tools");
                    if ui.small_button("View Prompt").clicked() {
                        self.last_preprompt = Some(build_chat_preprompt(
                            live_status_json,
                            selection_json,
                            &self.user_extra_prompt,
                            32_000,
                        ));
                        self.show_prompt_modal = true;
                    }
                });

                if !self.settings.provider.is_local(&self.settings.base_url) {
                    card_frame(ui, pal, Some(pal.warn), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "Cloud provider active: chat sends app context to {}",
                                self.settings.base_url
                            ))
                            .size(12.0)
                            .color(pal.warn),
                        );
                    });
                }

                if let Some(pre) = &self.last_preprompt {
                    ui.label(
                        egui::RichText::new(format!(
                            "Context est: ~{} / 16384 tokens{}",
                            pre.estimated_tokens,
                            if pre.truncated { " (truncated)" } else { "" }
                        ))
                        .size(11.5)
                        .color(pal.muted),
                    );
                }

                ui.separator();

                // Transcript
                let avail_h = (ui.available_height() - 120.0).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("chat_transcript_scroll")
                    .max_height(avail_h)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.messages.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "Ask about adapters, inbox, DevCraft status, or Craft-Biz. \
                                     Read-only tools run directly; writes require Allow once.",
                                )
                                .color(pal.muted),
                            );
                        }
                        for msg in &self.messages {
                            let stripe = match msg.role.as_str() {
                                "user" => pal.accent,
                                "tool" => pal.ok,
                                _ => pal.border,
                            };
                            card_frame(ui, pal, Some(stripe), |ui| {
                                ui.label(
                                    egui::RichText::new(msg.role.to_ascii_uppercase())
                                        .size(11.0)
                                        .strong()
                                        .color(pal.muted),
                                );
                                ui.label(&msg.content);
                            });
                            ui.add_space(4.0);
                        }
                        if self.busy {
                            ui.label(egui::RichText::new("Thinking...").color(pal.accent));
                        }
                    });

                // Confirm Card for mutating tool calls
                if let Some(tc) = self.pending_confirm.clone() {
                    ui.add_space(4.0);
                    card_frame(ui, pal, Some(pal.warn), |ui| {
                        ui.label(
                            egui::RichText::new(format!("Confirm write tool: {}", tc.name))
                                .strong()
                                .color(pal.warn),
                        );
                        ui.monospace(
                            serde_json::to_string_pretty(&tc.arguments).unwrap_or_default(),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("Allow once").clicked() {
                                let res = execute_chat_tool(engine, runtime, &tc);
                                let msg = ChatMessage {
                                    role: "tool".to_string(),
                                    content: format!(
                                        "[confirmed {}]\n{}",
                                        tc.name,
                                        serde_json::to_string_pretty(&res).unwrap_or_default()
                                    ),
                                    tool_call_id: Some(tc.id),
                                };
                                append_transcript_line(&msg);
                                self.messages.push(msg);
                                self.pending_confirm = None;
                            }
                            if ui.button("Deny").clicked() {
                                self.messages.push(ChatMessage {
                                    role: "assistant".to_string(),
                                    content: format!("Denied tool '{}'. Nothing changed.", tc.name),
                                    tool_call_id: None,
                                });
                                self.pending_confirm = None;
                            }
                        });
                    });
                }

                if let Some(err) = &self.last_error {
                    ui.label(egui::RichText::new(format!("Error: {err}")).color(pal.err));
                }

                ui.separator();
                ui.horizontal(|ui| {
                    let lbl = ui.label("Prompt:");
                    let resp = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.draft)
                                .hint_text("Ask local LLM or run a tool..."),
                        )
                        .labelled_by(lbl.id);
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button("Send").clicked() || enter) && !self.busy {
                        self.send_user_message(engine, runtime, live_status_json, selection_json);
                    }
                });
            });

        if self.show_prompt_modal {
            let mut open = true;
            egui::Window::new("Chat Preprompt Inspector")
                .open(&mut open)
                .default_size(egui::vec2(560.0, 420.0))
                .show(ui.ctx(), |ui| {
                    if let Some(pre) = &self.last_preprompt {
                        ui.label(format!(
                            "Estimated total: ~{} tokens (truncated: {})",
                            pre.estimated_tokens, pre.truncated
                        ));
                        for (name, tok) in &pre.parts {
                            ui.label(format!("  - {name}: ~{tok} tokens"));
                        }
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("preprompt_text_scroll")
                            .show(ui, |ui| {
                                ui.monospace(&pre.full_text);
                            });
                    }
                });
            if !open {
                self.show_prompt_modal = false;
            }
        }
    }

    pub fn set_provider(&mut self, provider: LlmProvider) {
        self.settings.provider = provider;
        if provider == LlmProvider::Ollama {
            self.settings.base_url = "http://127.0.0.1:11434/v1".to_string();
        } else if provider == LlmProvider::LmStudio {
            self.settings.base_url = "http://127.0.0.1:1234/v1".to_string();
        }
    }
}

fn execute_chat_tool(
    engine: &Arc<CommsEngine>,
    runtime: &Arc<tokio::runtime::Runtime>,
    tc: &ToolCallRequest,
) -> Value {
    let op = tc
        .arguments
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("status");
    match tc.name.as_str() {
        "commscraft_ops" | "commscraft.ops" => {
            runtime.block_on(engine.dispatch_ops(op, &tc.arguments))
        }
        "commscraft_discord" | "commscraft.discord" => {
            runtime.block_on(engine.dispatch_discord(op, &tc.arguments))
        }
        "commscraft_skill_read" => {
            let name = tc
                .arguments
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("");
            if name.is_empty() {
                json!({
                    "success": true,
                    "skills": commscraft_core::skills::BUNDLED_SKILLS
                        .iter()
                        .map(|s| s.name)
                        .collect::<Vec<_>>()
                })
            } else {
                match commscraft_core::skills::get_skill(name) {
                    Some(s) => json!({ "success": true, "name": s.name, "body": s.body }),
                    None => json!({ "success": false, "error": format!("unknown skill '{name}'") }),
                }
            }
        }
        other => json!({ "success": false, "error": format!("unknown tool '{other}'") }),
    }
}

fn append_transcript_line(msg: &ChatMessage) {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return;
    };
    if local.trim().is_empty() {
        return;
    }
    let dir = PathBuf::from(local).join("commscraft").join("chat");
    let _ = std::fs::create_dir_all(&dir);
    let stamp = Utc::now().format("%Y-%m-%d").to_string();
    let path = dir.join(format!("{stamp}.jsonl"));
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        if let Ok(line) = serde_json::to_string(msg) {
            let _ = writeln!(file, "{line}");
        }
    }
}
