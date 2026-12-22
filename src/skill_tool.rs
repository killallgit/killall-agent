use rig_core::{
    completion::ToolAnnotations,
    tool::{Tool, ToolContext, ToolExecutionError, args_schema},
};
use rig_tools::workspace::Root;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::skills::{Skill, Skills};

/// Above any reasonable instruction file, and small enough not to flood the model's context.
const MAX_BYTES: usize = 128 * 1024;

/// Owns the skills so that fetched files last as long as the model can ask for them.
pub struct SkillTool {
    pub skills: Skills,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillArgs {
    /// The skill's name, as listed in the system prompt.
    pub name: String,
    /// A file the skill refers to, relative to the skill's directory; default its SKILL.md.
    pub path: Option<String>,
}

impl SkillTool {
    fn find(&self, name: &str) -> Result<&Skill, ToolExecutionError> {
        let skills = &self.skills.entries;
        skills
            .iter()
            .find(|skill| skill.name == name)
            .ok_or_else(|| {
                let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
                ToolExecutionError::not_found(format!(
                    "No skill named {name}. Available skills: {}",
                    names.join(", ")
                ))
            })
    }
}

impl Tool for SkillTool {
    const NAME: &'static str = "skill";
    type Args = SkillArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "Load a skill's instructions by name before starting a task its description matches. \
         Pass `path` to read another file the skill refers to; only this tool can reach a \
         skill's files."
            .into()
    }

    fn parameters(&self) -> serde_json::Value {
        args_schema::<SkillArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_read_only(true)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: SkillArgs,
    ) -> Result<String, ToolExecutionError> {
        let skill = self.find(&args.name)?;
        let root = Root {
            base: Some(skill.directory.clone()),
            confine: true,
            ..Root::default()
        };
        let file = match args.path {
            Some(path) => root.place(&path)?,
            None => skill.directory.join("SKILL.md"),
        };
        let text = root.workspace.read_text(&file)?;
        if text.len() > MAX_BYTES {
            return Err(ToolExecutionError::invalid_args(format!(
                "This file is {} KB; the skill tool reads files up to {} KB",
                text.len() / 1024,
                MAX_BYTES / 1024
            )));
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rig_core::tool::ToolErrorKind;
    use serde_json::{Value, json};
    use tempfile::TempDir;

    use super::*;
    use crate::skills;

    fn guide() -> (TempDir, SkillTool) {
        let base = tempfile::tempdir().unwrap();
        let directory = base.path().join("guide");
        fs::create_dir_all(directory.join("references")).unwrap();
        fs::write(
            directory.join("SKILL.md"),
            "---\nname: guide\ndescription: Guides\n---\nRead references/detail.md.\n",
        )
        .unwrap();
        fs::write(directory.join("references/detail.md"), "First\nSecond\n").unwrap();
        fs::write(base.path().join("private.md"), "Private\n").unwrap();
        let skills = skills::load(&["file://guide".into()], base.path()).unwrap();
        (base, SkillTool { skills })
    }

    async fn call(tool: &SkillTool, args: Value) -> Result<String, ToolExecutionError> {
        let args = serde_json::from_value(args).unwrap();
        tool.call(&mut ToolContext::default(), args).await
    }

    #[tokio::test]
    async fn loads_the_skill_instructions_by_default() {
        let (_base, tool) = guide();
        let output = call(&tool, json!({"name": "guide"})).await.unwrap();
        assert!(output.contains("Read references/detail.md."));
    }

    #[tokio::test]
    async fn reads_a_file_relative_to_the_skill() {
        let (_base, tool) = guide();
        let output = call(
            &tool,
            json!({"name": "guide", "path": "references/detail.md"}),
        )
        .await
        .unwrap();
        assert_eq!(output, "First\nSecond\n");
    }

    #[tokio::test]
    async fn returns_long_paragraphs_whole() {
        let (base, tool) = guide();
        let paragraph = "word ".repeat(2_000);
        fs::write(base.path().join("guide/long.md"), &paragraph).unwrap();
        let output = call(&tool, json!({"name": "guide", "path": "long.md"}))
            .await
            .unwrap();
        assert_eq!(output, paragraph);
    }

    #[tokio::test]
    async fn refuses_files_too_large_for_the_conversation() {
        let (base, tool) = guide();
        let data = "x".repeat(MAX_BYTES + 1);
        fs::write(base.path().join("guide/data.json"), data).unwrap();
        let error = call(&tool, json!({"name": "guide", "path": "data.json"}))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ToolErrorKind::InvalidArgs);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_linked_skill_file_keeps_the_boundary_at_the_skill_directory() {
        let (base, _) = guide();
        let linked = base.path().join("linked");
        fs::create_dir(&linked).unwrap();
        fs::write(linked.join("detail.md"), "Beside the link").unwrap();
        fs::write(base.path().join("guide/secret.md"), "Secret").unwrap();
        std::os::unix::fs::symlink("../guide/SKILL.md", linked.join("SKILL.md")).unwrap();
        let skills = skills::load(&["file://linked".into()], base.path()).unwrap();
        let tool = SkillTool { skills };

        let instructions = call(&tool, json!({"name": "guide"})).await.unwrap();
        assert!(instructions.contains("Read references/detail.md."));
        let detail = call(&tool, json!({"name": "guide", "path": "detail.md"}))
            .await
            .unwrap();
        assert_eq!(detail, "Beside the link");
        assert!(
            call(&tool, json!({"name": "guide", "path": "secret.md"}))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn refuses_files_outside_the_skill() {
        let (base, tool) = guide();
        let absolute = base.path().join("private.md");
        for path in ["../private.md", absolute.to_str().unwrap()] {
            let error = call(&tool, json!({"name": "guide", "path": path}))
                .await
                .unwrap_err();
            assert_eq!(error.kind(), ToolErrorKind::PermissionDenied, "{path}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn refuses_symlinks_that_leave_the_skill() {
        let (base, tool) = guide();
        std::os::unix::fs::symlink(
            base.path().join("private.md"),
            base.path().join("guide/link.md"),
        )
        .unwrap();
        let error = call(&tool, json!({"name": "guide", "path": "link.md"}))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ToolErrorKind::PermissionDenied);
    }

    #[tokio::test]
    async fn an_unknown_name_is_answered_with_the_available_skills() {
        let (_base, tool) = guide();
        let error = call(&tool, json!({"name": "missing"})).await.unwrap_err();
        assert_eq!(error.kind(), ToolErrorKind::NotFound);
        assert!(error.to_string().contains("guide"));
    }
}
