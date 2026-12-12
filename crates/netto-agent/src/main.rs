mod bridge;
mod cdp;
mod mcp;
mod overlay;
mod server;

use crate::bridge::NettoBridge;
use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "netto-agent", version, about = "Netto fast Rust CDP & MCP browser agent")]
struct Cli {
    /// Chromium remote debugging port exposed by Netto browser
    #[arg(long, env = "NETTO_CDP_PORT", default_value_t = 9222)]
    cdp_port: u16,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the authenticated HTTP, WebSocket, and Streamable HTTP MCP daemon
    Serve {
        #[arg(long, env = "NETTO_AGENT_PORT", alias = "bridge-port", default_value_t = 47910)]
        port: u16,
        /// Optional bearer token (generated randomly at startup if omitted)
        #[arg(long, env = "NETTO_AGENT_TOKEN")]
        token: Option<String>,
    },
    /// Run MCP JSON-RPC over stdio (for CLI / sidebar agent providers)
    Mcp,
}

fn generate_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("CSPRNG failure: {e}"))?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Serve { port, token } => {
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| "netto_agent=info".into()),
                )
                .init();
            let auth_token = match token.filter(|t| !t.trim().is_empty()) {
                Some(t) => t,
                None => generate_token()?,
            };
            let bridge = NettoBridge::new(cli.cdp_port);
            server::run_http_server(bridge, port, auth_token).await
        }
        Command::Mcp => {
            let bridge = NettoBridge::new(cli.cdp_port);
            mcp::run_stdio_mcp(bridge).await
        }
    }
}
