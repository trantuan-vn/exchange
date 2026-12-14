//! Sequencer command port. TLS with a client certificate. The only admitted
//! caller is `spiffe://<venue>/sa/edge-api` on `POST /internal/sequencer/commands`.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Extension, Json, State};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::Router;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper_util::rt::TokioIo;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::RootCertStore;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt as _;

use crate::edge;
use crate::errors::ExchangeError;
use crate::models::api::TradeRequest;
use crate::models::domain::{EngineRequest, OrderSource};
use crate::venue;
use crate::AppState;

const COMMAND_PATH: &str = "/internal/sequencer/commands";

#[derive(Clone)]
struct PeerSan(String);

pub fn server_certs_ready() -> bool {
    [
        "SEQUENCER_TLS_CERT",
        "SEQUENCER_TLS_KEY",
        "SEQUENCER_TLS_CLIENT_CA",
    ]
    .into_iter()
    .all(|key| {
        std::env::var(key)
            .ok()
            .is_some_and(|path| std::path::Path::new(&path).is_file())
    })
}

pub async fn serve(
    addr: std::net::SocketAddr,
    accepting: Arc<std::sync::atomic::AtomicBool>,
    state: AppState,
) -> anyhow::Result<()> {
    let acceptor = TlsAcceptor::from(Arc::new(server_config().map_err(anyhow::Error::msg)?));
    let app = Router::new()
        .route(COMMAND_PATH, post(commands))
        .with_state(state);
    loop {
        while !accepting.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let listener = tokio::net::TcpListener::bind(addr).await?;
        loop {
            if !accepting.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let accepted =
                tokio::time::timeout(Duration::from_millis(200), listener.accept()).await;
            let Ok(accepted) = accepted else {
                continue;
            };
            let (stream, _) = match accepted {
                Ok(pair) => pair,
                Err(error) => {
                    log::warn!("command accept: {error}");
                    continue;
                }
            };
            if !accepting.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let acceptor = acceptor.clone();
            let app = app.clone();
            tokio::spawn(async move {
                let mut tls = match acceptor.accept(stream).await {
                    Ok(tls) => tls,
                    Err(error) => {
                        log::warn!("command tls: {error}");
                        return;
                    }
                };
                let san = peer_spiffe(&tls);
                if !edge::allows_identity(venue::id(), san.as_deref()) {
                    let _ = write_status(&mut tls, 403, forbidden_body()).await;
                    return;
                }
                let io = TokioIo::new(tls);
                let svc = hyper::service::service_fn(move |req| {
                    let app = app.clone();
                    let san = san.clone();
                    async move { dispatch(app, san, req).await }
                });
                if let Err(error) = http1::Builder::new().serve_connection(io, svc).await {
                    log::warn!("command http: {error}");
                }
            });
        }
    }
}

fn server_config() -> Result<rustls::ServerConfig, String> {
    let certs = load_certs(&env_path("SEQUENCER_TLS_CERT")?)?;
    let key = load_key(&env_path("SEQUENCER_TLS_KEY")?)?;
    let cas = load_certs(&env_path("SEQUENCER_TLS_CLIENT_CA")?)?;
    let mut roots = RootCertStore::empty();
    for ca in cas {
        roots.add(ca).map_err(|error| error.to_string())?;
    }
    let verifier = rustls::server::WebPkiClientVerifier::builder(Arc::new(roots))
        .allow_unauthenticated()
        .build()
        .map_err(|error| error.to_string())?;
    rustls::ServerConfig::builder()
        .with_client_cert_verifier(verifier)
        .with_single_cert(certs, key)
        .map_err(|error| error.to_string())
}

