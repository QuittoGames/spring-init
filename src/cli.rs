//! Command-line arguments.

use std::path::PathBuf;

use clap::Parser;

/// Create Spring Boot projects from the terminal, powered by https://start.spring.io
///
/// Opens an interactive wizard. The project is created in a new directory named after
/// the artifact ID; existing directories are never overwritten.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    /// Directory where the project directory will be created
    #[arg(short, long, value_name = "DIR", default_value = ".")]
    pub output: PathBuf,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn arguments_are_well_defined() {
        Cli::command().debug_assert();
        assert_eq!(Cli::parse_from(["spring-init"]).output, PathBuf::from("."));
        let cli = Cli::parse_from(["spring-init", "-o", "work"]);
        assert_eq!(cli.output, PathBuf::from("work"));
    }
}
