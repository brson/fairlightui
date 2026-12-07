#![allow(unused)]

use rmx::prelude::*;

use rmx::clap::{self, Parser as _};
use rmx::std::path::{Path, PathBuf};

mod docs;

fn main() -> AnyResult<()> {
    rmx::extras::init_crate_name(env!("CARGO_CRATE_NAME"));

    let cli = Cli::parse();
    cli.run()?;

    Ok(())
}

#[derive(clap::Parser)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
    #[command(flatten)]
    args: Args,
}

#[derive(clap::Subcommand)]
enum Command {
    Run(RunCommand),
    /// Build the website from `mandocs/` and `botdocs/`.
    Docs(DocsCommand),
}

#[derive(clap::Args)]
struct Args {
    #[arg(default_value = "config.toml")]
    config_path: PathBuf,
}

#[derive(clap::Args)]
struct RunCommand {
}

#[derive(clap::Args)]
struct DocsCommand {
    /// Build for deployment, with analytics.
    #[arg(long)]
    production: bool,
    /// Where to write the site, which is cleared first. Defaults to `docs`.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Where `just web` put the web module. Defaults to `target/web`.
    #[arg(long)]
    web: Option<PathBuf>,
    /// A directory deployed at the site's root beside the docs.
    ///
    /// Links into it are checked against its files, which are not copied.
    #[arg(long)]
    deployed_with: Vec<PathBuf>,
}

impl Cli {
    fn run(&self) -> AnyResult<()> {
        match &self.cmd {
            Command::Run(cmd) => cmd.run(&self.args),
            Command::Docs(cmd) => cmd.run(),
        }
    }
}

impl RunCommand {
    fn run(&self, _args: &Args) -> AnyResult<()> {
        info!("hello world");

        Ok(())
    }
}

impl DocsCommand {
    fn run(&self) -> AnyResult<()> {
        let root = docs::repo_root()?;
        let out = self.out.clone().unwrap_or_else(|| root.join("docs"));
        let web = self.web.clone().unwrap_or_else(|| root.join("target/web"));
        let deployed_with: Vec<&Path> = self.deployed_with.iter().map(PathBuf::as_path).collect();
        docs::build(&root, &out, &web, self.production, &deployed_with)?;
        println!("site built in {}", out.display());
        Ok(())
    }
}
