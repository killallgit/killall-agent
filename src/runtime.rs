use std::{fs, path::Path};

use anyhow::{Context, Result};
use rig_agent::tool::server::ToolServerHandle;

use crate::{definition::Definition, skills, tools};

pub struct Resources {
    pub tools: ToolServerHandle,
    pub instructions: String,
}

pub fn load(definition: &Definition, base: &Path, workspace: &Path) -> Result<Resources> {
    let tools = tools::select(workspace, &definition.tools)?;
    let mut instructions = format!(
        "You are {}, a coding assistant with read-only tools. Relative tool paths resolve from the workspace directory. Use only the tools available to you; do not claim to have changed files.",
        definition.name
    );
    if let Some(path) = &definition.agentfile {
        let contents = fs::read_to_string(path)
            .with_context(|| format!("Could not read agent instructions {}", path.display()))?;
        instructions.push_str("\n\n# Agent instructions\n\n");
        instructions.push_str(&contents);
    }
    for skill in skills::load(&definition.skills, base)? {
        instructions.push_str(&format!("\n\n# Skill: {}\n\n", skill.name));
        instructions.push_str(&skill.instructions);
    }
    Ok(Resources {
        tools,
        instructions,
    })
}
