use serde::{Deserialize, Serialize};

use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, AutomationRule};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleMatch {
    pub rule_id: String,
    pub rule_name: String,
    pub action: String,
    pub trigger_kind: String,
    pub pattern: String,
}

/// Deterministic, zero-regex-DoS evaluator matching stored `AutomationRule` records
/// against an incoming event (`trigger_kind`: `"keyword"`, `"prefix"`, `"exact"`, or `"reaction"`).
pub fn evaluate_rules(
    rules: &[AutomationRule],
    adapter: AdapterKind,
    trigger_kind: &str,
    input: &str,
) -> Vec<RuleMatch> {
    let trig = trigger_kind.trim().to_ascii_lowercase();
    let needle_in = input.trim().to_ascii_lowercase();
    let mut matches = Vec::new();

    for r in rules {
        if !r.enabled || r.adapter != adapter {
            continue;
        }
        let r_trig = r.trigger_kind.trim().to_ascii_lowercase();
        let pat = r.pattern.trim().to_ascii_lowercase();
        if pat.is_empty() {
            continue;
        }
        let matched = match (trig.as_str(), r_trig.as_str()) {
            ("reaction", "reaction") => needle_in == pat,
            ("message", "keyword") => needle_in.contains(&pat),
            ("message", "prefix") => needle_in.starts_with(&pat),
            ("message", "exact") => needle_in == pat,
            (a, b) if a == b => needle_in.contains(&pat),
            _ => false,
        };
        if matched {
            matches.push(RuleMatch {
                rule_id: r.id.clone(),
                rule_name: r.name.clone(),
                action: r.action.clone(),
                trigger_kind: r.trigger_kind.clone(),
                pattern: r.pattern.clone(),
            });
        }
    }
    matches
}

/// What a matched rule does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleAction {
    /// Post to the notify bus. `notify_ci` uses topic `ci`; plain `notify` uses `rules`.
    Notify { topic: String },
    /// Run a built-in reaction workflow, named by its ASCII emoji alias.
    Reaction(&'static str),
}

pub fn parse_action(raw: &str) -> CommsResult<RuleAction> {
    let action = raw.trim().to_ascii_lowercase();
    match action.as_str() {
        "memops_distill" => Ok(RuleAction::Reaction("brain")),
        "devcraft_todo" => Ok(RuleAction::Reaction("pushpin")),
        "bookmark" => Ok(RuleAction::Reaction("bookmark")),
        "notify" => Ok(RuleAction::Notify {
            topic: "rules".to_string(),
        }),
        other => match other.strip_prefix("notify_").filter(|t| !t.is_empty()) {
            Some(topic) => Ok(RuleAction::Notify {
                topic: topic.to_string(),
            }),
            None => Err(CommsError::InvalidInput(format!(
                "unknown rule action '{raw}' (use notify, notify_<topic>, memops_distill, devcraft_todo or bookmark)"
            ))),
        },
    }
}

/// Reject rules that could never fire or never do anything.
pub fn validate_rule(trigger_kind: &str, action: &str) -> CommsResult<()> {
    let trigger = trigger_kind.trim().to_ascii_lowercase();
    if !["message", "keyword", "prefix", "exact", "reaction"].contains(&trigger.as_str()) {
        return Err(CommsError::InvalidInput(format!(
            "unknown rule trigger '{trigger_kind}' (use keyword, prefix, exact or reaction)"
        )));
    }
    parse_action(action).map(|_| ())
}

/// Discord and Telegram send Unicode emoji, Slack sends names; rules are written with names.
pub fn reaction_alias(emoji: &str) -> Option<&'static str> {
    match emoji.trim() {
        "\u{2705}" => Some("white_check_mark"),
        "\u{274C}" => Some("x"),
        "\u{1F9E0}" => Some("brain"),
        "\u{1F4CC}" => Some("pushpin"),
        "\u{1F516}" => Some("bookmark"),
        "\u{1F440}" => Some("eyes"),
        "\u{1F525}" => Some("fire"),
        "\u{1F44D}" => Some("thumbsup"),
        _ => None,
    }
}
