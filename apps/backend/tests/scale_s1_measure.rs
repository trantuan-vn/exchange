//! Single-process ceiling for scale step 1. Not part of `just test`.
//! Run: `cargo test -p backend --test scale_s1_measure -- --ignored --nocapture`

use std::time::Duration;

use exchange_test_utils::{helpers, TestServer};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
#[ignore = "single-process Docker ceiling; not the 50k cluster gate"]
async fn measure_one_process() {
    let server = TestServer::start()
        .await
        .expect("postgres and clickhouse containers");
    let market = helpers::create_market_with_tokens(&server.test_db, "BTC", "USDC")
        .await
        .expect("market");
    helpers::credit(
        &server.test_db.db,
        "scale-buyer",
        "USDC",
        10_000_000_000_000,
    )
    .await
    .expect("credit");
    helpers::credit(&server.test_db.db, "scale-buyer", "BTC", 1_000_000_000)
        .await
        .expect("credit base");
    let session = helpers::open_session(&server.test_db.db, "scale-buyer")
        .await
        .expect("session");
    let client = reqwest::Client::new();
    let market_id = market.id.clone();

    let reads = measure_reads(&client, &server.base_url, &market_id).await;
    let orders = measure_orders(&client, &server.base_url, &session.token, &market_id).await;
    let sockets = measure_sockets(&server.ws_url, &session.token, &market_id).await;

    let report = json!({
        "process": "one",
        "postgres": "docker",
        "clickhouse": "docker",
        "reads": reads,
        "orders": orders,
        "websockets": sockets,
    });
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scale-s1.json");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, serde_json::to_vec_pretty(&report).unwrap()).expect("write report");
    println!("SCALE_S1 {}", report);
    assert!(
        reads["ok"].as_u64().unwrap_or(0) > 0,
        "reads produced no success"
    );
    assert!(
        orders["ok"].as_u64().unwrap_or(0) > 0,
        "orders produced no success: {orders}"
    );
    assert!(
        sockets["open"].as_u64().unwrap_or(0) > 0,
        "no websocket stayed open"
    );
}

async fn measure_reads(client: &reqwest::Client, base: &str, market_id: &str) -> Value {
    let started = Instant::now();
    let deadline = started + Duration::from_secs(5);
    let mut latencies = Vec::new();
    let mut ok = 0u64;
    let mut err = 0u64;
    let mut tasks = Vec::new();
    for id in 0..16 {
        let client = client.clone();
        let base = base.to_string();
        let market_id = market_id.to_string();
        tasks.push(tokio::spawn(async move {
            let mut local_ok = 0u64;
            let mut local_err = 0u64;
            let mut local_lat = Vec::new();
            while Instant::now() < deadline {
                let call = Instant::now();
                let result = match id % 4 {
                    0 => client.get(format!("{base}/api/health")).send().await,
                    1 => client.get(format!("{base}/api/venue")).send().await,
                    2 => client.get(format!("{base}/api/fees")).send().await,
                    _ => {
                        client
                            .post(format!("{base}/api/info"))
                            .json(&json!({"type": "market_details", "market_id": market_id}))
                            .send()
                            .await
                    }
                };
                let elapsed = call.elapsed().as_secs_f64() * 1000.0;
                match result {
                    Ok(response) if response.status().is_success() => {
                        local_ok += 1;
                        local_lat.push(elapsed);
                    }
                    _ => local_err += 1,
                }
            }
            (local_ok, local_err, local_lat)
        }));
    }
    for task in tasks {
        let (local_ok, local_err, local_lat) = task.await.unwrap();
        ok += local_ok;
        err += local_err;
        latencies.extend(local_lat);
    }
    let seconds = started.elapsed().as_secs_f64().max(0.001);
    json!({
        "seconds": round3(seconds),
        "ok": ok,
        "error": err,
        "rps": round3(ok as f64 / seconds),
        "p99_ms": round3(percentile(&mut latencies, 0.99)),
    })
}

