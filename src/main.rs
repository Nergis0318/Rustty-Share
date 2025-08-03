mod server {
    pub mod cli;
    pub mod command;
    pub mod dumbpipe;
    pub mod server;
    pub mod websocket;
}

mod client {
    pub mod cli;
    pub mod client;
    pub mod dumbpipe;
    pub mod terminal;
}

use clap::{Parser, Subcommand};
use tracing_subscriber::{prelude::__tracing_subscriber_SubscriberExt, util::SubscriberInitExt};

/// RuTTY - Rust TTY Server and Client
#[derive(Parser, Debug)]
#[command(author, version, about = "RuTTY - Rust TTY Server and Client", long_about = None)]
pub struct Config {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Command (only for server mode)
    #[arg(default_value = "bash", help = "Command to run (server mode)")]
    pub server_command: String,

    /// Arguments (only for server mode)
    #[arg(help = "Arguments for the command (server mode)")]
    pub args: Vec<String>,

    /// Allow writing to the command (only for server mode)
    #[arg(short = 'w', long, help = "Allow writing to the command (server mode)")]
    pub allow_write: bool,

    /// Enable dumbpipe tunneling (only for server mode)
    #[arg(short, long, help = "Enable dumbpipe tunneling (server mode)")]
    pub dumbpipe: bool,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Connect to a RuTTY server as a client
    Connect {
        #[command(flatten)]
        config: client::cli::Config,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,iroh=error,quinn=error,tokio=error".into()),
        )
        .with(tracing_subscriber::fmt::layer().with_target(false))
        .init();

    let args = Config::parse();

    match args.command {
        Some(Commands::Connect { config }) => {
            // Client mode
            match config.dumbpipe.clone() {
                Some(ticket) => {
                    let local_addr = config.local_addr.clone();
                    client::dumbpipe::connect_via_dumbpipe(&ticket, &local_addr, config).await?;
                }
                None => {
                    client::client::connect(config).await?;
                }
            }
        }
        None => {
            // Server mode (default)
            let server_config = server::cli::Config {
                command: args.server_command,
                args: args.args,
                allow_write: args.allow_write,
                dumbpipe: args.dumbpipe,
            };
            server::server::start(server_config).await;
        }
    }

    Ok(())
}
