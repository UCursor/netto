use crate::bridge::{ActStep, NettoBridge};
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const PROTOCOL_VERSION: &str = "2024-11-05";

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "netto_tabs",
            "description": "List all open Netto browser tabs (id, title, url, active, agentControlled).",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "netto_open_tab",
            "description": "Open a new browser tab directly at a URL without touching UI buttons.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Target URL to open" },
                    "activate": { "type": "boolean", "default": true }
                },
                "required": ["url"]
            }
        },
        {
            "name": "netto_switch_tab",
            "description": "Switch the active Netto browser tab by tabId.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" }
                },
                "required": ["tabId"]
            }
        },
        {
            "name": "netto_close_tab",
            "description": "Close a Netto browser tab by tabId.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" }
                },
                "required": ["tabId"]
            }
        },
        {
            "name": "netto_navigate",
            "description": "Navigate a tab directly to a URL.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "tabId": { "type": "string" }
                },
                "required": ["url"]
            }
        },
        {
            "name": "netto_snapshot",
            "description": "FAST PRIMARY TOOL: Extract compact DOM text, headings, and indexed interactive element refs ([n1], [n2]...) in <15ms without taking a screenshot. Always prefer this before screenshots.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" },
                    "maxTextChars": { "type": "integer", "default": 6000 },
                    "maxElements": { "type": "integer", "default": 140 }
                }
            }
        },
        {
            "name": "netto_read_page",
            "description": "Read-only extraction of the active tab as organized Markdown (visible headings, text, tables, controls) plus optional hidden-DOM/HTML code report.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" },
                    "maxChars": { "type": "integer", "default": 9000 },
                    "includeCode": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "netto_read_code",
            "description": "Inspect website code directly (cleaned HTML for a CSS selector or full page, stylesheets, or meta/JSON-LD/scripts) without taking screenshots.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" },
                    "selector": { "type": "string", "description": "Optional CSS selector to scope HTML output" },
                    "mode": { "type": "string", "enum": ["html", "styles", "meta"], "default": "html" },
                    "maxChars": { "type": "integer", "default": 12000 }
                }
            }
        },
        {
            "name": "netto_act",
            "description": "Execute one or a BATCH of fast DOM actions (click, fill, type, select, press, scroll, hover, wait_for) in a single call. Moves Netto's visible Agent Cursor and respects user Take Over.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" },
                    "agentName": { "type": "string", "default": "Netto Agent" },
                    "steps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "action": { "type": "string", "enum": ["click", "fill", "type", "select", "press", "scroll", "hover", "wait_for"] },
                                "ref": { "type": "string", "description": "Element ref from netto_snapshot (e.g. n1)" },
                                "selector": { "type": "string", "description": "CSS selector fallback" },
                                "value": { "type": "string" },
                                "key": { "type": "string" },
                                "x": { "type": "number" },
                                "y": { "type": "number" },
                                "deltaY": { "type": "number" },
                                "ms": { "type": "integer" },
                                "submit": { "type": "boolean" }
                            },
                            "required": ["action"]
                        }
                    }
                },
                "required": ["steps"]
            }
        },
        {
            "name": "netto_eval",
            "description": "Run direct JavaScript in the page context for instant structured extraction or authenticated API queries.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "expression": { "type": "string" },
                    "tabId": { "type": "string" }
                },
                "required": ["expression"]
            }
        },
        {
            "name": "netto_download",
            "description": "Directly download a URL using Netto's browser session/cookies without clicking download UI.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "filename": { "type": "string" }
                },
                "required": ["url"]
            }
        },
        {
            "name": "netto_screenshot",
            "description": "On-demand visual capture of the page. Use ONLY when visual layout, images, or canvas inspection is required.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" },
                    "fullPage": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "netto_release_control",
            "description": "Hide Netto's virtual Agent Cursor and release visual control indicator when a task finishes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabId": { "type": "string" }
                }
            }
        },
        {
            "name": "netto_resume",
            "description": "Resume agent control after a user Take Over.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }
    ])
}

pub async fn handle_mcp_request(bridge: &Arc<NettoBridge>, req: Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "netto-agent",
                "version": env!("CARGO_PKG_VERSION")
            },
            "instructions": "Netto fast browser agent. Prefer netto_snapshot, netto_read_code, batched netto_act, netto_eval, and netto_download for near-instant execution. Use netto_screenshot only when visual verification is necessary. Call netto_release_control when finished."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => dispatch_tool(bridge, params).await,
        other => Err(anyhow::anyhow!("Method not found: {other}")),
    };

    let id_val = id.unwrap_or(Value::Null);
    Some(match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": res
        }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": {
                "code": -32000,
                "message": err.to_string()
            }
        }),
    })
}

