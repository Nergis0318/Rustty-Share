use rand::Rng;
use std::net::SocketAddr;

use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::accept_async;

use crate::server::{cli::Config, dumbpipe, websocket};

pub(crate) async fn start(config: Config) {
    let port = rand::thread_rng().gen_range(49152..=65535);
    let addr = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
        port,
    );
    let listener = TcpListener::bind(&addr).await.unwrap();

    tracing::info!("WebSocket server listening on: ws://{}", addr);
    tracing::info!(
        "Will run command \"{} {}\" for connected clients",
        config.command,
        config.args.join(" "),
    );

    // Start dumbpipe tunnel and websocket server concurrently with proper signal handling
    if config.dumbpipe {
        tracing::info!("🔗 Dumbpipe tunnel enabled - check logs above for connection instructions");

        tokio::select! {
            result = handle_websocket_server(listener, config.clone()) => {
                if let Err(e) = result {
                    tracing::error!("WebSocket server error: {}", e);
                }
            }
            result = dumbpipe::start_tunnel(addr) => {
                if let Err(e) = result {
                    tracing::error!("Dumbpipe tunnel error: {}", e);
                }
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("Received Ctrl+C, shutting down...");
            }
        }
    } else {
        // Run just the websocket server with signal handling
        tokio::select! {
            result = handle_websocket_server(listener, config) => {
                if let Err(e) = result {
                    tracing::error!("WebSocket server error: {}", e);
                }
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("Received Ctrl+C, shutting down...");
            }
        }
    }
}

async fn handle_websocket_server(
    listener: TcpListener,
    config: Config,
) -> Result<(), Box<dyn std::error::Error>> {
    while let Ok((stream, addr)) = listener.accept().await {
        let config = config.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_connection(stream, addr, config).await {
                tracing::error!("Error handling connection from {}: {}", addr, e);
            }
        });
    }
    Ok(())
}

async fn handle_connection(
    stream: TcpStream,
    addr: SocketAddr,
    config: Config,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws_stream = accept_async(stream).await?;
    tracing::info!("WebSocket connection established with {}", addr);

    websocket::handle_websocket(ws_stream, addr, config).await;
    Ok(())
}
