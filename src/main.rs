mod cli;

use anyhow::{Context, Result};
use clap::Parser;
use killall_agent::{config, models, runtime};
use rig_agent::AgentBuilder;

#[tokio::main]
async fn main() -> Result<()> {
    let args = cli::Args::parse();
    let workspace = std::env::current_dir().context("Cannot determine workspace directory")?;
    let definition = args.load_definition(&workspace)?;
    let path = workspace.join(&args.agent);
    let resources = runtime::load(&definition, path.parent().unwrap_or(&workspace), &workspace)?;
    let config = config::load()?;
    let model = models::load(&config, definition.model)?;
    let agent = AgentBuilder::new(model)
        .tool_server_handle(resources.tools)
        .default_max_turns(10)
        .preamble(resources.instructions)
        .build();
    let response = agent
        .prompt(args.prompt)
        .await
        .context("Agent run failed")?;

    println!("{response}");
    Ok(())
}
