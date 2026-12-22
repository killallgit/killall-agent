mod cli;

use anyhow::{Context, Result, bail};
use clap::Parser;
use killall_agent::{config, models, runtime};
use rig_agent::AgentBuilder;
use tokio::signal::unix::{SignalKind, signal};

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
    let response = tokio::select! {
        response = agent.prompt(args.prompt) => response.context("Agent run failed")?,
        result = interruption() => {
            result?;
            bail!("Interrupted")
        }
    };

    println!("{response}");
    Ok(())
}

/// Returning on these signals, instead of being killed, deletes the fetched skill checkouts.
async fn interruption() -> Result<()> {
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    tokio::select! {
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
        _ = hangup.recv() => {}
    }
    Ok(())
}
