mod bridge;
mod cdp;
mod mcp;
mod overlay;
mod server;

use crate::bridge::NettoBridge;
use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "netto-bridge", version, about = "Netto fast Rust CDP & MCP browser bridge")]
struct Cli {
    /// Chromium remote debugging port exposed by Netto browser
    #[arg(long, env = "NETTO_CDP_PORT", default_value_t = 9222)]
    cdp_port: u16,

    /// Netto browser main-process IPC control port
    #[arg(long, env = "NETTO_IPC_PORT", default_value_t = 47911)]
    ipc_port: u16,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the HTTP, WebSocket, and Streamable HTTP MCP daemon
    Serve {
        #[arg(long, env = "NETTO_BRIDGE_PORT", default_value_t = 47910)]
        port: u16,
    },
    /// Run MCP JSON-RPC over stdio (for CLI / sidebar agent providers)
    Mcp,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Serve { port } => {
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| "netto_bridge=info".into()),
                )
                .init();
            let bridge = NettoBridge::new(cli.cdp_port, cli.ipc_port);
            server::run_http_server(bridge, port).await
        }
        Command::Mcp => {
            let bridge = NettoBridge::new(cli.cdp_port, cli.ipc_port);
            mcp::run_stdio_mcp(bridge).await
        }
    }
}
