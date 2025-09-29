use crate::client::{cli::Config, client};
use dumbpipe::NodeTicket;
use iroh::{Endpoint, SecretKey};
use rand::Rng;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tracing::{debug, error, info, warn};

/// Connect directly via dumbpipe tunnel and start terminal session
pub async fn connect_via_dumbpipe(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    info!("Connecting via dumbpipe tunnel");
    info!("Ticket: {}", config.dumbpipe);
    info!("Requested local address: {}", config.local_addr);

    // Parse the ticket
    let ticket: NodeTicket = config.dumbpipe.parse()?;
    info!("Parsed ticket for node: {}", ticket.node_addr().node_id);

    // Parse local address
    let listen_addr = parse_or_default_local_addr(&config.local_addr)?;

    // Create endpoint
    let secret_key = SecretKey::generate(&mut rand::thread_rng());
    let endpoint = iroh::Endpoint::builder()
        .secret_key(secret_key)
        .alpns(vec![dumbpipe::ALPN.to_vec()])
        .bind()
        .await?;

    // Create a TCP listener on the local address
    let (listener, bound_local_addr) = bind_random_local_listener(listen_addr).await?;
    info!("Local TCP server listening on: {}", bound_local_addr);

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
    let mut tunnel_config = config;
    let loopback_addr =
        SocketAddr::new(loopback_for(bound_local_addr.ip()), bound_local_addr.port());
    tunnel_config.local_addr = loopback_addr.to_string();

    client::connect(tunnel_config).await?;

    Ok(())
}

fn parse_or_default_local_addr(addr: &str) -> Result<SocketAddr, Box<dyn std::error::Error>> {
    match addr.parse::<SocketAddr>() {
        Ok(socket_addr) => Ok(socket_addr),
        Err(_) => {
            let ip = match addr.parse::<IpAddr>() {
                Ok(ip) => ip,
                Err(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
            };
            Ok(SocketAddr::new(ip, 0))
        }
    }
}

async fn bind_random_local_listener(
    preferred_addr: SocketAddr,
) -> Result<(TcpListener, SocketAddr), Box<dyn std::error::Error>> {
    if preferred_addr.port() != 0 {
        match TcpListener::bind(preferred_addr).await {
            Ok(listener) => {
                let addr = listener.local_addr()?;
                return Ok((listener, addr));
            }
            Err(e) => {
                warn!(
                    "Failed to bind to preferred address {}: {}",
                    preferred_addr, e
                );
            }
        }
    }

    const MAX_ATTEMPTS: usize = 10;
    let ip = preferred_addr.ip();
    let mut rng = rand::thread_rng();
    let mut attempted_ports = std::collections::HashSet::new();

    for attempt in 1..=MAX_ATTEMPTS {
        let port = loop {
            let candidate = rng.gen_range(49152..=65535);
            if attempted_ports.insert(candidate) {
                break candidate;
            }
        };

        let candidate_addr = SocketAddr::new(ip, port);
        match TcpListener::bind(candidate_addr).await {
            Ok(listener) => {
                let addr = listener.local_addr()?;
                debug!(
                    "Successfully bound dumbpipe local listener on {} after {} attempts",
                    addr, attempt
                );
                return Ok((listener, addr));
            }
            Err(e) => {
                debug!(
                    "Failed to bind dumbpipe local listener on {}: {} (attempt {}/{})",
                    candidate_addr, e, attempt, MAX_ATTEMPTS
                );
            }
        }
    }

    Err("Unable to bind to any random local port for dumbpipe listener".into())
}

fn loopback_for(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(addr) if addr.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(addr) if addr.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        other => other,
    }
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
