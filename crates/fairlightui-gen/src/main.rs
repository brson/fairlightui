//! Write generated `.fui` documents: one to stdout, or many to a directory.

use rmx::prelude::*;

use rmx::clap::{self, Parser as _};
use std::path::PathBuf;

#[derive(clap::Parser)]
#[command(about = "Generate .fui documents for benchmarking and testing")]
struct Cli {
    /// The seed of the first document.
    #[arg(long, default_value_t = 0)]
    seed: u64,
    /// About how many elements each document has.
    #[arg(long, default_value_t = 40)]
    nodes: usize,
    /// How deep the containers nest, at most.
    #[arg(long, default_value_t = 5)]
    depth: usize,
    /// How often a document has a value made wrong on purpose, from 0 to 1.
    #[arg(long, default_value_t = 0.0)]
    wild: f64,
    /// Whether a mistake may be one only a frame finds.
    #[arg(long)]
    frame: bool,
    /// How many documents, seeded one after another.
    #[arg(long, default_value_t = 1)]
    count: u64,
    /// The directory to write `gen-SEED.fui` into, instead of stdout.
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() -> AnyResult<()> {
    let cli = Cli::parse();
    let config = fairlightui_gen::Config { nodes: cli.nodes, depth: cli.depth, wild: cli.wild, frame: cli.frame };
    let seeds = cli.seed..cli.seed + cli.count;
    match &cli.out {
        None => {
            for seed in seeds {
                print!("{}", fairlightui_gen::generate(seed, &config));
            }
        }
        Some(dir) => {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
            for seed in seeds {
                let path = dir.join(format!("gen-{seed}.fui"));
                std::fs::write(&path, fairlightui_gen::generate(seed, &config))
                    .with_context(|| format!("writing {}", path.display()))?;
            }
        }
    }
    Ok(())
}
