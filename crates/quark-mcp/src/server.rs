use std::net::SocketAddr;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, watch};

use crate::McpError;
use crate::protocol::{MCP_PROTOCOL_VERSION, McpRequest, tool_definitions};

/// Running local MCP HTTP server bound strictly to `127.0.0.1:<port>`.
pub struct McpServerHandle {
    addr: SocketAddr,
    shutdown_tx: watch::Sender<bool>,
}

impl McpServerHandle {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.addr.port())
    }

    pub fn stop(self) {
        let _ = self.shutdown_tx.send(true);
    }
}

impl Drop for McpServerHandle {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

/// Starts the localhost HTTP MCP server on `127.0.0.1:<port>`.
/// Returns a handle (drop or call `.stop()` to shut down) and the receiver of live tool calls.
pub async fn start_server(
    port: u16,
) -> Result<(McpServerHandle, mpsc::UnboundedReceiver<McpRequest>), McpError> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|source| McpError::Bind { port, source })?;
    let addr = listener.local_addr()?;

    let (req_tx, req_rx) = mpsc::unbounded_channel::<McpRequest>();
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

    tokio::spawn(async move {
        tracing::info!(%addr, "QuarkCode MCP server listening");
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!(%addr, "QuarkCode MCP server shutting down");
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _peer)) => {
                            let tx = req_tx.clone();
                            let listen_port = addr.port();
                            tokio::spawn(async move {
                                if let Err(err) = handle_connection(stream, tx, listen_port).await {
                                    tracing::debug!(%err, "MCP HTTP connection error");
                                }
                            });
                        }
                        Err(err) => {
                            tracing::warn!(%err, "MCP accept error");
                            break;
                        }
                    }
                }
            }
        }
    });

    Ok((McpServerHandle { addr, shutdown_tx }, req_rx))
}

async fn handle_connection(
    stream: TcpStream,
    req_tx: mpsc::UnboundedSender<McpRequest>,
    port: u16,
) -> Result<(), McpError> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).await? == 0 {
        return Ok(());
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    let mut content_length: usize = 0;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
            && let Ok(len) = v.trim().parse::<usize>()
        {
            content_length = len.min(4 * 1024 * 1024);
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).await?;
    }

    let mut stream = reader.into_inner();

    match (method, path) {
        ("OPTIONS", _) => {
            write_http(&mut stream, "204 No Content", "text/plain", b"").await?;
        }
        ("GET", "/health") => {
            let payload = serde_json::to_vec(&json!({
                "ok": true,
                "server": "QuarkCode",
                "protocol": MCP_PROTOCOL_VERSION,
                "port": port,
            }))?;
            write_http(&mut stream, "200 OK", "application/json", &payload).await?;
        }
        ("POST", "/mcp") | ("POST", "/") => {
            let rpc: Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(err) => {
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": { "code": -32700, "message": format!("Parse error: {err}") }
                    });
                    let bytes = serde_json::to_vec(&resp)?;
                    write_http(&mut stream, "400 Bad Request", "application/json", &bytes).await?;
                    return Ok(());
                }
            };

            let response = handle_jsonrpc(rpc, &req_tx).await;
            match response {
                Some(val) => {
                    let bytes = serde_json::to_vec(&val)?;
                    write_http(&mut stream, "200 OK", "application/json", &bytes).await?;
                }
                None => {
                    write_http(&mut stream, "202 Accepted", "application/json", b"").await?;
                }
            }
        }
        _ => {
            let bytes = br#"{"error":"Not found. POST JSON-RPC 2.0 to /mcp or GET /health."}"#;
            write_http(&mut stream, "404 Not Found", "application/json", bytes).await?;
        }
    }

    Ok(())
}

async fn handle_jsonrpc(
    msg: Value,
    req_tx: &mpsc::UnboundedSender<McpRequest>,
) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    // JSON-RPC notifications (no `id`) do not expect a body.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap();

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "QuarkCode",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tool_definitions()),
        "tools/call" => {
            let tool_name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let (tx, rx) = oneshot::channel();
            if req_tx
                .send(McpRequest {
                    tool_name,
                    arguments,
                    respond: tx,
                })
                .is_err()
            {
                Err((-32000, "QuarkCode editor host is closed".to_string()))
            } else {
                match tokio::time::timeout(std::time::Duration::from_secs(30), rx).await {
                    Ok(Ok(Ok(val))) => {
                        let text = serde_json::to_string_pretty(&val)
                            .unwrap_or_else(|_| val.to_string());
                        Ok(json!({
                            "content": [{ "type": "text", "text": text }],
                            "structuredContent": val,
                            "isError": false
                        }))
                    }
                    Ok(Ok(Err(err_msg))) => Ok(json!({
                        "content": [{ "type": "text", "text": err_msg }],
                        "isError": true
                    })),
                    Ok(Err(_)) => Err((-32000, "Editor dropped tool response".to_string())),
                    Err(_) => Err((-32001, "Tool execution timed out (30s)".to_string())),
                }
            }
        }
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        }),
    })
}

async fn write_http(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> Result<(), McpError> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    if !body.is_empty() {
        stream.write_all(body).await?;
    }
    stream.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn post_mcp(addr: SocketAddr, body: &Value) -> Value {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let bytes = serde_json::to_vec(body).unwrap();
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        stream.write_all(&bytes).await.unwrap();
        stream.flush().await.unwrap();

        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8(raw).unwrap();
        let (_, json_part) = text.split_once("\r\n\r\n").unwrap();
        serde_json::from_str(json_part).unwrap()
    }

    #[tokio::test]
    async fn mcp_initialize_list_and_call_roundtrip() {
        let (handle, mut rx) = start_server(0).await.unwrap();
        let addr = handle.addr();

        // Mock editor loop answering a single tool call
        tokio::spawn(async move {
            if let Some(req) = rx.recv().await {
                assert_eq!(req.tool_name, "get_workspace_info");
                let _ = req
                    .respond
                    .send(Ok(json!({ "workspace": "C:/demo", "errors": 0 })));
            }
        });

        let init = post_mcp(
            addr,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        )
        .await;
        assert_eq!(init["result"]["serverInfo"]["name"], "QuarkCode");

        let list = post_mcp(
            addr,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
        )
        .await;
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 10);

        let call = post_mcp(
            addr,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "get_workspace_info", "arguments": {} }
            }),
        )
        .await;
        assert_eq!(call["result"]["isError"], false);
        assert_eq!(call["result"]["structuredContent"]["workspace"], "C:/demo");

        handle.stop();
    }
}
