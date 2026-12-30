use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::LspError;

/// Writes a single JSON-RPC message framed with `Content-Length`.
pub async fn write_message<W: AsyncWrite + Unpin>(
    writer: &mut W,
    message: &Value,
) -> Result<(), LspError> {
    let body = serde_json::to_vec(message)?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).await?;
    writer.write_all(&body).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads a single JSON-RPC message framed with `Content-Length`.
/// Returns `Ok(None)` on clean EOF before any header bytes are read.
pub async fn read_message<R: AsyncBufRead + Unpin>(
    reader: &mut R,
) -> Result<Option<Value>, LspError> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line).await?;
        if bytes == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err(LspError::Protocol(
                "unexpected EOF while reading headers".to_string(),
            ));
        }

        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            break;
        }
        saw_any_header = true;

        if let Some((name, value)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            let parsed = value.trim().parse::<usize>().map_err(|_| {
                LspError::Protocol(format!("invalid Content-Length value: '{value}'"))
            })?;
            content_length = Some(parsed);
        }
    }

    let len = content_length
        .ok_or_else(|| LspError::Protocol("missing Content-Length header".to_string()))?;

    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    let value = serde_json::from_slice::<Value>(&body)?;
    Ok(Some(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{BufReader, duplex};

    #[tokio::test]
    async fn framing_roundtrip_with_utf8() {
        let (mut client, server) = duplex(1024);
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "message": "Привет, LSP!" }
        });

        write_message(&mut client, &payload).await.unwrap();
        drop(client);

        let mut reader = BufReader::new(server);
        let decoded = read_message(&mut reader).await.unwrap().unwrap();
        assert_eq!(decoded, payload);
        assert!(read_message(&mut reader).await.unwrap().is_none());
    }
}
