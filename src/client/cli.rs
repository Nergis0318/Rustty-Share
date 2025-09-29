use clap::Parser;
use url::Url;

/// RuTTY CLI Client - Connect to RuTTY servers
#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Config {
    /// Dumbpipe tunnel ticket issued by the server
    #[arg(value_name = "TICKET")]
    pub dumbpipe: String,

    /// Local interface to bind when using dumbpipe (random port auto-assigned)
    #[arg(long, default_value = "127.0.0.1")]
    pub local_addr: String,

    /// Terminal rows (auto-detect if not set)
    #[arg(long)]
    pub rows: Option<u16>,

    /// Terminal columns (auto-detect if not set)
    #[arg(long)]
    pub cols: Option<u16>,
}

impl Config {
    pub fn get_websocket_url(&self) -> Result<Url, url::ParseError> {
        let url_str = format!("ws://{}/ws", self.local_addr);
        Url::parse(&url_str)
    }
}
