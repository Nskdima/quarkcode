use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use lsp_types::{DiagnosticSeverity, PublishDiagnosticsParams};
use quark_core::{Diagnostic, Point, Range, Severity};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, BufReader};
use tokio::process::Command;
use tokio::sync::{Mutex, mpsc, oneshot};

use crate::transport::{read_message, write_message};
use crate::{LspError, LspServerSpec};

#[derive(Debug, Clone)]
pub enum LspEvent {
    Diagnostics {
        uri: String,
        items: Vec<Diagnostic>,
    },
    Notification {
        method: String,
        params: Value,
    },
    ServerExited {
        server_id: String,
    },
}

type PendingMap = Arc<Mutex<HashMap<i64, oneshot::Sender<Result<Value, LspError>>>>>;

pub struct LspClient {
    server_id: String,
    next_id: AtomicI64,
    outbound: mpsc::UnboundedSender<Value>,
    pending: PendingMap,
}

impl LspClient {
    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    /// Spawns a native LSP server binary as a child process over stdio.
    pub fn spawn(
        spec: &LspServerSpec,
    ) -> Result<(Self, mpsc::UnboundedReceiver<LspEvent>), LspError> {
        let mut cmd = Command::new(&spec.command);
        cmd.args(&spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        for (k, v) in &spec.env {
            cmd.env(k, v);
        }

        #[cfg(windows)]
        {
            // CREATE_NO_WINDOW prevents flashing console windows on Windows.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|source| LspError::Spawn {
            command: spec.command.clone(),
            source,
        })?;

        let stdin = child.stdin.take().ok_or_else(|| {
            LspError::Protocol("failed to capture child stdin".to_string())
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            LspError::Protocol("failed to capture child stdout".to_string())
        })?;

        // Keep child alive until this task exits.
        let server_id = spec.id.clone();
        tokio::spawn(async move {
            let status = child.wait().await;
            tracing::info!(server_id, ?status, "LSP child process exited");
        });

        Ok(Self::from_stdio(spec.id.clone(), stdout, stdin))
    }

