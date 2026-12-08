use serde::{Deserialize, Serialize};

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