async fn dispatch(
    app: Router,
    san: Option<String>,
    req: hyper::Request<Incoming>,
) -> Result<hyper::Response<Full<Bytes>>, std::convert::Infallible> {
    if req.method() != hyper::Method::POST || req.uri().path() != COMMAND_PATH {
        return Ok(http_status(403, forbidden_body()));
    }
    let Some(san) = san else {
        return Ok(http_status(403, forbidden_body()));
    };
    if !edge::allows_identity(venue::id(), Some(&san)) {
        return Ok(http_status(403, forbidden_body()));
    }
    let bytes = match req.into_body().collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => {
            return Ok(http_status(
                400,
                br#"{"error":"Invalid request","code":"INVALID_PARAMETER"}"#,
            ))
        }
    };
    let request = axum::http::Request::builder()
        .method("POST")
        .uri(COMMAND_PATH)
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(bytes))
        .unwrap();
    let response = app
        .layer(Extension(PeerSan(san)))
        .oneshot(request)
        .await
        .unwrap_or_else(|error| match error {});
    let (parts, body) = response.into_parts();
    let payload = body
        .collect()
        .await
        .map(|item| item.to_bytes())
        .unwrap_or_default();
    let mut out = hyper::Response::new(Full::new(payload));
    *out.status_mut() = hyper::StatusCode::from_u16(parts.status.as_u16())
        .unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    Ok(out)
}

async fn commands(
    State(state): State<AppState>,
    Extension(PeerSan(san)): Extension<PeerSan>,
    Json(body): Json<Value>,
) -> axum::response::Response {
    if !edge::allows_identity(venue::id(), Some(san.as_str())) {
        return ExchangeError::Forbidden.into_response();
    }
    if !state.accepting.load(std::sync::atomic::Ordering::SeqCst) {
        return ExchangeError::Internal("sequencer is not the holder".into()).into_response();
    }
    if body.get("type").and_then(|value| value.as_str()) == Some("drop_resting") {
        let market_id = body
            .get("market_id")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        let order_ids = body
            .get("order_ids")
            .and_then(|value| value.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str())
                    .filter_map(|item| uuid::Uuid::parse_str(item).ok())
                    .collect()
            })
            .unwrap_or_default();
        let _ = state
            .engine_tx
            .send(EngineRequest::DropResting {
                market_id,
                order_ids,
            })
            .await;
        return Json(serde_json::json!({})).into_response();
    }
    let request: TradeRequest = match serde_json::from_value(body.clone()) {
        Ok(request) => request,
        Err(_) => {
            return ExchangeError::InvalidParameter {
                message: "unrecognized trade command".into(),
            }
            .into_response();
        }
    };
    let Some(account_id) = request.account_id() else {
        return ExchangeError::InvalidParameter {
            message: "account_id is required".into(),
        }
        .into_response();
    };
    let source = body
        .get("source")
        .and_then(|value| value.as_str())
        .and_then(|value| value.parse().ok())
        .unwrap_or(OrderSource::Api);
    let ip = body
        .get("client_ip")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let device_id = body
        .get("device_id")
        .and_then(|value| value.as_str())
        .and_then(|value| uuid::Uuid::parse_str(value).ok());
    match crate::api::rest::trade::submit(&state, request, account_id, source, ip, device_id).await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(),
    }
}

pub async fn post_json(url: &str, body: &Value) -> Result<(u16, Value), String> {
    let payload = serde_json::to_vec(body).map_err(|error| error.to_string())?;
    let (tls, host, port, path) = parse_url(url)?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    let bytes = if tls {
        exchange_tls(&host, port, head.as_bytes(), &payload).await?
    } else {
        exchange_plain(&host, port, head.as_bytes(), &payload).await?
    };
    parse_response(&bytes)
}

fn parse_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let tls = if url.starts_with("https://") {
        true
    } else if url.starts_with("http://") {
        false
    } else {
        return Err("command url scheme".into());
    };
    let rest = url
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let (hostport, path) = match rest.split_once('/') {
        Some((hostport, path)) => (hostport, format!("/{path}")),
        None => (rest, COMMAND_PATH.to_string()),
    };
    if hostport.is_empty() {
        return Err("command url host".into());
    }
    let (host, port) = match hostport.split_once(':') {
        Some((host, port)) => (
            host.to_string(),
            port.parse::<u16>().map_err(|error| error.to_string())?,
        ),
        None => (hostport.to_string(), if tls { 443 } else { 80 }),
    };
    Ok((tls, host, port, path))
}

async fn exchange_plain(
    host: &str,
    port: u16,
    head: &[u8],
    payload: &[u8],
) -> Result<Vec<u8>, String> {
    let mut stream = TcpStream::connect((host, port))
        .await
        .map_err(|error| error.to_string())?;
    write_request(&mut stream, head, payload).await?;
    read_to_end(&mut stream).await
}

