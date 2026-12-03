use std::{collections::BTreeMap, env, fs, path::PathBuf, process::Command};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Config {
    pub providers: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub base_url: String,
    pub api_key: String,
    pub models: Vec<Model>,
    pub api: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub max_tokens: Option<u64>,
}

pub fn load() -> Result<Config> {
    let home = env::var_os("HOME").context("HOME is not set")?;
    let path = PathBuf::from(home).join(".pi/agent/models.json");
    let contents =
        fs::read_to_string(&path).with_context(|| format!("Could not read {}", path.display()))?;
    parse_config(&contents)
}

fn parse_config(contents: &str) -> Result<Config> {
    serde_json::from_str(contents).context("Invalid Pi provider configuration")
}

pub(crate) fn resolve_api_key(value: &str) -> Result<String> {
    let key = if let Some(command) = value.strip_prefix('!') {
        let output = Command::new("sh")
            .args(["-c", command])
            .output()
            .context("Could not run API key command")?;
        ensure!(
            output.status.success(),
            "API key command failed ({})",
            output.status
        );
        String::from_utf8(output.stdout).context("API key is not UTF-8")?
    } else {
        value.to_owned()
    };
    let key = key.trim().to_owned();
    ensure!(!key.is_empty(), "API key is empty");
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_strata_connection_from_pi_config() {
        let config = parse_config(
            r#"{"providers":{"strata":{
                "baseUrl":"https://strata.example/v1",
                "api":"openai-completions",
                "apiKey":"!printf test-key",
                "models":[{"id":"test-model","maxTokens":8192}]
            }}}"#,
        )
        .unwrap();

        let provider: ProviderConfig =
            serde_json::from_value(config.providers["strata"].clone()).unwrap();
        assert_eq!(provider.base_url, "https://strata.example/v1");
        assert_eq!(provider.api_key, "!printf test-key");
        assert_eq!(provider.models[0].id, "test-model");
        assert_eq!(provider.models[0].max_tokens, Some(8192));
    }

    #[test]
    fn resolves_pi_credential_command() {
        assert_eq!(
            resolve_api_key("!printf 'test-key\\n'").unwrap(),
            "test-key"
        );
    }

    #[test]
    fn rejects_failed_credential_command() {
        let error = resolve_api_key("!exit 7").unwrap_err();
        assert_eq!(error.to_string(), "API key command failed (exit status: 7)");
    }
}