async fn measure_orders(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    market_id: &str,
) -> Value {
    let started = Instant::now();
    let deadline = started + Duration::from_secs(5);
    let mut latencies = Vec::new();
    let mut ok = 0u64;
    let mut err = 0u64;
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let client = client.clone();
        let base = base.to_string();
        let token = token.to_string();
        let market_id = market_id.to_string();
        tasks.push(tokio::spawn(async move {
            let mut local_ok = 0u64;
            let mut local_err = 0u64;
            let mut local_lat = Vec::new();
            while Instant::now() < deadline {
                let command_id = uuid::Uuid::new_v4();
                let call = Instant::now();
                let placed = client
                    .post(format!("{base}/api/trade"))
                    .bearer_auth(&token)
                    .json(&json!({
                        "type": "place_order",
                        "command_id": command_id,
                        "market_id": market_id,
                        "side": "buy",
                        "order_type": "limit",
                        "price": "50000000000",
                        "size": "1000000"
                    }))
                    .send()
                    .await;
                let elapsed = call.elapsed().as_secs_f64() * 1000.0;
                let order_id = match placed {
                    Ok(response) if response.status().is_success() => {
                        local_ok += 1;
                        local_lat.push(elapsed);
                        response.json::<Value>().await.ok().and_then(|body| {
                            body.get("order")
                                .and_then(|order| order.get("id"))
                                .and_then(Value::as_str)
                                .map(str::to_string)
                        })
                    }
                    _ => {
                        local_err += 1;
                        None
                    }
                };
                if let Some(order_id) = order_id {
                    let call = Instant::now();
                    let cancelled = client
                        .post(format!("{base}/api/trade"))
                        .bearer_auth(&token)
                        .json(&json!({
                            "type": "cancel_order",
                            "command_id": uuid::Uuid::new_v4(),
                            "order_id": order_id
                        }))
                        .send()
                        .await;
                    let elapsed = call.elapsed().as_secs_f64() * 1000.0;
                    match cancelled {
                        Ok(response) if response.status().is_success() => {
                            local_ok += 1;
                            local_lat.push(elapsed);
                        }
                        _ => local_err += 1,
                    }
                }
            }
            (local_ok, local_err, local_lat)
        }));
    }
    for task in tasks {
        let (local_ok, local_err, local_lat) = task.await.unwrap();
        ok += local_ok;
        err += local_err;
        latencies.extend(local_lat);
    }
    let seconds = started.elapsed().as_secs_f64().max(0.001);
    json!({
        "seconds": round3(seconds),
        "ok": ok,
        "error": err,
        "rps": round3((ok as f64) / seconds),
        "p99_ms": round3(percentile(&mut latencies, 0.99)),
    })
}

async fn measure_sockets(ws_url: &str, token: &str, market_id: &str) -> Value {
    let mut open = 0u64;
    let mut failed_at = None;
    let steps = [200u64, 800, 2000];
    let mut held: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    for target in steps {
        while open < target {
            match connect_socket(ws_url, token, market_id).await {
                Ok(task) => {
                    held.push(task);
                    open += 1;
                }
                Err(_) => {
                    failed_at = Some(open + 1);
                    break;
                }
            }
        }
        if failed_at.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    json!({
        "open": open,
        "failed_at": failed_at,
        "held_without_failure": failed_at.is_none(),
        "stopped_at": steps.last().copied(),
    })
}

async fn connect_socket(
    ws_url: &str,
    token: &str,
    market_id: &str,
) -> anyhow::Result<tokio::task::JoinHandle<()>> {
    let (mut socket, _) = tokio::time::timeout(
        Duration::from_secs(2),
        tokio_tungstenite::connect_async(ws_url),
    )
    .await??;
    let auth = json!({"type": "auth", "token": token}).to_string();
    let book =
        json!({"type": "subscribe", "channel": "orderbook", "market_id": market_id}).to_string();
    let orders = json!({"type": "subscribe", "channel": "user_orders"}).to_string();
    socket.send(Message::Text(auth.into())).await?;
    socket.send(Message::Text(book.into())).await?;
    socket.send(Message::Text(orders.into())).await?;
    let task = tokio::spawn(async move {
        let (write, mut read) = socket.split();
        let _write = write;
        while read.next().await.is_some() {}
    });
    Ok(task)
}

fn percentile(samples: &mut [f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    let index = ((samples.len() - 1) as f64 * p).round() as usize;
    samples[index.min(samples.len() - 1)]
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}
