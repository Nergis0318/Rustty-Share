use clap::Parser;
use rand::Rng;
use std::{net::IpAddr, ops::RangeInclusive};
use url::Url;

/// RuTTY CLI Client - Connect to RuTTY servers
#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Config {
    /// Server WebSocket URL
    #[arg(short, long)]
    pub url: Option<String>,

    /// Server address (if URL not provided)
    #[arg(short, long, default_value = "127.0.0.1")]
    pub address: IpAddr,

    /// Server port (random if not specified and URL not provided)
    #[arg(short, long, value_parser = port_in_range)]
    pub port: Option<u16>,

    /// Use secure WebSocket connection (wss://)
    #[arg(short, long)]
    pub secure: bool,

    /// Terminal rows (auto-detect if not set)
    #[arg(long)]
    pub rows: Option<u16>,

    /// Terminal columns (auto-detect if not set)
    #[arg(long)]
    pub cols: Option<u16>,

    /// Connect via dumbpipe tunnel using a node ticket
    #[arg(short, long)]
    pub dumbpipe: Option<String>,

    /// Local address to bind when using dumbpipe (default: 127.0.0.1:8080)
    #[arg(long, default_value = "127.0.0.1:8080")]
    pub local_addr: String,
}

impl Config {
    /// Get the server port, generating a random one if not specified
    pub fn get_port(&self) -> u16 {
        self.port.unwrap_or_else(|| {
            let mut rng = rand::thread_rng();
            rng.gen_range(49152..=65535) // Use dynamic/private port range
        })
    }

    pub fn get_websocket_url(&self) -> Result<Url, url::ParseError> {
        if let Some(ref url) = self.url {
            return Url::parse(url);
        }

        let protocol = if self.secure { "wss" } else { "ws" };
        let port = self.get_port();
        let url_str = format!("{}://{}:{}/ws", protocol, self.address, port);
        Url::parse(&url_str)
    }
}

const PORT_RANGE: RangeInclusive<usize> = 1..=65535;

fn port_in_range(s: &str) -> Result<u16, String> {
    let port: usize = s
        .parse()
        .map_err(|_| format!("`{s}` isn't a port number"))?;
    if PORT_RANGE.contains(&port) {
        Ok(port as u16)
    } else {
        Err(format!(
            "port not in range {}-{}",
            PORT_RANGE.start(),
            PORT_RANGE.end()
        ))
    }
}
