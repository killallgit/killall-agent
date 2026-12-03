use anyhow::{Context, Result};
use clap::ValueEnum;
use rig_core::{DynModel, operation::Completion, providers::openai::OpenAIConfig};

use crate::config::{self, Config};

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

pub fn load(config: &Config, selection: ModelSelection) -> Result<DynModel<Completion>> {
    match selection {
        ModelSelection::StrataQwen38 => {
            let strata = &config.strata;
            let model = strata
                .models
                .iter()
                .find(|model| model.id == selection.id())
                .with_context(|| {
                    format!("Model {} is not configured for Strata", selection.id())
                })?;
            let client = OpenAIConfig::new(config::resolve_api_key(&strata.api_key)?)
                .with_base_url(&strata.base_url)
                .client();
            Ok(client.chat(&model.id).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(models: &str, api_key: &str) -> Config {
        serde_json::from_value(serde_json::json!({
            "strata": {
                "baseUrl": "https://strata.example/v1",
                "api": "openai-completions",
                "apiKey": api_key,
                "models": [{"id": models}]
            }
        }))
        .unwrap()
    }

    #[test]
    fn builds_the_selected_model_without_contacting_the_provider() {
        let config = config("qwen3.8", "test-key");
        assert!(load(&config, ModelSelection::StrataQwen38).is_ok());
    }

    #[test]
    fn rejects_a_model_missing_from_configuration() {
        let config = config("other-model", "test-key");
        let error = load(&config, ModelSelection::StrataQwen38).err().unwrap();
        assert_eq!(
            error.to_string(),
            "Model qwen3.8 is not configured for Strata"
        );
    }

    #[test]
    fn resolves_credentials_when_building_the_model() {
        let config = config("qwen3.8", "!exit 7");
        let error = load(&config, ModelSelection::StrataQwen38).err().unwrap();
        assert_eq!(
            error.to_string(),
            "Strata API key command failed (exit status: 7)"
        );
    }
}
