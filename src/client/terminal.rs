use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
    },
    execute,
    terminal::{
        EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode, size,
    },
};
use std::io::{self, Write, stdout};
use tokio::sync::mpsc;
use tracing::{debug, warn};

pub struct Terminal {
    pub rows: u16,
    pub cols: u16,
}

#[derive(Debug, Clone)]
pub enum TerminalEvent {
    Input(Vec<u8>),
    Resize(u16, u16), // rows, cols
    Quit,
}

impl Terminal {
    pub fn new(rows: Option<u16>, cols: Option<u16>) -> io::Result<Self> {
        let (terminal_cols, terminal_rows) = size()?;

        Ok(Terminal {
            rows: rows.unwrap_or(terminal_rows),
            cols: cols.unwrap_or(terminal_cols),
        })
    }

    pub fn setup(&self) -> io::Result<()> {
        enable_raw_mode()?;
        execute!(stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        Ok(())
    }

    pub fn cleanup(&self) -> io::Result<()> {
        disable_raw_mode()?;
        execute!(stdout(), LeaveAlternateScreen, DisableMouseCapture)?;
        Ok(())
    }

    pub fn start_event_handler(&self) -> mpsc::UnboundedReceiver<TerminalEvent> {
        let (tx, rx) = mpsc::unbounded_channel();

        tokio::spawn(async move {
            loop {
                if let Ok(event) = event::read() {
                    match event {
                        Event::Key(key) => {
                            if key.kind != KeyEventKind::Press {
                                continue;
                            }

                            // Handle Ctrl+Alt+Shift+X for quitting
                            if key.code == KeyCode::Char('x')
                                && key.modifiers.contains(KeyModifiers::CONTROL)
                                && key.modifiers.contains(KeyModifiers::ALT)
                                && key.modifiers.contains(KeyModifiers::SHIFT)
                            {
                                debug!("Received Ctrl+Alt+Shift+X, quitting");
                                if tx.send(TerminalEvent::Quit).is_err() {
                                    break;
                                }
                                break;
                            }

                            // Convert key event to bytes
                            let input = match key.code {
                                KeyCode::Char(c) => {
                                    if key.modifiers.contains(KeyModifiers::CONTROL) {
                                        // Handle Ctrl+key combinations
                                        vec![(c as u8) & 0x1f]
                                    } else {
                                        c.to_string().into_bytes()
                                    }
                                }
                                KeyCode::Enter => vec![b'\r'],
                                KeyCode::Backspace => vec![0x7f],
                                KeyCode::Tab => vec![b'\t'],
                                KeyCode::Esc => vec![0x1b],
                                KeyCode::Up => vec![0x1b, b'[', b'A'],
                                KeyCode::Down => vec![0x1b, b'[', b'B'],
                                KeyCode::Right => vec![0x1b, b'[', b'C'],
                                KeyCode::Left => vec![0x1b, b'[', b'D'],
                                KeyCode::Home => vec![0x1b, b'[', b'H'],
                                KeyCode::End => vec![0x1b, b'[', b'F'],
                                KeyCode::PageUp => vec![0x1b, b'[', b'5', b'~'],
                                KeyCode::PageDown => vec![0x1b, b'[', b'6', b'~'],
                                KeyCode::Delete => vec![0x1b, b'[', b'3', b'~'],
                                KeyCode::Insert => vec![0x1b, b'[', b'2', b'~'],
                                KeyCode::F(n) => match n {
                                    1 => vec![0x1b, b'O', b'P'],
                                    2 => vec![0x1b, b'O', b'Q'],
                                    3 => vec![0x1b, b'O', b'R'],
                                    4 => vec![0x1b, b'O', b'S'],
                                    5 => vec![0x1b, b'[', b'1', b'5', b'~'],
                                    6 => vec![0x1b, b'[', b'1', b'7', b'~'],
                                    7 => vec![0x1b, b'[', b'1', b'8', b'~'],
                                    8 => vec![0x1b, b'[', b'1', b'9', b'~'],
                                    9 => vec![0x1b, b'[', b'2', b'0', b'~'],
                                    10 => vec![0x1b, b'[', b'2', b'1', b'~'],
                                    11 => vec![0x1b, b'[', b'2', b'3', b'~'],
                                    12 => vec![0x1b, b'[', b'2', b'4', b'~'],
                                    _ => continue,
                                },
                                _ => continue,
                            };

                            if tx.send(TerminalEvent::Input(input)).is_err() {
                                break;
                            }
                        }
                        Event::Resize(cols, rows) => {
                            debug!("Terminal resized to {}x{}", cols, rows);
                            if tx.send(TerminalEvent::Resize(rows, cols)).is_err() {
                                break;
                            }
                        }
                        _ => {}
                    }
                } else {
                    warn!("Failed to read terminal event");
                    break;
                }
            }
        });

        rx
    }

    pub fn write_output(&self, data: &[u8]) -> io::Result<()> {
        stdout().write_all(data)?;
        stdout().flush()?;
        Ok(())
    }
}
