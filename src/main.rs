mod cli;

use anyhow::{Context, Result, bail};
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
    // Returning on Ctrl-C, instead of being killed, deletes the fetched skill checkouts.
    let response = tokio::select! {
        response = agent.prompt(args.prompt) => response.context("Agent run failed")?,
        _ = tokio::signal::ctrl_c() => bail!("Interrupted"),
    };

    println!("{response}");
    Ok(())
}
