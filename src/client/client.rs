use crate::client::{
    cli::Config,
    terminal::{Terminal, TerminalEvent},
};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};

pub async fn connect(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let url = config.get_websocket_url()?;
    info!("Connecting to {}", url);

    let (ws_stream, _) = connect_async(&url).await?;
    info!("WebSocket connection established");
    info!("Ctrl+Alt+Shift+X to exit");

    let terminal = Terminal::new(config.rows, config.cols)?;
    terminal.setup()?;

    // Ensure cleanup happens on drop
    let _guard = TerminalGuard::new(&terminal);

    let (mut ws_sender, mut ws_receiver) = ws_stream.split();
    let mut terminal_events = terminal.start_event_handler();

    // Send initial start message with terminal size
    let start_message = format!("0;{};{}", terminal.rows, terminal.cols);
    ws_sender.send(Message::Text(start_message)).await?;
    debug!(
        "Sent start message with terminal size {}x{}",
        terminal.rows, terminal.cols
    );

    // Send an initial Enter key press after connection
    let enter_message = format!("1;{}", "\r");
    ws_sender.send(Message::Text(enter_message)).await?;
    debug!("Sent initial Enter key press after connection");

    loop {
        tokio::select! {
            // Handle terminal events (keyboard input, resize, etc.)
            event = terminal_events.recv() => {
                match event {
                    Some(TerminalEvent::Input(data)) => {
                        debug!("Sending input: {:?}", String::from_utf8_lossy(&data));
                        let message = format!("1;{}", String::from_utf8_lossy(&data));
                        if let Err(e) = ws_sender.send(Message::Text(message)).await {
                            error!("Failed to send input: {}", e);
                            break;
                        }
                    }
                    Some(TerminalEvent::Resize(rows, cols)) => {
                        debug!("Sending resize: {}x{}", cols, rows);
                        let resize_message = format!("2;{};{}", rows, cols);
                        if let Err(e) = ws_sender.send(Message::Text(resize_message)).await {
                            error!("Failed to send resize: {}", e);
                            break;
                        }
                    }
                    Some(TerminalEvent::Quit) => {
                        info!("Quitting client");
                        break;
                    }
                    None => {
                        warn!("Terminal event channel closed");
                        break;
                    }
                }
            }

            // Handle WebSocket messages from server
            message = ws_receiver.next() => {
                match message {
                    Some(Ok(Message::Binary(data))) => {
                        // Terminal output from server
                        if let Err(e) = terminal.write_output(&data) {
                            error!("Failed to write to terminal: {}", e);
                            break;
                        }
                    }
                    Some(Ok(Message::Text(text))) => {
                        debug!("Received text message: {}", text);
                        // Handle text messages if needed
                        if let Err(e) = terminal.write_output(text.as_bytes()) {
                            error!("Failed to write to terminal: {}", e);
                            break;
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        if let Some(frame) = frame {
                            info!("Server closed connection: {} - {}", frame.code, frame.reason);
                        } else {
                            info!("Server closed connection");
                        }
                        break;
                    }
                    Some(Ok(Message::Ping(data))) => {
                        debug!("Received ping, sending pong");
                        if let Err(e) = ws_sender.send(Message::Pong(data)).await {
                            error!("Failed to send pong: {}", e);
                            break;
                        }
                    }
                    Some(Ok(Message::Pong(_))) => {
                        debug!("Received pong");
                    }
                    Some(Ok(Message::Frame(_))) => {
                        debug!("Received raw frame");
                    }
                    Some(Err(e)) => {
                        error!("WebSocket error: {}", e);
                        break;
                    }
                    None => {
                        warn!("WebSocket stream ended");
                        break;
                    }
                }
            }
        }
    }

    info!("Client disconnected");
    Ok(())
}

struct TerminalGuard<'a> {
    terminal: &'a Terminal,
}

impl<'a> TerminalGuard<'a> {
    fn new(terminal: &'a Terminal) -> Self {
        Self { terminal }
    }
}

impl<'a> Drop for TerminalGuard<'a> {
    fn drop(&mut self) {
        if let Err(e) = self.terminal.cleanup() {
            eprintln!("Failed to cleanup terminal: {}", e);
        }
    }
}
