use std::path::PathBuf;

use clap::Parser;
use killall_agent::models::ModelSelection;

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
            Args::try_parse_from(["killall-agent", "--agent", "sandbox/default.yaml"]).unwrap();
        assert_eq!(args.agent, PathBuf::from("sandbox/default.yaml"));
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
