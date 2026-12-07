use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{CommsError, CommsResult};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct BundledSkill {
    pub name: &'static str,
    pub uri: &'static str,
    pub description: &'static str,
    pub body: &'static str,
}

pub const BUNDLED_SKILLS: &[BundledSkill] = &[BundledSkill {
    name: "commscraft",
    uri: "skill://commscraft",
    description: "Operate commscraft unified non-email comms MCP server, Fleet Notify Bus, DevCraft bridge, and Memops distiller.",
    body: include_str!("../../../skills/commscraft/SKILL.md"),
}];

pub fn get_skill(name_or_uri: &str) -> Option<&'static BundledSkill> {
    let key = name_or_uri
        .trim()
        .strip_prefix("skill://")
        .unwrap_or(name_or_uri.trim());
    BUNDLED_SKILLS
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(key))
}

pub fn export_skills_to(dest_root: &Path, force: bool) -> CommsResult<Vec<PathBuf>> {
    std::fs::create_dir_all(dest_root)?;
    let mut written = Vec::new();
    for skill in BUNDLED_SKILLS {
        let dir = dest_root.join(skill.name);
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("SKILL.md");
        if file.exists() && !force {
            return Err(CommsError::InvalidInput(format!(
                "refusing to overwrite existing '{}' without --force",
                file.display()
            )));
        }
        std::fs::write(&file, skill.body)?;
        written.push(file);
    }
    Ok(written)
}
