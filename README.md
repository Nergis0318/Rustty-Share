# RuTTY - Rust TTY Server

[![Crates.io](https://img.shields.io/crates/v/rutty)](https://crates.io/crates/rutty)
[![Build](https://github.com/papigers/rutty/actions/workflows/build.yml/badge.svg)](https://github.com/papigers/rutty/actions/workflows/build.yml)

<img src="web/assets/terminal.png" width="100px">

### [Demo](<https://papigers.github.io/rutty>)

RuTTY (aka Ruthie) is a CLI-powered websocket server written in Rust that allows you to expose your commands via browser or CLI client.
RuTTY was written with the sole-purpose of me wanting to expermient with Rust.

## Features

- **Web interface**: Access your terminals through a web browser
- **CLI client**: Connect to RuTTY servers from command line
- **WebSocket-based**: Real-time communication between clients and server
- **Terminal emulation**: Full TTY support with xterm.js for web clients

## How it works?

RuTTY was **heavily** inspired by a very similar tool written in Go, called [GoTTY](https://github.com/yudai/gotty).

RuTTY run a command for each client connection, forwards the TTY stdout to the client, and forwards the client input to the TTY stdin. RuTTY uses [xterm.js](https://github.com/xtermjs/xterm.js) to show a TTY display on the webpage.

## Installtion

`cargo install rutty`

## Usage

### Server

To run the RuTTY server simply run `rutty` and add your command and any optional arguments to that command, e.g. `rutty vi test.txt`.

#### Server Options

| Option            | Description                              | Default                            |
| ----------------- | ---------------------------------------- | ---------------------------------- |
| -address (-a)     | Server listening IP address              | `0.0.0.0` (All interfaces)         |
| -port (-p)        | Server listening port                    | `3000`                             |
| -allow-write (-w) | Wether clients are allowed to pass input | `false`                            |
| --title (-t)      | HTML page title                          | `RuTTY Server`                     |
| --reconnect (-r)  | Automatic reconnection delay             | `None` (no automatic reconnection) |

### CLI Client

RuTTY also provides a CLI client to connect to RuTTY servers from the command line:

```bash
# Connect to a local server
rutty-client

# Connect to a remote server
rutty-client --address 192.168.1.100 --port 3000

# Connect using a full WebSocket URL
rutty-client --url ws://example.com:3000/ws

# Connect with secure WebSocket
rutty-client --secure --address example.com
```

#### Client Options

| Option            | Description                              | Default                            |
| ----------------- | ---------------------------------------- | ---------------------------------- |
| --url (-u)        | Server WebSocket URL                     | Auto-generated from address/port   |
| --address (-a)    | Server address (if URL not provided)     | `127.0.0.1`                        |
| --port (-p)       | Server port (if URL not provided)        | `3000`                             |
| --secure (-s)     | Use secure WebSocket connection (wss://) | `false` (use ws://)                |
| --rows            | Terminal rows (auto-detect if not set)   | Auto-detected                      |
| --cols            | Terminal columns (auto-detect if not set)| Auto-detected                      |

#### Usage Examples

```bash
# Start a server with bash
rutty bash

# Start a server with write access enabled
rutty --allow-write bash

# Connect to the server via CLI client
rutty-client

# Connect to a remote server
rutty-client --address my-server.com --port 8080
```

## Development

Clone the repository, install `rust`, `node` & `yarn`.

### Build

Debug build: `make build`.\
Release build: `make build release=1`

### Run

`cargo run -- <COMMAND> <ARGS>`

### Web development

An automatic hot-reload of the static files can be done by running `yarn start` inside the `web` directory, which will use `parcel` to start a development server on http://localhost:1234 that is proxied to your RuTTY server running on port 3000.

## License

MIT

Ctrl+Alt+Shift+X