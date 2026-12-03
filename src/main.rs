mod cli;
mod strata;

use anyhow::{Context, Result};
use clap::Parser;
use killall_agent::tools;
use rig_agent::AgentBuilder;
use rig_core::providers::openai::OpenAIConfig;

#[tokio::main]
async fn main() -> Result<()> {
    let args = cli::Args::parse();
    let workspace = std::env::current_dir().context("Cannot determine workspace directory")?;
    let tools = tools::load(&workspace)?;
    let strata = strata::load()?;
    let model = strata
        .models
        .iter()
        .find(|model| model.id == args.model.id())
        .with_context(|| format!("Model {} is not configured for Strata", args.model.id()))?;
    let client = OpenAIConfig::new(strata::resolve_api_key(&strata.api_key)?)
        .with_base_url(strata.base_url)
        .client();
    let agent = AgentBuilder::new(client.chat(&model.id))
        .tool_server_handle(tools)
        .default_max_turns(10)
        .preamble("You are a coding assistant with read-only tools. Relative tool paths resolve from the workspace directory. Use the tools when needed to inspect files; do not claim to have changed files.")
        .build();
    let response = agent
        .prompt(args.prompt)
        .await
        .context("Strata agent run failed")?;

    println!("{response}");
    Ok(())
}