    /// Builds a client over arbitrary async reader/writer streams (used by both stdio and tests).
    pub fn from_stdio<R, W>(
        server_id: impl Into<String>,
        reader: R,
        mut writer: W,
    ) -> (Self, mpsc::UnboundedReceiver<LspEvent>)
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let server_id = server_id.into();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Value>();
        let (event_tx, event_rx) = mpsc::unbounded_channel::<LspEvent>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));

        // Writer task
        tokio::spawn(async move {
            while let Some(msg) = out_rx.recv().await {
                if let Err(err) = write_message(&mut writer, &msg).await {
                    tracing::warn!(%err, "failed to write message to LSP server");
                    break;
                }
            }
        });

        // Reader task
        let pending_reader = Arc::clone(&pending);
        let reply_tx = out_tx.clone();
        let sid = server_id.clone();
        tokio::spawn(async move {
            let mut buf_reader = BufReader::new(reader);
            loop {
                match read_message(&mut buf_reader).await {
                    Ok(Some(msg)) => {
                        handle_incoming(&sid, msg, &pending_reader, &reply_tx, &event_tx).await;
                    }
                    Ok(None) => break,
                    Err(err) => {
                        tracing::warn!(server_id = %sid, %err, "LSP read loop terminated");
                        break;
                    }
                }
            }

            let mut guard = pending_reader.lock().await;
            for (_, tx) in guard.drain() {
                let _ = tx.send(Err(LspError::ServerExited));
            }
            let _ = event_tx.send(LspEvent::ServerExited { server_id: sid });
        });

        let client = Self {
            server_id,
            next_id: AtomicI64::new(1),
            outbound: out_tx,
            pending,
        };
        (client, event_rx)
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value, LspError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);

        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        if self.outbound.send(msg).is_err() {
            self.pending.lock().await.remove(&id);
            return Err(LspError::ServerExited);
        }

        rx.await.map_err(|_| LspError::ResponseDropped)?
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<(), LspError> {
        let msg = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        self.outbound
            .send(msg)
            .map_err(|_| LspError::ServerExited)
    }

    pub async fn initialize(&self, root_uri: Option<&str>) -> Result<Value, LspError> {
        let params = json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "capabilities": {
                "textDocument": {
                    "synchronization": {
                        "didSave": true
                    },
                    "publishDiagnostics": {}
                }
            },
            "clientInfo": {
                "name": "QuarkCode",
                "version": env!("CARGO_PKG_VERSION")
            }
        });
        let result = self.request("initialize", params).await?;
        self.notify("initialized", json!({}))?;
        Ok(result)
    }

    /// Sends a spec-compliant `initialize` request (with proper JSON-RPC `id`)
    /// followed by `initialized` and `didOpen` in a background task.
    pub fn initialize_and_open_bg(
        &self,
        root_uri: Option<String>,
        uri: String,
        language_id: String,
        text: String,
    ) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let outbound = self.outbound.clone();
        let pending = Arc::clone(&self.pending);
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            pending.lock().await.insert(id, tx);
            let _ = outbound.send(json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "initialize",
                "params": {
                    "processId": std::process::id(),
                    "rootUri": root_uri,
                    "capabilities": {
                        "textDocument": {
                            "synchronization": { "didSave": true },
                            "publishDiagnostics": {}
                        }
                    },
                    "clientInfo": { "name": "QuarkCode", "version": env!("CARGO_PKG_VERSION") }
                }
            }));
            if rx.await.is_ok() {
                let _ = outbound.send(json!({
                    "jsonrpc": "2.0",
                    "method": "initialized",
                    "params": {}
                }));
                let _ = outbound.send(json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didOpen",
                    "params": {
                        "textDocument": {
                            "uri": uri,
                            "languageId": language_id,
                            "version": 0,
                            "text": text
                        }
                    }
                }));
            }
        });
    }

    pub fn did_open(
        &self,
        uri: &str,
        language_id: &str,
        version: u64,
        text: &str,
    ) -> Result<(), LspError> {
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": language_id,
                    "version": version,
                    "text": text,
                }
            }),
        )
    }

    pub fn did_change_full(&self, uri: &str, version: u64, text: &str) -> Result<(), LspError> {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": {
                    "uri": uri,
                    "version": version,
                },
                "contentChanges": [{ "text": text }]
            }),
        )
    }

    pub fn did_save(&self, uri: &str) -> Result<(), LspError> {
        self.notify(
            "textDocument/didSave",
            json!({ "textDocument": { "uri": uri } }),
        )
    }

    pub fn did_close(&self, uri: &str) -> Result<(), LspError> {
        self.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        )
    }

    pub async fn hover(&self, uri: &str, point: Point) -> Result<Value, LspError> {
        self.request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": point.line, "character": point.column }
            }),
        )
        .await
    }

    pub async fn completion(&self, uri: &str, point: Point) -> Result<Value, LspError> {
        self.request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": point.line, "character": point.column }
            }),
        )
        .await
    }

    pub async fn shutdown(&self) -> Result<(), LspError> {
        let _ = self.request("shutdown", Value::Null).await?;
        let _ = self.notify("exit", Value::Null);
        Ok(())
    }
}

