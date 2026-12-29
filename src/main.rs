mod app;
mod cli;
mod error;
mod initializr;
mod project;
mod tui;

use std::io::{self, IsTerminal};

use anyhow::{Context, bail};
use clap::Parser;

use crate::cli::Cli;
use crate::initializr::InitializrClient;

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!("spring-init is interactive and needs a terminal; see `spring-init --help`");
    }

    let output = std::path::absolute(&cli.output)
        .with_context(|| format!("Invalid output directory: {}", cli.output.display()))?;
    let client = InitializrClient::official()?;
    let runtime = tokio::runtime::Runtime::new().context("Could not start the async runtime")?;

    // `try_init` also installs a panic hook that restores the terminal.
    let created = ratatui::try_init()
        .context("Could not prepare the terminal")
        .and_then(|mut terminal| {
            app::run(
                &mut terminal,
                runtime.handle(),
                client,
                output.to_string_lossy().into_owned(),
            )
        });
    ratatui::restore();

    if let Some(path) = created? {
        println!("Project created at {}", path.display());
    }
    Ok(())
}
