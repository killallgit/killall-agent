use clap::{Parser, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Run a read-only coding agent in the current directory"
)]
pub struct Args {
    /// Prompt to send to the model
    #[arg(short, long, default_value = "Say hello in one short sentence.")]
    pub prompt: String,

    /// Model to use, in <provider>/<model> form
    #[arg(
        short,
        long,
        value_enum,
        default_value = "strata/qwen3.8",
        value_name = "PROVIDER/MODEL"
    )]
    pub model: ModelSelection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ModelSelection {
    #[value(name = "strata/qwen3.8")]
    StrataQwen38,
}

impl ModelSelection {
    pub fn id(self) -> &'static str {
        match self {
            Self::StrataQwen38 => "qwen3.8",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{Parser, error::ErrorKind};

    #[test]
    fn defaults_to_sample_prompt_and_strata_qwen() {
        let args = Args::try_parse_from(["killall-agent"]).unwrap();

        assert_eq!(args.prompt, "Say hello in one short sentence.");
        assert_eq!(args.model, ModelSelection::StrataQwen38);
        assert_eq!(args.model.id(), "qwen3.8");
    }

    #[test]
    fn accepts_short_options() {
        let args = Args::try_parse_from([
            "killall-agent",
            "-p",
            "Explain Rust",
            "-m",
            "strata/qwen3.8",
        ])
        .unwrap();

        assert_eq!(args.prompt, "Explain Rust");
        assert_eq!(args.model, ModelSelection::StrataQwen38);
    }

    #[test]
    fn accepts_long_options() {
        let args = Args::try_parse_from([
            "killall-agent",
            "--prompt",
            "Explain Rust",
            "--model",
            "strata/qwen3.8",
        ])
        .unwrap();

        assert_eq!(args.prompt, "Explain Rust");
        assert_eq!(args.model, ModelSelection::StrataQwen38);
    }

    #[test]
    fn rejects_unsupported_model_selections() {
        for model in [
            "qwen3.8",
            "strata/",
            "/qwen3.8",
            "other/qwen3.8",
            "strata/other",
            "strata/qwen3.8/extra",
        ] {
            let error = Args::try_parse_from(["killall-agent", "--model", model]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidValue, "{model}");
        }
    }

    #[test]
    fn requires_a_prompt_value_after_the_option() {
        let error = Args::try_parse_from(["killall-agent", "--prompt"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidValue);
    }

    #[test]
    fn rejects_positional_prompts() {
        let error = Args::try_parse_from(["killall-agent", "hello"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
    }

    #[test]
    fn provides_help() {
        let error = Args::try_parse_from(["killall-agent", "--help"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::DisplayHelp);
    }

    #[test]
    fn provides_version() {
        let error = Args::try_parse_from(["killall-agent", "--version"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::DisplayVersion);
    }
}
