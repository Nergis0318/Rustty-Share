use dumbpipe::NodeTicket;
use iroh::{Endpoint, SecretKey, Watcher};
use std::net::SocketAddr;
use tokio::select;
use tracing::{debug, info, warn};

/// Start a dumbpipe tunnel for the given local address
pub async fn start_tunnel(local_addr: SocketAddr) -> Result<(), Box<dyn std::error::Error>> {
    info!("Starting dumbpipe tunnel for {}", local_addr);

    // Start dumbpipe listen-tcp using the library directly
    run_listen_tcp(local_addr).await
}

/// Run the dumbpipe listen-tcp functionality using the library
async fn run_listen_tcp(local_addr: SocketAddr) -> Result<(), Box<dyn std::error::Error>> {
    // Create a secret key (or use existing one)
    let secret_key = get_or_create_secret()?;

    // Create the endpoint
    let endpoint = create_endpoint(secret_key).await?;

    // Wait for the endpoint to figure out its address before making a ticket
    endpoint.home_relay().initialized().await;
    let node_addr = endpoint.node_addr().initialized().await;
    let mut short = node_addr.clone();
    let ticket = NodeTicket::new(node_addr);
    short.direct_addresses.clear();
    let _short = NodeTicket::new(short);

    // Print the ticket information
    info!("🌐 TUNNEL READY! Share this command:");
    info!("rustty-share connect -d {}", ticket);
    info!("Anyone can run this command to access your server!");
    info!("Forwarding incoming requests to '{}'.", local_addr);

    // Convert SocketAddr to Vec<std::net::SocketAddr>
    let addrs = vec![local_addr];

    // Accept incoming connections loop
    loop {
        let incoming = select! {
            incoming = endpoint.accept() => incoming,
            _ = tokio::signal::ctrl_c() => {
                info!("got ctrl-c, exiting tunnel");
                break;
            }
        };
        let Some(incoming) = incoming else {
            break;
        };
        let Ok(connecting) = incoming.accept() else {
            break;
        };
        let addrs = addrs.clone();
        tokio::spawn(async move {
            if let Err(cause) = handle_endpoint_accept(connecting, addrs).await {
                warn!("error handling connection: {}", cause);
            }
        });
    }
    Ok(())
}

/// Handle a new incoming connection on the endpoint
async fn handle_endpoint_accept(
    connecting: iroh::endpoint::Connecting,
    addrs: Vec<std::net::SocketAddr>,
) -> Result<(), Box<dyn std::error::Error>> {
    let connection = connecting.await?;
    let remote_node_id = connection.remote_node_id()?;
    info!("got connection from {}", remote_node_id);

    let (s, mut r) = connection.accept_bi().await?;
    info!("accepted bidi stream from {}", remote_node_id);

    // Read and verify the handshake
    let mut buf = [0u8; dumbpipe::HANDSHAKE.len()];
    r.read_exact(&mut buf).await?;
    if buf != dumbpipe::HANDSHAKE {
        return Err("invalid handshake".into());
    }

    // Connect to the local server
    let connection = tokio::net::TcpStream::connect(addrs.as_slice()).await?;
    let (read, write) = connection.into_split();

    // Forward bidirectionally
    forward_bidi(read, write, r, s).await?;
    Ok(())
}

/// Bidirectionally forward data between TCP and QUIC streams
async fn forward_bidi(
    tcp_read: tokio::net::tcp::OwnedReadHalf,
    tcp_write: tokio::net::tcp::OwnedWriteHalf,
    mut quic_read: iroh::endpoint::RecvStream,
    mut quic_write: iroh::endpoint::SendStream,
) -> Result<(), Box<dyn std::error::Error>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_util::sync::CancellationToken;

    let token = CancellationToken::new();
    let token1 = token.clone();
    let token2 = token.clone();

    // TCP to QUIC
    let tcp_to_quic = {
        let mut tcp_read = tcp_read;
        let token = token1.clone();
        tokio::spawn(async move {
            let mut buf = [0; 8192];
            loop {
                tokio::select! {
                    result = tcp_read.read(&mut buf) => {
                        match result {
                            Ok(0) => break, // EOF
                            Ok(n) => {
                                if quic_write.write_all(&buf[..n]).await.is_err() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    _ = token.cancelled() => break,
                }
            }
            token.cancel();
        })
    };

    // QUIC to TCP
    let quic_to_tcp = {
        let mut tcp_write = tcp_write;
        let token = token2.clone();
        tokio::spawn(async move {
            let buf = vec![0; 8192];
            loop {
                tokio::select! {
                    result = quic_read.read_chunk(buf.len(), true) => {
                        match result {
                            Ok(Some(chunk)) => {
                                if tcp_write.write_all(&chunk.bytes).await.is_err() {
                                    break;
                                }
                            }
                            Ok(None) => break, // EOF
                            Err(_) => break,
                        }
                    }
                    _ = token.cancelled() => break,
                }
            }
            token.cancel();
        })
    };

    // Wait for either task to complete
    tokio::select! {
        _ = tcp_to_quic => {},
        _ = quic_to_tcp => {},
    }

    Ok(())
}

/// Get or create a secret key
fn get_or_create_secret() -> Result<SecretKey, Box<dyn std::error::Error>> {
    // Try to get from environment variable first
    if let Ok(secret_str) = std::env::var("IROH_SECRET") {
        let bytes = hex::decode(secret_str)?;
        if bytes.len() == 32 {
            let mut array = [0u8; 32];
            array.copy_from_slice(&bytes);
            return Ok(SecretKey::from(array));
        }
    }

    // Generate a new random secret key
    let secret_key = SecretKey::generate(&mut rand::thread_rng());
    debug!(
        "Generated new secret key: {}",
        hex::encode(secret_key.to_bytes())
    );
    debug!(
        "You can reuse this key by setting IROH_SECRET={}",
        hex::encode(secret_key.to_bytes())
    );
    Ok(secret_key)
}

/// Create a new iroh endpoint
async fn create_endpoint(secret_key: SecretKey) -> Result<Endpoint, Box<dyn std::error::Error>> {
    let endpoint = iroh::Endpoint::builder()
        .secret_key(secret_key)
        .alpns(vec![dumbpipe::ALPN.to_vec()])
        .bind() // Bind to a random port
        .await?;

    Ok(endpoint)
}
