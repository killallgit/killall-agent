use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use clap::Parser;
use killall_agent::{
    definition::{self, Definition},
    models::ModelSelection,
};

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Run a read-only coding agent in the current directory"
)]
pub struct Args {
    /// YAML agent definition to load
    #[arg(long, value_name = "PATH")]
    pub agent: PathBuf,

    /// Prompt to send to the model
    #[arg(short, long, default_value = "Say hello in one short sentence.")]
    pub prompt: String,

    /// Override the agent definition's model
    #[arg(short, long, value_name = "PROVIDER/MODEL")]
    pub model: Option<ModelSelection>,

    /// Override the agent's name
    #[arg(long)]
    pub name: Option<String>,

    /// Replace tool selection (read, list, search, or ALL); empty means ALL
    #[arg(long, value_name = "TOOL", num_args = 0.., value_delimiter = ',')]
    pub tools: Option<Vec<String>>,

    /// Replace skill sources; an empty --skills clears the YAML list
    #[arg(long, value_name = "SOURCE", num_args = 0..)]
    pub skills: Option<Vec<String>>,

    /// Override the instruction file, relative to the current directory
    #[arg(long, value_name = "PATH")]
    pub agentfile: Option<PathBuf>,
}

impl Args {
    pub fn load_definition(&self, workspace: &Path) -> Result<Definition> {
        let mut definition = definition::load(&workspace.join(&self.agent))?;
        if let Some(name) = &self.name {
            ensure!(!name.trim().is_empty(), "Agent name must not be empty");
            definition.name.clone_from(name);
        }
        if let Some(model) = &self.model {
            definition.model = model.clone();
        }
        if let Some(tools) = &self.tools {
            definition.tools.clone_from(tools);
        }
        if let Some(sources) = &self.skills {
            definition.skills = sources
                .iter()
                .map(|source| match source.strip_prefix("file://") {
                    Some(path) if !path.trim().is_empty() => {
                        format!("file://{}", workspace.join(path).display())
                    }
                    _ => source.clone(),
                })
                .collect();
        }
        if let Some(path) = &self.agentfile {
            definition.agentfile = Some(workspace.join(path));
        }
        Ok(definition)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    #[test]
    fn requires_an_agent_definition() {
        let error = Args::try_parse_from(["killall-agent"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn leaves_model_selection_to_the_definition_by_default() {
        let args =
            Args::try_parse_from(["killall-agent", "--agent", "configs/basic-agent.yaml"]).unwrap();
        assert_eq!(args.agent, PathBuf::from("configs/basic-agent.yaml"));
        assert_eq!(args.prompt, "Say hello in one short sentence.");
        assert_eq!(args.model, None);
    }

    #[test]
    fn accepts_long_and_short_overrides() {
        for (prompt, model) in [("--prompt", "--model"), ("-p", "-m")] {
            let args = Args::try_parse_from([
                "killall-agent",
                "--agent",
                "agent.yaml",
                prompt,
                "Explain Rust",
                model,
                "custom/org/model",
            ])
            .unwrap();
            assert_eq!(args.prompt, "Explain Rust");
            assert_eq!(args.model.unwrap(), "custom/org/model".parse().unwrap());
        }
    }

    #[test]
    fn cli_resources_replace_yaml_values_and_use_the_workspace_for_relative_paths() {
        let directory = tempfile::tempdir().unwrap();
        let definitions = directory.path().join("definitions");
        std::fs::create_dir(&definitions).unwrap();
        let path = definitions.join("agent.yaml");
        std::fs::write(&path, "name: yaml\nmodel: yaml/model\ntools: [search]\nskills: [file://old]\nagentfile: old.md\n").unwrap();
        let args = Args::try_parse_from([
            "killall-agent",
            "--agent",
            path.to_str().unwrap(),
            "--name",
            "cli",
            "--model",
            "cli/model",
            "--tools",
            "Read,List",
            "--skills",
            "file://guide",
            "github://owner/repo",
            "--agentfile",
            "new.md",
        ])
        .unwrap();

        let definition = args.load_definition(directory.path()).unwrap();

        assert_eq!(definition.name, "cli");
        assert_eq!(definition.model, "cli/model".parse().unwrap());
        assert_eq!(definition.tools, ["Read", "List"]);
        assert_eq!(
            definition.skills,
            [
                format!("file://{}", directory.path().join("guide").display()),
                "github://owner/repo".into()
            ]
        );
        assert_eq!(definition.agentfile, Some(directory.path().join("new.md")));
    }

    #[test]
    fn an_empty_skills_override_clears_yaml_skills() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("agent.yaml");
        std::fs::write(
            &path,
            "name: yaml\nmodel: yaml/model\nskills: [file://old]\n",
        )
        .unwrap();
        let args = Args::try_parse_from([
            "killall-agent",
            "--agent",
            path.to_str().unwrap(),
            "--skills",
        ])
        .unwrap();

        assert!(
            args.load_definition(directory.path())
                .unwrap()
                .skills
                .is_empty()
        );
    }

    #[test]
    fn rejects_a_blank_name_override() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("agent.yaml");
        std::fs::write(&path, "name: yaml\nmodel: yaml/model\n").unwrap();
        let args = Args::try_parse_from([
            "killall-agent",
            "--agent",
            path.to_str().unwrap(),
            "--name",
            " ",
        ])
        .unwrap();

        assert!(args.load_definition(directory.path()).is_err());
    }

    #[test]
    fn rejects_malformed_model_selections() {
        for model in ["qwen3.8", "strata/", "/qwen3.8"] {
            let error =
                Args::try_parse_from(["killall-agent", "--agent", "agent.yaml", "--model", model])
                    .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ValueValidation, "{model}");
        }
    }

    #[test]
    fn requires_a_prompt_value_after_the_option() {
        let error = Args::try_parse_from(["killall-agent", "--agent", "agent.yaml", "--prompt"])
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidValue);
    }

    #[test]
    fn rejects_positional_prompts() {
        let error =
            Args::try_parse_from(["killall-agent", "--agent", "agent.yaml", "hello"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
    }

    #[test]
    fn provides_help_without_an_agent() {
        let error = Args::try_parse_from(["killall-agent", "--help"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::DisplayHelp);
    }

    #[test]
    fn provides_version_without_an_agent() {
        let error = Args::try_parse_from(["killall-agent", "--version"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::DisplayVersion);
    }
}
