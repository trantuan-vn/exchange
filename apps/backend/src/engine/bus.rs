//! Post-commit publish. A failure is a metric. It does not undo the ledger.

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;

use crate::models::domain::EngineEvent;

pub async fn publish(body: &Value) -> Result<(), String> {
    let market = body
        .get("market_id")
        .and_then(|value| value.as_str())
        .unwrap_or("unknown");
    let subject = format!("market.{}", token(market));
    publish_subject(&subject, body).await
}

pub async fn publish_subject(subject: &str, body: &Value) -> Result<(), String> {
    let Ok(url) = std::env::var("NATS_URL") else {
        return Ok(());
    };
    if url.is_empty() {
        return Ok(());
    }
    let payload = serde_json::to_vec(body).map_err(|error| error.to_string())?;
    let addr = url.trim_start_matches("nats://");
    let mut stream = tokio::net::TcpStream::connect(addr)
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(b"CONNECT {\"verbose\":false,\"pedantic\":false}\r\n")
        .await
        .map_err(|error| error.to_string())?;
    let header = format!("PUB {subject} {}\r\n", payload.len());
    stream
        .write_all(header.as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(&payload)
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(b"\r\n")
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Fan an engine event onto the bus. `fail` skips the publish; the caller
/// already counted the post-commit metric.
pub async fn relay(event: &EngineEvent, fail: bool) {
    if fail {
        return;
    }
    let Ok(body) = serde_json::to_value(event) else {
        return;
    };
    let _ = publish_subject(&subject_for(event), &body).await;
}

pub fn subject_for(event: &EngineEvent) -> String {
    match event {
        EngineEvent::TradeExecuted { trade, .. } => format!("market.{}", token(&trade.market_id)),
        EngineEvent::OrderPlaced { order, .. } => format!("market.{}", token(&order.market_id)),
        EngineEvent::OrderbookSnapshot { orderbook } => {
            format!("market.{}", token(&orderbook.market_id))
        }
        EngineEvent::OrderCancelled { account_id, .. }
        | EngineEvent::TransferUpdated { account_id, .. } => format!("account.{account_id}"),
        EngineEvent::BalanceUpdated { balance } => format!("account.{}", balance.account_id),
    }
}

fn token(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

/// One pod-level subscription. Sockets do not open their own.
pub async fn follow(event_tx: broadcast::Sender<EngineEvent>) {
    let Ok(url) = std::env::var("NATS_URL") else {
        return;
    };
    if url.is_empty() {
        return;
    }
    loop {
        if let Err(error) = session(&url, &event_tx).await {
            log::warn!("bus follow: {error}");
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }
}

async fn session(url: &str, event_tx: &broadcast::Sender<EngineEvent>) -> Result<(), String> {
    let addr = url.trim_start_matches("nats://");
    let mut stream = tokio::net::TcpStream::connect(addr)
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(b"CONNECT {\"verbose\":false,\"pedantic\":false}\r\nSUB market.> 1\r\nSUB account.> 2\r\n")
        .await
        .map_err(|error| error.to_string())?;
    let mut buf = Vec::new();
    loop {
        let line = read_line(&mut stream, &mut buf).await?;
        if line.starts_with("PING") {
            stream
                .write_all(b"PONG\r\n")
                .await
                .map_err(|error| error.to_string())?;
            continue;
        }
        if !line.starts_with("MSG ") {
            continue;
        }
        let size: usize = line
            .split_whitespace()
            .next_back()
            .and_then(|value| value.parse().ok())
            .ok_or_else(|| "bus message size".to_string())?;
        let payload = read_exact(&mut stream, &mut buf, size).await?;
        let _ = read_line(&mut stream, &mut buf).await;
        if let Ok(event) = serde_json::from_slice::<EngineEvent>(&payload) {
            let _ = event_tx.send(event);
        }
    }
}

async fn read_line(
    stream: &mut tokio::net::TcpStream,
    buf: &mut Vec<u8>,
) -> Result<String, String> {
    loop {
        if let Some(pos) = buf.windows(2).position(|pair| pair == b"\r\n") {
            let line: Vec<u8> = buf.drain(..pos + 2).collect();
            return String::from_utf8(line[..line.len() - 2].to_vec())
                .map_err(|error| error.to_string());
        }
        let mut tmp = [0u8; 1024];
        let n = stream
            .read(&mut tmp)
            .await
            .map_err(|error| error.to_string())?;
        if n == 0 {
            return Err("bus closed".into());
        }
        buf.extend_from_slice(&tmp[..n]);
    }
}

async fn read_exact(
    stream: &mut tokio::net::TcpStream,
    buf: &mut Vec<u8>,
    size: usize,
) -> Result<Vec<u8>, String> {
    while buf.len() < size {
        let mut tmp = [0u8; 1024];
        let n = stream
            .read(&mut tmp)
            .await
            .map_err(|error| error.to_string())?;
        if n == 0 {
            return Err("bus closed".into());
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    Ok(buf.drain(..size).collect())
}