async fn dispatch_tool(bridge: &Arc<NettoBridge>, params: Value) -> Result<Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("Missing tool name"))?;
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let agent = args
        .get("agentName")
        .and_then(|v| v.as_str())
        .unwrap_or("Netto Agent");
    let tab_id = args.get("tabId").and_then(|v| v.as_str());

    let out = match name {
        "netto_tabs" => json!(bridge.list_tabs().await?),
        "netto_open_tab" => {
            let url = args.get("url").and_then(|v| v.as_str()).ok_or_else(|| anyhow::anyhow!("Missing url"))?;
            let activate = args.get("activate").and_then(|v| v.as_bool()).unwrap_or(true);
            bridge.open_tab(url, activate, agent).await?
        }
        "netto_switch_tab" => {
            let id = args.get("tabId").and_then(|v| v.as_str()).ok_or_else(|| anyhow::anyhow!("Missing tabId"))?;
            bridge.switch_tab(id).await?
        }
        "netto_close_tab" => {
            let id = args.get("tabId").and_then(|v| v.as_str()).ok_or_else(|| anyhow::anyhow!("Missing tabId"))?;
            bridge.close_tab(id).await?
        }
        "netto_navigate" => {
            let url = args.get("url").and_then(|v| v.as_str()).ok_or_else(|| anyhow::anyhow!("Missing url"))?;
            bridge.navigate(url, tab_id, agent).await?
        }
        "netto_snapshot" => {
            let max_text = args.get("maxTextChars").and_then(|v| v.as_u64()).unwrap_or(6000) as usize;
            let max_el = args.get("maxElements").and_then(|v| v.as_u64()).unwrap_or(140) as usize;
            bridge.snapshot(tab_id, max_text, max_el, agent).await?
        }
        "netto_read_page" => {
            let max_chars = args.get("maxChars").and_then(|v| v.as_u64()).unwrap_or(9000) as usize;
            let include_code = args.get("includeCode").and_then(|v| v.as_bool()).unwrap_or(false);
            bridge.page_markdown(tab_id, max_chars, include_code, agent).await?
        }
        "netto_read_code" => {
            let selector = args.get("selector").and_then(|v| v.as_str());
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("html");
            let max_chars = args.get("maxChars").and_then(|v| v.as_u64()).unwrap_or(12000) as usize;
            bridge.read_code(tab_id, selector, mode, max_chars, agent).await?
        }
        "netto_act" => {
            let steps: Vec<ActStep> = serde_json::from_value(
                args.get("steps")
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Missing steps array"))?,
            )?;
            bridge.act(tab_id, steps, agent).await?
        }
        "netto_eval" => {
            let expr = args
                .get("expression")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("Missing expression"))?;
            bridge.eval_js(tab_id, expr, agent).await?
        }
        "netto_download" => {
            let url = args.get("url").and_then(|v| v.as_str()).ok_or_else(|| anyhow::anyhow!("Missing url"))?;
            let filename = args.get("filename").and_then(|v| v.as_str());
            bridge.download(url, filename, agent).await?
        }
        "netto_screenshot" => {
            let full_page = args.get("fullPage").and_then(|v| v.as_bool()).unwrap_or(false);
            let shot = bridge.screenshot(tab_id, full_page, agent).await?;
            let data = shot.get("dataBase64").and_then(|v| v.as_str()).unwrap_or("");
            return Ok(json!({
                "content": [
                    {
                        "type": "image",
                        "data": data,
                        "mimeType": "image/jpeg"
                    },
                    {
                        "type": "text",
                        "text": format!("Captured screenshot of {}", shot.get("url").and_then(|v| v.as_str()).unwrap_or(""))
                    }
                ]
            }));
        }
        "netto_release_control" => bridge.release_control(tab_id).await?,
        "netto_resume" => bridge.resume_control().await,
        other => return Err(anyhow::anyhow!("Unknown tool: {other}")),
    };

    Ok(json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&out)?
        }]
    }))
}

/// Runs MCP over stdio (JSON-RPC newline-delimited) for CLI and external agent providers.
pub async fn run_stdio_mcp(bridge: Arc<NettoBridge>) -> Result<()> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                stdout.write_all(err_resp.to_string().as_bytes()).await?;
                stdout.write_all(b"\n").await?;
                stdout.flush().await?;
                continue;
            }
        };

        if let Some(resp) = handle_mcp_request(&bridge, req).await {
            stdout.write_all(resp.to_string().as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mcp_initialize_lists_tools_and_handles_errors() {
        let bridge = NettoBridge::new(1);

        let init = handle_mcp_request(
            &bridge,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
        )
        .await
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "netto-agent");

        let tools = handle_mcp_request(
            &bridge,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        )
        .await
        .unwrap();
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 14);

        let notif = handle_mcp_request(
            &bridge,
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        )
        .await;
        assert!(notif.is_none());

        let bad = handle_mcp_request(
            &bridge,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "nonexistent_tool", "arguments": {} }
            }),
        )
        .await
        .unwrap();
        assert!(bad["error"]["message"].as_str().unwrap().contains("Unknown tool"));
    }
}
