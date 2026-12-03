use std::str::FromStr;

use anyhow::{Context, Result, bail, ensure};
use rig_core::{
    DynModel,
    operation::Completion,
    providers::{anthropic::AnthropicConfig, openai::OpenAIConfig},
};
use serde::Deserialize;

use crate::config::{self, Config, ProviderConfig};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct ModelSelection {
    provider: String,
    model: String,
}

impl ModelSelection {
    pub fn provider(&self) -> &str {
        &self.provider
    }

    pub fn id(&self) -> &str {
        &self.model
    }
}

impl FromStr for ModelSelection {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        let (provider, model) = value
            .split_once('/')
            .context("Model must be in <provider>/<model> form")?;
        ensure!(
            !provider.trim().is_empty() && !model.trim().is_empty(),
            "Model must include both provider and model"
        );
        Ok(Self {
            provider: provider.to_owned(),
            model: model.to_owned(),
        })
    }
}

impl TryFrom<String> for ModelSelection {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

pub fn load(config: &Config, selection: ModelSelection) -> Result<DynModel<Completion>> {
    let provider = config
        .providers
        .get(selection.provider())
        .with_context(|| format!("Provider {} is not configured", selection.provider()))?;
    let provider: ProviderConfig = serde_json::from_value(provider.clone()).with_context(|| {
        format!(
            "Invalid configuration for provider {}",
            selection.provider()
        )
    })?;
    let model = provider
        .models
        .iter()
        .find(|model| model.id == selection.id())
        .with_context(|| {
            format!(
                "Model {} is not configured for provider {}",
                selection.id(),
                selection.provider()
            )
        })?;
    match provider.api.as_str() {
        "openai-completions" | "openai-responses" => {
            let client = OpenAIConfig::new(config::resolve_api_key(&provider.api_key)?)
                .with_base_url(&provider.base_url)
                .client();
            if provider.api == "openai-responses" {
                Ok(client.responses(&model.id).into())
            } else {
                Ok(client.chat(&model.id).into())
            }
        }
        "anthropic-messages" => {
            let client = AnthropicConfig::new(config::resolve_api_key(&provider.api_key)?)
                .with_base_url(&provider.base_url)
                .client();
            let mut completion = client.completion(&model.id);
            completion.wire.default_max_tokens =
                model.max_tokens.or(completion.wire.default_max_tokens);
            ensure!(
                completion
                    .wire
                    .default_max_tokens
                    .is_some_and(|limit| limit > 0),
                "Model {} for provider {} requires a positive maxTokens for anthropic-messages",
                model.id,
                selection.provider()
            );
            Ok(completion.into())
        }
        api => bail!(
            "Unsupported API {api} for provider {}; supported APIs: openai-completions, openai-responses, anthropic-messages",
            selection.provider()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        serde_json::from_value(serde_json::json!({
            "providers": {
                "custom": {
                    "baseUrl": "https://strata.example/v1",
                    "api": "openai-completions",
                    "apiKey": "test-key",
                    "models": [{"id": "org/model"}]
                }
            }
        }))
        .unwrap()
    }

    #[test]
    fn splits_selection_at_the_first_slash() {
        let selection: ModelSelection = "custom/org/model".parse().unwrap();
        assert_eq!(selection.provider(), "custom");
        assert_eq!(selection.id(), "org/model");
    }

    #[test]
    fn rejects_missing_provider_or_model() {
        for value in ["qwen3.8", "strata/", "/qwen3.8", " / "] {
            assert!(value.parse::<ModelSelection>().is_err(), "{value}");
        }
    }

    #[test]
    fn builds_a_model_from_the_provider_key_without_contacting_it() {
        assert!(load(&config(), "custom/org/model".parse().unwrap()).is_ok());
    }

    #[test]
    fn ignores_incomplete_unselected_providers() {
        let config: Config = serde_json::from_value(serde_json::json!({
            "providers": {
                "custom": {
                    "baseUrl": "https://strata.example/v1",
                    "api": "openai-completions",
                    "apiKey": "test-key",
                    "models": [{"id": "org/model"}]
                },
                "anthropic": {"baseUrl": "https://proxy.example"}
            }
        }))
        .unwrap();

        assert!(load(&config, "custom/org/model".parse().unwrap()).is_ok());
    }

    #[test]
    fn rejects_an_incomplete_selected_provider_with_context() {
        let mut config = config();
        config.providers.insert(
            "partial".into(),
            serde_json::json!({
                "baseUrl": "https://proxy.example"
            }),
        );

        let error = load(&config, "partial/model".parse().unwrap())
            .err()
            .unwrap();

        assert_eq!(
            error.to_string(),
            "Invalid configuration for provider partial"
        );
        assert!(error.downcast_ref::<serde_json::Error>().is_some());
    }

    #[test]
    fn rejects_a_missing_provider() {
        let error = load(&config(), "missing/model".parse().unwrap())
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "Provider missing is not configured");
    }

    #[test]
    fn rejects_a_missing_model() {
        let error = load(&config(), "custom/missing".parse().unwrap())
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "Model missing is not configured for provider custom"
        );
    }

    #[test]
    fn rejects_an_unsupported_provider_api() {
        let mut config = config();
        config.providers.get_mut("custom").unwrap()["api"] = "other-api".into();
        let error = load(&config, "custom/org/model".parse().unwrap())
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "Unsupported API other-api for provider custom; supported APIs: openai-completions, openai-responses, anthropic-messages"
        );
    }

    #[test]
    fn rejects_an_anthropic_model_without_an_output_limit() {
        let mut config = config();
        config.providers.get_mut("custom").unwrap()["api"] = "anthropic-messages".into();
        let error = load(&config, "custom/org/model".parse().unwrap())
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "Model org/model for provider custom requires a positive maxTokens for anthropic-messages"
        );
    }

    #[test]
    fn rejects_an_anthropic_model_with_a_zero_output_limit() {
        let mut config = config();
        let provider = config.providers.get_mut("custom").unwrap();
        provider["api"] = "anthropic-messages".into();
        provider["models"][0]["maxTokens"] = 0.into();
        let error = load(&config, "custom/org/model".parse().unwrap())
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "Model org/model for provider custom requires a positive maxTokens for anthropic-messages"
        );
    }

    #[test]
    fn resolves_credentials_when_building_the_model() {
        let mut config = config();
        config.providers.get_mut("custom").unwrap()["apiKey"] = "!exit 7".into();
        let error = load(&config, "custom/org/model".parse().unwrap())
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "API key command failed (exit status: 7)");
    }
}
