mod acp;
mod bridge;
mod cdp;
mod mcp;
mod overlay;
mod safety;
mod server;

use crate::bridge::NettoBridge;
use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "netto-agent", version, about = "Netto local browser control agent and MCP server")]
struct Cli {
    /// Chromium remote debugging port exposed by Netto browser
    #[arg(long, env = "NETTO_CDP_PORT", default_value_t = 9222)]
    cdp_port: u16,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the local HTTP/WS/MCP daemon (auto-connects with Netto browser UI; optional --token for external callers)
    Serve {
        #[arg(long, env = "NETTO_AGENT_PORT", alias = "bridge-port", default_value_t = 47910)]
        port: u16,
        /// Optional bearer token for external non-browser callers (not needed by Netto side panel)
        #[arg(long, env = "NETTO_AGENT_TOKEN")]
        token: Option<String>,
    },
    /// Run MCP JSON-RPC over stdio
    Mcp,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Serve {
            port,
            token,
        } => {
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| "netto_agent=info".into()),
                )
                .init();
            let auth_token = token
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .unwrap_or_default();
            let bridge = NettoBridge::new(cli.cdp_port);
            server::run_http_server(bridge, port, auth_token).await
        }
        Command::Mcp => {
            let bridge = NettoBridge::new(cli.cdp_port);
            mcp::run_stdio_mcp(bridge).await
        }
    }
}
