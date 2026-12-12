mod bridge;
mod cdp;
mod mcp;
mod overlay;
mod panel_proxy;
mod server;

use crate::bridge::NettoBridge;
use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "netto-agent", version, about = "Netto fast Rust CDP, OLED Panel Proxy & MCP agent")]
struct Cli {
    /// Chromium remote debugging port exposed by Netto browser
    #[arg(long, env = "NETTO_CDP_PORT", default_value_t = 9222)]
    cdp_port: u16,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the authenticated HTTP/WS/MCP daemon and optional debranded OLED T3 panel proxy
    Serve {
        #[arg(long, env = "NETTO_AGENT_PORT", alias = "bridge-port", default_value_t = 47910)]
        port: u16,
        /// Optional bearer token (generated randomly at startup if omitted)
        #[arg(long, env = "NETTO_AGENT_TOKEN")]
        token: Option<String>,
        /// Port for the debranded OLED panel proxy (0 disables panel proxy)
        #[arg(long, env = "NETTO_PANEL_PORT", default_value_t = 47912)]
        panel_port: u16,
        /// Upstream local T3 Code server port
        #[arg(long, env = "NETTO_T3_PORT", default_value_t = 47920)]
        t3_port: u16,
        /// Optional one-time T3 pairing token for silent loopback session bootstrap
        #[arg(long, env = "NETTO_T3_PAIR_TOKEN")]
        t3_pair_token: Option<String>,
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
        Command::Serve {
            port,
            token,
            panel_port,
            t3_port,
            t3_pair_token,
        } => {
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

            if panel_port > 0 {
                let api_fut = server::run_http_server(bridge, port, auth_token);
                let proxy_fut = panel_proxy::run_panel_proxy(panel_port, t3_port, t3_pair_token);
                tokio::try_join!(api_fut, proxy_fut)?;
                Ok(())
            } else {
                server::run_http_server(bridge, port, auth_token).await
            }
        }
        Command::Mcp => {
            let bridge = NettoBridge::new(cli.cdp_port);
            mcp::run_stdio_mcp(bridge).await
        }
    }
}
