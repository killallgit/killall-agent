use std::{env, fs, path::PathBuf, process::Command};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

#[derive(Deserialize)]
struct PiConfig {
    providers: Config,
}

#[derive(Deserialize)]
pub struct Config {
    pub strata: ProviderConfig,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub base_url: String,
    pub api_key: String,
    pub models: Vec<Model>,
    api: String,
}

#[derive(Deserialize)]
pub struct Model {
    pub id: String,
}

pub fn load() -> Result<Config> {
    let home = env::var_os("HOME").context("HOME is not set")?;
    let path = PathBuf::from(home).join(".pi/agent/models.json");
    let contents =
        fs::read_to_string(&path).with_context(|| format!("Could not read {}", path.display()))?;
    parse_config(&contents)
}

fn parse_config(contents: &str) -> Result<Config> {
    let config: PiConfig =
        serde_json::from_str(contents).context("Invalid Pi Strata configuration")?;
    ensure!(
        config.providers.strata.api == "openai-completions",
        "Strata must use openai-completions"
    );
    Ok(config.providers)
}

pub(crate) fn resolve_api_key(value: &str) -> Result<String> {
    let key = if let Some(command) = value.strip_prefix('!') {
        let output = Command::new("sh")
            .args(["-c", command])
            .output()
            .context("Could not run Strata API key command")?;
        ensure!(
            output.status.success(),
            "Strata API key command failed ({})",
            output.status
        );
        String::from_utf8(output.stdout).context("Strata API key is not UTF-8")?
    } else {
        value.to_owned()
    };
    let key = key.trim().to_owned();
    ensure!(!key.is_empty(), "Strata API key is empty");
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

        assert_eq!(config.strata.base_url, "https://strata.example/v1");
        assert_eq!(config.strata.api_key, "!printf test-key");
        assert_eq!(config.strata.models[0].id, "test-model");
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
        assert_eq!(
            error.to_string(),
            "Strata API key command failed (exit status: 7)"
        );
    }
}
