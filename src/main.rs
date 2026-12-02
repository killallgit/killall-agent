mod cli;
mod strata;

use anyhow::{Context, Result};
use clap::Parser;
use rig_core::{completion::CompletionRequest, providers::openai::OpenAIConfig};

#[tokio::main]
async fn main() -> Result<()> {
    let args = cli::Args::parse();
    let strata = strata::load()?;
    let model = strata
        .models
        .iter()
        .find(|model| model.id == args.model.id())
        .with_context(|| format!("Model {} is not configured for Strata", args.model.id()))?;
    let client = OpenAIConfig::new(strata::resolve_api_key(&strata.api_key)?)
        .with_base_url(strata.base_url)
        .client();
    let response = client
        .chat(&model.id)
        .call(CompletionRequest::new(args.prompt))
        .await
        .context("Strata prompt failed")?;

    println!("{}", response.text());
    Ok(())
}