async fn handle_incoming(
    server_id: &str,
    msg: Value,
    pending: &PendingMap,
    reply_tx: &mpsc::UnboundedSender<Value>,
    event_tx: &mpsc::UnboundedSender<LspEvent>,
) {
    let method = msg.get("method").and_then(Value::as_str);
    let id = msg.get("id").cloned();

    match (id, method) {
        // Response to a client request
        (Some(id_val), None) => {
            if let Some(id_num) = id_val.as_i64()
                && let Some(tx) = pending.lock().await.remove(&id_num)
            {
                if let Some(err) = msg.get("error") {
                    let code = err.get("code").and_then(Value::as_i64).unwrap_or(-1);
                    let message = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown error")
                        .to_string();
                    let _ = tx.send(Err(LspError::RpcError { code, message }));
                } else {
                    let result = msg.get("result").cloned().unwrap_or(Value::Null);
                    let _ = tx.send(Ok(result));
                }
            }
        }
        // Server-to-client request: reply with null so servers never deadlock waiting
        (Some(id_val), Some(m)) => {
            tracing::debug!(server_id, method = m, "responding null to server request");
            let _ = reply_tx.send(json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "result": Value::Null,
            }));
        }
        // Notification
        (None, Some("textDocument/publishDiagnostics")) => {
            if let Some(params) = msg.get("params").cloned()
                && let Ok(parsed) = serde_json::from_value::<PublishDiagnosticsParams>(params)
            {
                let uri = parsed.uri.as_str().to_string();
                let items = parsed
                    .diagnostics
                    .into_iter()
                    .map(|d| convert_diagnostic(&uri, d))
                    .collect();
                let _ = event_tx.send(LspEvent::Diagnostics { uri, items });
            }
        }
        (None, Some(m)) => {
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let _ = event_tx.send(LspEvent::Notification {
                method: m.to_string(),
                params,
            });
        }
        (None, None) => {}
    }
}

fn convert_diagnostic(uri: &str, d: lsp_types::Diagnostic) -> Diagnostic {
    let severity = match d.severity {
        Some(DiagnosticSeverity::ERROR) => Severity::Error,
        Some(DiagnosticSeverity::WARNING) => Severity::Warning,
        _ => Severity::Info,
    };
    Diagnostic {
        uri: uri.to_string(),
        range: Range::new(
            Point::new(d.range.start.line, d.range.start.character),
            Point::new(d.range.end.line, d.range.end.character),
        ),
        severity,
        message: d.message,
        source: d.source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[tokio::test]
    async fn client_initializes_and_receives_diagnostics() {
        let (client_read, mut server_write) = duplex(4096);
        let (mut server_read, client_write) = duplex(4096);

        // Mock LSP server task
        tokio::spawn(async move {
            let mut reader = BufReader::new(&mut server_read);
            let init_req = read_message(&mut reader).await.unwrap().unwrap();
            assert_eq!(init_req["method"], "initialize");
            let id = init_req["id"].as_i64().unwrap();

            write_message(
                &mut server_write,
                &json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "capabilities": { "hoverProvider": true } }
                }),
            )
            .await
            .unwrap();

            let initialized = read_message(&mut reader).await.unwrap().unwrap();
            assert_eq!(initialized["method"], "initialized");

            // Emit a diagnostic notification
            write_message(
                &mut server_write,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/publishDiagnostics",
                    "params": {
                        "uri": "file:///C:/demo/main.rs",
                        "diagnostics": [{
                            "range": {
                                "start": { "line": 2, "character": 4 },
                                "end": { "line": 2, "character": 10 }
                            },
                            "severity": 1,
                            "source": "mock-ra",
                            "message": "ожидается точка с запятой"
                        }]
                    }
                }),
            )
            .await
            .unwrap();

            let shutdown_req = read_message(&mut reader).await.unwrap().unwrap();
            assert_eq!(shutdown_req["method"], "shutdown");
            write_message(
                &mut server_write,
                &json!({
                    "jsonrpc": "2.0",
                    "id": shutdown_req["id"],
                    "result": null
                }),
            )
            .await
            .unwrap();
        });

        let (client, mut events) = LspClient::from_stdio("mock-ra", client_read, client_write);
        let init_res = client
            .initialize(Some("file:///C:/demo"))
            .await
            .unwrap();
        assert_eq!(init_res["capabilities"]["hoverProvider"], true);

        let ev = events.recv().await.unwrap();
        match ev {
            LspEvent::Diagnostics { uri, items } => {
                assert_eq!(uri, "file:///C:/demo/main.rs");
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].severity, Severity::Error);
                assert_eq!(items[0].message, "ожидается точка с запятой");
                assert_eq!(items[0].range.start, Point::new(2, 4));
            }
            other => panic!("expected diagnostics event, got {other:?}"),
        }

        client.shutdown().await.unwrap();
    }
}