async fn exchange_tls(
    host: &str,
    port: u16,
    head: &[u8],
    payload: &[u8],
) -> Result<Vec<u8>, String> {
    let config = client_config()?;
    let name = ServerName::try_from(host.to_string()).map_err(|_| "server name".to_string())?;
    let stream = TcpStream::connect((host, port))
        .await
        .map_err(|error| error.to_string())?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    let mut tls = connector
        .connect(name, stream)
        .await
        .map_err(|error| error.to_string())?;
    write_request(&mut tls, head, payload).await?;
    read_to_end(&mut tls).await
}

fn client_config() -> Result<rustls::ClientConfig, String> {
    let certs = load_certs(&env_path("EDGE_CLIENT_CERT")?)?;
    let key = load_key(&env_path("EDGE_CLIENT_KEY")?)?;
    let cas = load_certs(&env_path("SEQUENCER_TLS_CA")?)?;
    let mut roots = RootCertStore::empty();
    for ca in cas {
        roots.add(ca).map_err(|error| error.to_string())?;
    }
    rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_client_auth_cert(certs, key)
        .map_err(|error| error.to_string())
}

async fn write_request(
    stream: &mut (impl AsyncWriteExt + Unpin),
    head: &[u8],
    payload: &[u8],
) -> Result<(), String> {
    stream
        .write_all(head)
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(payload)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

async fn read_to_end(stream: &mut (impl AsyncReadExt + Unpin)) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    stream
        .read_to_end(&mut buf)
        .await
        .map_err(|error| error.to_string())?;
    Ok(buf)
}

fn parse_response(bytes: &[u8]) -> Result<(u16, Value), String> {
    let text = String::from_utf8_lossy(bytes);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "command response".to_string())?;
    let status: u16 = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| "command status".to_string())?;
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(body).unwrap_or(Value::String(body.to_string()))
    };
    Ok((status, value))
}

fn peer_spiffe(stream: &tokio_rustls::server::TlsStream<TcpStream>) -> Option<String> {
    let (_, connection) = stream.get_ref();
    let certs = connection.peer_certificates()?;
    certs.iter().find_map(|cert| find_spiffe(cert.as_ref()))
}

fn find_spiffe(bytes: &[u8]) -> Option<String> {
    let needle = b"spiffe://";
    let start = bytes
        .windows(needle.len())
        .position(|window| window == needle)?;
    let rest = &bytes[start..];
    let end = rest
        .iter()
        .position(|byte| !is_san_byte(*byte))
        .unwrap_or(rest.len());
    let text = std::str::from_utf8(&rest[..end]).ok()?;
    Some(text.to_string())
}

fn is_san_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'/' | b'-' | b'_' | b'.')
}

fn env_path(key: &str) -> Result<String, String> {
    let path = std::env::var(key).map_err(|_| format!("missing {key}"))?;
    if !std::path::Path::new(&path).is_file() {
        return Err(format!("missing {key}"));
    }
    Ok(path)
}

fn load_certs(path: &str) -> Result<Vec<CertificateDer<'static>>, String> {
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut reader = std::io::BufReader::new(file);
    rustls_pemfile::certs(&mut reader)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

fn load_key(path: &str) -> Result<PrivateKeyDer<'static>, String> {
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut reader = std::io::BufReader::new(file);
    rustls_pemfile::private_key(&mut reader)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "missing private key".to_string())
}

fn forbidden_body() -> &'static [u8] {
    br#"{"error":"Forbidden","code":"FORBIDDEN"}"#
}

fn http_status(status: u16, body: &'static [u8]) -> hyper::Response<Full<Bytes>> {
    let mut response = hyper::Response::new(Full::new(Bytes::from_static(body)));
    *response.status_mut() =
        hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::FORBIDDEN);
    response.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    response
}

async fn write_status(
    stream: &mut tokio_rustls::server::TlsStream<TcpStream>,
    status: u16,
    body: &[u8],
) -> Result<(), String> {
    let head = format!(
        "HTTP/1.1 {status} Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(body)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}
