use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::models::ModelSelection;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    pub model: ModelSelection,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
    pub system_prompt: Option<String>,
    pub agentfile: Option<PathBuf>,
}

pub fn load(path: &Path) -> Result<Definition> {
    let contents = fs::read_to_string(path)
        .with_context(|| format!("Could not read agent definition {}", path.display()))?;
    let mut definition =
        parse(&contents).with_context(|| format!("Invalid agent definition {}", path.display()))?;
    definition.agentfile = definition
        .agentfile
        .map(|file| path.parent().unwrap_or_else(|| Path::new(".")).join(file));
    Ok(definition)
}

fn parse(contents: &str) -> Result<Definition> {
    let definition: Definition = yaml_serde::from_str(contents)?;
    ensure!(
        !definition.name.trim().is_empty(),
        "Agent name must not be empty"
    );
    Ok(definition)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_example_without_resolving_resources() {
        let definition = parse(include_str!("../configs/example-def.yaml")).unwrap();

        assert_eq!(definition.name, "lenny");
        assert_eq!(definition.model.provider(), "openai");
        assert_eq!(definition.model.id(), "sol");
        assert_eq!(definition.tools, ["ALL"]);
        assert_eq!(
            definition.skills,
            ["github://owner/repo", "file://path/to/dir"]
        );
        assert_eq!(definition.agentfile, Some("path/to/agents.md".into()));
    }

    #[test]
    fn defaults_optional_resources_to_empty() {
        let definition = parse("name: minimal\nmodel: strata/qwen3.8\n").unwrap();

        assert!(definition.tools.is_empty());
        assert!(definition.skills.is_empty());
        assert!(definition.agentfile.is_none());
    }

    #[test]
    fn rejects_missing_required_fields() {
        for contents in ["name: lenny", "model: strata/qwen3.8"] {
            let error = parse(contents).unwrap_err();
            assert!(error.downcast_ref::<yaml_serde::Error>().is_some());
        }
    }

    #[test]
    fn parses_the_default_definition() {
        let definition = parse(include_str!("../configs/basic-agent.yaml")).unwrap();
        assert_eq!(definition.model.provider(), "strata");
        assert_eq!(definition.model.id(), "qwen3.8-flash-next-q2_0");
    }

    #[test]
    fn rejects_malformed_models() {
        let error = parse("name: test\nmodel: missing-separator").unwrap_err();
        assert!(error.downcast_ref::<yaml_serde::Error>().is_some());
    }

    #[test]
    fn rejects_an_empty_name() {
        assert_eq!(
            parse("name: ' '\nmodel: strata/qwen3.8")
                .unwrap_err()
                .to_string(),
            "Agent name must not be empty"
        );
    }

    #[test]
    fn rejects_unknown_fields() {
        let error = parse("name: lenny\nmodel: strata/qwen3.8\nmodle: typo").unwrap_err();
        assert!(error.downcast_ref::<yaml_serde::Error>().is_some());
    }

    #[test]
    fn resolves_agentfile_relative_to_the_definition() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("agent.yaml");
        std::fs::write(&path, include_str!("../configs/example-def.yaml")).unwrap();

        let definition = load(&path).unwrap();

        assert_eq!(
            definition.agentfile,
            Some(directory.path().join("path/to/agents.md"))
        );
    }

    #[test]
    fn reports_missing_definition_as_an_io_error() {
        let directory = tempfile::tempdir().unwrap();
        let error = load(&directory.path().join("missing.yaml")).unwrap_err();

        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
    }
}
