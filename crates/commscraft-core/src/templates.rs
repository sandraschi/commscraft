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
    // Single pass over the body: every placeholder extract_vars() would report is either
    // substituted or reported missing, and substituted values are never re-scanned, so a
    // value containing `{{other}}` cannot inject further variables.
    let mut missing = BTreeSet::new();
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let key = after[..end].trim();
        let is_var = !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
        match (is_var, vars.get(key)) {
            (true, Some(val)) => match val {
                Value::String(s) => out.push_str(s),
                Value::Null => {}
                other => out.push_str(&other.to_string()),
            },
            (true, None) => {
                missing.insert(key.to_string());
                out.push_str(&rest[start..start + 2 + end + 2]);
            }
            (false, _) => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    let missing: Vec<String> = missing.into_iter().collect();

    if strict && !missing.is_empty() {
        return Err(CommsError::InvalidInput(format!(
            "missing required template variable(s): {}",
            missing.join(", ")
        )));
    }
    Ok((out, missing))
}
