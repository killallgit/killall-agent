mod cli;

use anyhow::{Context, Result};
use clap::Parser;
use killall_agent::{config, definition, models, tools};
use rig_agent::AgentBuilder;

#[tokio::main]
async fn main() -> Result<()> {
    let args = cli::Args::parse();
    let definition = definition::load(&args.agent)?;
    let workspace = std::env::current_dir().context("Cannot determine workspace directory")?;
    let tools = tools::load(&workspace)?;
    let config = config::load()?;
    let model = models::load(&config, args.model.unwrap_or(definition.model))?;
    let agent = AgentBuilder::new(model)
        .tool_server_handle(tools)
        .default_max_turns(10)
        .preamble("You are a coding assistant with read-only tools. Relative tool paths resolve from the workspace directory. Use the tools when needed to inspect files; do not claim to have changed files.")
        .build();
    let response = agent
        .prompt(args.prompt)
        .await
        .context("Agent run failed")?;

    println!("{response}");
    Ok(())
}
