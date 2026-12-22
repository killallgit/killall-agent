use std::{fs, path::Path};

use anyhow::{Context, Result};
use rig_agent::tool::server::ToolServerHandle;

use crate::{
    definition::Definition,
    skill_tool::SkillTool,
    skills::{self, Skills},
    tools,
};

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
    if let Some(prompt) = &definition.system_prompt {
        instructions.push_str("\n\n");
        instructions.push_str(prompt);
    }
    if let Some(path) = &definition.agentfile {
        let contents = fs::read_to_string(path)
            .with_context(|| format!("Could not read agent instructions {}", path.display()))?;
        instructions.push_str("\n\n# Agent instructions\n\n");
        instructions.push_str(&contents);
    }
    let skills = skills::load(&definition.skills, base)?;
    if !skills.entries.is_empty() {
        instructions.push_str(&skill_list(&skills));
        tools.add_tool(SkillTool { skills });
    }
    Ok(Resources {
        tools,
        instructions,
    })
}

fn skill_list(skills: &Skills) -> String {
    let mut list = String::from(
        "\n\n# Skills\n\nWhen a task matches a skill's description, load the skill with the `skill` tool and follow it before doing anything else. Its `path` is relative to the skill, not the workspace.\n",
    );
    for skill in &skills.entries {
        list.push_str(&format!("\n- {}: {}", skill.name, skill.description));
    }
    list
}
