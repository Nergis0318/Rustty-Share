use crate::client::{cli::Config, client};
use dumbpipe::NodeTicket;
use iroh::{Endpoint, SecretKey};
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tracing::{debug, error, info, warn};

/// Connect directly via dumbpipe tunnel and start terminal session
pub async fn connect_via_dumbpipe(
    ticket: &str,
    local_addr: &str,
    config: Config,
) -> Result<(), Box<dyn std::error::Error>> {
    info!("Connecting via dumbpipe tunnel");
    info!("Ticket: {}", ticket);
    info!("Local address: {}", local_addr);

    // Parse the ticket
    let ticket: NodeTicket = ticket.parse()?;
    info!("Parsed ticket for node: {}", ticket.node_addr().node_id);

    // Parse local address
    let local_addr: SocketAddr = local_addr.parse()?;

    // Create endpoint
    let secret_key = SecretKey::generate(&mut rand::thread_rng());
    let endpoint = iroh::Endpoint::builder()
        .secret_key(secret_key)
        .alpns(vec![dumbpipe::ALPN.to_vec()])
        .bind()
        .await?;

    // Create a TCP listener on the local address
    let listener = TcpListener::bind(local_addr).await?;
    info!("Local TCP server listening on: {}", local_addr);

    // Start the proxy server in the background
    let endpoint_clone = endpoint.clone();
    let ticket_clone = ticket.clone();
    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((tcp_stream, client_addr)) => {
                    debug!("Accepted connection from: {}", client_addr);
                    let endpoint = endpoint_clone.clone();
                    let ticket = ticket_clone.clone();

                    tokio::spawn(async move {
                        if let Err(e) = handle_tcp_connection(tcp_stream, endpoint, ticket).await {
                            warn!("Error handling TCP connection from {}: {}", client_addr, e);
                        }
                    });
                }
                Err(e) => {
                    error!("Failed to accept TCP connection: {}", e);
                    break;
                }
            }
        }
    });

    // Give the server a moment to start
    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

    // Now connect directly to the local proxy
    info!("Starting terminal session through dumbpipe tunnel");
    let mut tunnel_config = config.clone();
    tunnel_config.address = "127.0.0.1".parse().unwrap();
    tunnel_config.port = Some(local_addr.port());
    tunnel_config.url = None; // Clear any existing URL to use address/port
    tunnel_config.secure = false; // Local connection doesn't need SSL

    client::connect(tunnel_config).await?;

    Ok(())
}

async fn handle_tcp_connection(
    tcp_stream: tokio::net::TcpStream,
    endpoint: Endpoint,
    ticket: NodeTicket,
) -> Result<(), Box<dyn std::error::Error>> {
    debug!("Establishing tunnel connection");

    // Connect to the remote node
    let connection = endpoint
        .connect(ticket.node_addr().clone(), dumbpipe::ALPN)
        .await?;
    debug!("Connected to remote node");

    // Open a bidirectional stream
    let (mut send_stream, recv_stream) = connection.open_bi().await?;
    debug!("Opened bidirectional stream");

    // Send handshake
    send_stream.write_all(&dumbpipe::HANDSHAKE).await?;
    send_stream.flush().await?;
    debug!("Sent handshake");

    // Forward data bidirectionally
    let (tcp_read, tcp_write) = tcp_stream.into_split();
    forward_bidi(tcp_read, tcp_write, recv_stream, send_stream).await?;

    Ok(())
}

/// Bidirectionally forward data between TCP and QUIC streams
async fn forward_bidi(
    mut tcp_read: tokio::net::tcp::OwnedReadHalf,
    mut tcp_write: tokio::net::tcp::OwnedWriteHalf,
    mut quic_read: iroh::endpoint::RecvStream,
    mut quic_write: iroh::endpoint::SendStream,
) -> Result<(), Box<dyn std::error::Error>> {
    use tokio_util::sync::CancellationToken;

    let token = CancellationToken::new();
    let token1 = token.clone();
    let token2 = token.clone();

    // TCP to QUIC
    let tcp_to_quic = {
        let token = token1.clone();
        tokio::spawn(async move {
            let mut buf = [0; 8192];
            loop {
                tokio::select! {
                    result = tcp_read.read(&mut buf) => {
                        match result {
                            Ok(0) => {
                                debug!("TCP read EOF");
                                break;
                            }
                            Ok(n) => {
                                debug!("Read {} bytes from TCP, forwarding to QUIC", n);
                                if let Err(e) = quic_write.write_all(&buf[..n]).await {
                                    warn!("Failed to write to QUIC: {}", e);
                                    break;
                                }
                            }
                            Err(e) => {
                                warn!("TCP read error: {}", e);
                                break;
                            }
                        }
                    }
                    _ = token.cancelled() => {
                        debug!("TCP to QUIC task cancelled");
                        break;
                    }
                }
            }
            let _ = quic_write.finish();
            token.cancel();
        })
    };

    // QUIC to TCP
    let quic_to_tcp = {
        let token = token2.clone();
        tokio::spawn(async move {
            let buf = vec![0; 8192];
            loop {
                tokio::select! {
                    result = quic_read.read_chunk(buf.len(), true) => {
                        match result {
                            Ok(Some(chunk)) => {
                                debug!("Read {} bytes from QUIC, forwarding to TCP", chunk.bytes.len());
                                if let Err(e) = tcp_write.write_all(&chunk.bytes).await {
                                    warn!("Failed to write to TCP: {}", e);
                                    break;
                                }
                            }
                            Ok(None) => {
                                debug!("QUIC read EOF");
                                break;
                            }
                            Err(e) => {
                                warn!("QUIC read error: {}", e);
                                break;
                            }
                        }
                    }
                    _ = token.cancelled() => {
                        debug!("QUIC to TCP task cancelled");
                        break;
                    }
                }
            }
            let _ = tcp_write.shutdown().await;
            token.cancel();
        })
    };

    // Wait for either task to complete
    tokio::select! {
        _ = tcp_to_quic => {
            debug!("TCP to QUIC task completed");
        },
        _ = quic_to_tcp => {
            debug!("QUIC to TCP task completed");
        },
    }

    debug!("Connection forwarding finished");
    Ok(())
}
