use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::error::{CommsError, CommsResult};

/// Extract unique `{{var_name}}` placeholders from a template body in deterministic sorted order.
pub fn extract_vars(body: &str) -> Vec<String> {
    let mut vars = BTreeSet::new();
    let mut rest = body;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let key = after[..end].trim();
        if !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        {
            vars.insert(key.to_string());
        }
        rest = &after[end + 2..];
    }
    vars.into_iter().collect()
}

/// Render a template body by substituting `{{var}}` placeholders from `vars`.
/// If `strict` is true, missing variables return `CommsError::InvalidInput`.
pub fn render_template(
    body: &str,
    vars: &Map<String, Value>,
    strict: bool,
) -> CommsResult<(String, Vec<String>)> {
    let required = extract_vars(body);
    let mut missing = Vec::new();
    let mut out = body.to_string();

    for key in &required {
        if let Some(val) = vars.get(key) {
            let replacement = match val {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            // Replace both exact `{{key}}` and spaced `{{ key }}`.
            out = out.replace(&format!("{{{{{key}}}}}"), &replacement);
            out = out.replace(&format!("{{{{ {key} }}}}"), &replacement);
        } else {
            missing.push(key.clone());
        }
    }

    if strict && !missing.is_empty() {
        return Err(CommsError::InvalidInput(format!(
            "missing required template variable(s): {}",
            missing.join(", ")
        )));
    }
    Ok((out, missing))
}
