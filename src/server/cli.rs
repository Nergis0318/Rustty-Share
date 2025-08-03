use clap::Parser;

/// RuTTY - Rust TTY Server
#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Config {
    /// Command
    #[arg(default_value = "bash")]
    pub command: String,

    /// Arguments
    pub args: Vec<String>,

    /// Allow writing to the command
    #[arg(short = 'w', long)]
    pub allow_write: bool,

    /// Enable dumbpipe tunneling (creates a shareable tunnel URL)
    #[arg(short, long)]
    pub dumbpipe: bool,
}
