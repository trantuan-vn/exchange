//! Six surveillance patterns. The scan reads committed rows and the broadcast book, never the matcher lock.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use sha2::{Digest, Sha256};
use sqlx::Row;
use uuid::Uuid;

use crate::api::book_cache::BookCache;
use crate::custody::beneficiary;
use crate::db::Db;
use crate::errors::Result;
use crate::venue;

use super::raised;

#[derive(Debug, Clone)]
struct Params {
    enabled: bool,
    wash_window_seconds: i32,
    cancel_window_seconds: i32,
    cancel_min_count: i32,
    cancel_ratio_bps: i32,
    cancel_move_bps: i32,
    push_window_seconds: i32,
    push_min_prints: i32,
    push_max_print_quote: u128,
    push_band_bps: i32,
    risky_window_seconds: i32,
    shared_window_seconds: i32,
    shared_min_accounts: i32,
    pass_window_seconds: i32,
    pass_near_bps: i32,
    house_share_bps: i32,
    house_window_seconds: i32,
    scan_interval_seconds: i32,
}

pub async fn run(db: Db, books: BookCache) {
    loop {
        let wait = match load_params(&db).await {
            Ok(Some(params)) if params.enabled && venue::is_vn() => {
                let _ = scan(&db, &books).await;
                let _ = refresh_metrics(&db).await;
                params.scan_interval_seconds.max(1) as u64
            }
            _ => 60,
        };
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

pub async fn scan(db: &Db, books: &BookCache) -> Result<usize> {
    let Some(params) = load_params(db).await? else {
        return Ok(0);
    };
    if !params.enabled {
        return Ok(0);
    }
    let mut created = 0;
    created += wash(db, &params).await?;
    created += cancel_burst(db, &params).await?;
    created += price_push(db, books, &params).await?;
    created += risky_withdraw(db, &params).await?;
    created += shared_device(db, &params).await?;
    created += pass_through(db, &params).await?;
    created += house_dominance(db, &params).await?;
    Ok(created)
}

pub async fn dispose(
    db: &Db,
    alert_id: Uuid,
    outcome: &str,
    note: &str,
    actor: Uuid,
) -> Result<()> {
    sqlx::query("SELECT surveillance_dispose($1, $2, $3, $4)")
        .bind(alert_id)
        .bind(outcome)
        .bind(note)
        .bind(actor)
        .execute(&db.postgres)
        .await
        .map_err(raised)?;
    Ok(())
}

pub async fn refresh_metrics(db: &Db) -> Result<()> {
    let rows = sqlx::query(
        "SELECT a.rule, COUNT(*)::bigint AS n
         FROM surveillance_alerts a
         WHERE a.venue_id = $1
           AND NOT EXISTS (SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id)
         GROUP BY a.rule",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let counts: Vec<(String, i64)> = rows
        .iter()
        .map(|row| (row.get("rule"), row.get("n")))
        .collect();
    let due = sqlx::query(
        "SELECT i.id, EXTRACT(EPOCH FROM (i.opened_at + INTERVAL '24 hours' - CURRENT_TIMESTAMP)) AS seconds
         FROM incidents i
         WHERE i.venue_id = $1 AND i.customer_impact AND i.level IN ('S1', 'S2')
           AND NOT EXISTS (
               SELECT 1 FROM disclosures d WHERE d.incident_id = i.id AND d.published_at IS NOT NULL
           )
           AND NOT EXISTS (
               SELECT 1 FROM incident_events e WHERE e.incident_id = i.id AND e.kind = 'below_threshold'
           )",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let dues: Vec<(String, f64)> = due
        .iter()
        .map(|row| {
            let id: Uuid = row.get("id");
            let seconds: f64 = row.try_get("seconds").unwrap_or(0.0);
            (id.to_string(), seconds)
        })
        .collect();
    crate::metrics::set_ops_gauges(&counts, &dues);
    Ok(())
}

async fn load_params(db: &Db) -> Result<Option<Params>> {
    let row = sqlx::query(
        "SELECT enabled, wash_window_seconds, cancel_window_seconds, cancel_min_count,
                cancel_ratio_bps, cancel_move_bps, push_window_seconds, push_min_prints,
                push_max_print_quote::text AS push_max, push_band_bps, risky_window_seconds,
                shared_window_seconds, shared_min_accounts, pass_window_seconds, pass_near_bps,
                house_share_bps, house_window_seconds, scan_interval_seconds
         FROM surveillance_parameters
         WHERE venue_id = $1 AND effective_at <= CURRENT_TIMESTAMP
         ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(Params {
        enabled: row.get("enabled"),
        wash_window_seconds: row.get("wash_window_seconds"),
        cancel_window_seconds: row.get("cancel_window_seconds"),
        cancel_min_count: row.get("cancel_min_count"),
        cancel_ratio_bps: row.get("cancel_ratio_bps"),
        cancel_move_bps: row.get("cancel_move_bps"),
        push_window_seconds: row.get("push_window_seconds"),
        push_min_prints: row.get("push_min_prints"),
        push_max_print_quote: row.get::<String, _>("push_max").parse().unwrap_or(0),
        push_band_bps: row.get("push_band_bps"),
        risky_window_seconds: row.get("risky_window_seconds"),
        shared_window_seconds: row.get("shared_window_seconds"),
        shared_min_accounts: row.get("shared_min_accounts"),
        pass_window_seconds: row.get("pass_window_seconds"),
        pass_near_bps: row.get("pass_near_bps"),
        house_share_bps: row.get("house_share_bps"),
        house_window_seconds: row.get("house_window_seconds"),
        scan_interval_seconds: row.get("scan_interval_seconds"),
    }))
}

fn bucket(window_seconds: i32) -> DateTime<Utc> {
    let window = i64::from(window_seconds.max(1));
    let now = Utc::now().timestamp();
    let start = now - now.rem_euclid(window);
    Utc.timestamp_opt(start, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

fn since(window_seconds: i32) -> DateTime<Utc> {
    Utc::now() - chrono::Duration::seconds(i64::from(window_seconds))
}

fn subject_key(ids: &[Uuid]) -> Vec<u8> {
    let mut ids = ids.to_vec();
    ids.sort();
    let mut hasher = Sha256::new();
    for id in ids {
        hasher.update(id.as_bytes());
    }
    hasher.finalize().to_vec()
}

async fn insert_alert(
    db: &Db,
    rule: &str,
    ids: &[Uuid],
    window_start: DateTime<Utc>,
    detail: serde_json::Value,
) -> Result<bool> {
    if ids.is_empty() {
        return Ok(false);
    }
    let inserted = sqlx::query(
        "INSERT INTO surveillance_alerts (venue_id, rule, subject_key, window_start, detail)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (venue_id, rule, subject_key, window_start) DO NOTHING",
    )
    .bind(venue::id())
    .bind(rule)
    .bind(subject_key(ids))
    .bind(window_start)
    .bind(detail)
    .execute(&db.postgres)
    .await?;
    Ok(inserted.rows_affected() > 0)
}

async fn house_dominance(db: &Db, params: &Params) -> Result<usize> {
    let window = bucket(params.house_window_seconds);
    let row = sqlx::query(
        "SELECT
            COALESCE(SUM(t.quote_amount) FILTER (
                WHERE (ba.kind = 'house') <> (sa.kind = 'house')
            ), 0)::text AS mixed,
            COALESCE(SUM(t.quote_amount), 0)::text AS total,
            (SELECT id FROM accounts WHERE venue_id = $1 AND kind = 'house' LIMIT 1) AS house_id
         FROM trades t
         JOIN accounts ba ON ba.id = t.buyer_account_id
         JOIN accounts sa ON sa.id = t.seller_account_id
         WHERE t.timestamp >= $2 AND ba.venue_id = $1",
    )
    .bind(venue::id())
    .bind(since(params.house_window_seconds))
    .fetch_one(&db.postgres)
    .await?;
    let mixed: i128 = row.get::<String, _>("mixed").parse().unwrap_or(0);
    let total: i128 = row.get::<String, _>("total").parse().unwrap_or(0);
    if total <= 0 || mixed * 10_000 / total < i128::from(params.house_share_bps) {
        return Ok(0);
    }
    let Some(house_id) = row.get::<Option<Uuid>, _>("house_id") else {
        return Ok(0);
    };
    let created = insert_alert(
        db,
        "house_dominance",
        &[house_id],
        window,
        serde_json::json!({ "share_bps": mixed * 10_000 / total }),
    )
    .await?;
    Ok(usize::from(created))
}

async fn wash(db: &Db, params: &Params) -> Result<usize> {
    let start = since(params.wash_window_seconds);
    let window = bucket(params.wash_window_seconds);
    let rows = sqlx::query(
        "SELECT t.id, t.buyer_account_id, t.seller_account_id,
                bo.client_ip AS buyer_ip, so.client_ip AS seller_ip
         FROM trades t
         JOIN orders bo ON bo.id = t.buyer_order_id
         JOIN orders so ON so.id = t.seller_order_id
         JOIN markets m ON m.id = t.market_id
         WHERE m.venue_id = $1 AND t.timestamp >= $2",
    )
    .bind(venue::id())
    .bind(start)
    .fetch_all(&db.postgres)
    .await?;
    let mut n = 0;
    for row in &rows {
        let buyer: Uuid = row.get("buyer_account_id");
        let seller: Uuid = row.get("seller_account_id");
        let buyer_ip: Option<String> = row.get("buyer_ip");
        let seller_ip: Option<String> = row.get("seller_ip");
        let same_ip = buyer_ip.is_some() && buyer_ip == seller_ip;
        let same_ua: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM devices a JOIN devices b ON a.ua_hash = b.ua_hash
                WHERE a.account_id = $1 AND b.account_id = $2
            )",
        )
        .bind(buyer)
        .bind(seller)
        .fetch_one(&db.postgres)
        .await?;
        if same_ip || same_ua {
            let id: Uuid = row.get("id");
            if insert_alert(
                db,
                "wash",
                &[buyer, seller],
                window,
                serde_json::json!({ "count": 1, "trade_ids": [id] }),
            )
            .await?
            {
                n += 1;
            }
        }
    }
    n += wash_loop(db, &rows, window).await?;
    Ok(n)
}

async fn wash_loop(
    db: &Db,
    rows: &[sqlx::postgres::PgRow],
    window: DateTime<Utc>,
) -> Result<usize> {
    let mut n = 0;
    for left in rows {
        for right in rows {
            let a: Uuid = left.get("buyer_account_id");
            let mid_left: Uuid = left.get("seller_account_id");
            let mid_right: Uuid = right.get("buyer_account_id");
            let c: Uuid = right.get("seller_account_id");
            if mid_left != mid_right || a == c {
                continue;
            }
            let shared: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM account_match_keys x JOIN account_match_keys y
                      ON x.owner_hmac = y.owner_hmac
                    WHERE x.account_id = $1 AND y.account_id = $2
                )",
            )
            .bind(a)
            .bind(c)
            .fetch_one(&db.postgres)
            .await?;
            if shared {
                let left_id: Uuid = left.get("id");
                let right_id: Uuid = right.get("id");
                if insert_alert(
                    db,
                    "wash",
                    &[a, c],
                    window,
                    serde_json::json!({ "count": 2, "trade_ids": [left_id, right_id] }),
                )
                .await?
                {
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}

async fn cancel_burst(db: &Db, params: &Params) -> Result<usize> {
    let start = since(params.cancel_window_seconds);
    let window = bucket(params.cancel_window_seconds);
    let rows = sqlx::query(
        "SELECT o.account_id, o.market_id, o.side::text AS side,
                COUNT(*) FILTER (WHERE o.status = 'cancelled') AS cancels,
                COUNT(*) FILTER (WHERE o.status <> 'cancelled') AS places
         FROM orders o
         JOIN markets m ON m.id = o.market_id
         WHERE m.venue_id = $1 AND o.created_at >= $2
         GROUP BY o.account_id, o.market_id, o.side",
    )
    .bind(venue::id())
    .bind(start)
    .fetch_all(&db.postgres)
    .await?;
    let mut n = 0;
    for row in rows {
        let cancels: i64 = row.get("cancels");
        let places: i64 = row.get("places");
        if cancels < i64::from(params.cancel_min_count) {
            continue;
        }
        if cancels * 10_000 < (cancels + places) * i64::from(params.cancel_ratio_bps) {
            continue;
        }
        let market_id: String = row.get("market_id");
        let side: String = row.get("side");
        let prices = sqlx::query(
            "SELECT price::text AS price FROM trades
             WHERE market_id = $1 AND timestamp >= $2
             ORDER BY timestamp ASC, id ASC",
        )
        .bind(&market_id)
        .bind(start)
        .fetch_all(&db.postgres)
        .await?;
        if prices.len() < 2 {
            continue;
        }
        let first: u128 = prices.first().unwrap().get::<String, _>("price").parse()?;
        let last: u128 = prices.last().unwrap().get::<String, _>("price").parse()?;
        if first == 0 {
            continue;
        }
        let move_bps = (last.abs_diff(first) * 10_000) / first;
        let favorable = (side == "buy" && last > first) || (side == "sell" && last < first);
        if !favorable || move_bps < params.cancel_move_bps as u128 {
            continue;
        }
        let account: Uuid = row.get("account_id");
        if insert_alert(
            db,
            "cancel_burst",
            &[account],
            window,
            serde_json::json!({ "count": cancels, "market_id": market_id }),
        )
        .await?
        {
            n += 1;
        }
    }
    Ok(n)
}

async fn price_push(db: &Db, books: &BookCache, params: &Params) -> Result<usize> {
    let start = since(params.push_window_seconds);
    let window = bucket(params.push_window_seconds);
    let rows = sqlx::query(
        "SELECT CASE WHEN t.side = 'buy' THEN t.buyer_account_id ELSE t.seller_account_id END AS taker,
                t.market_id, t.side::text AS side, t.quote_amount::text AS quote, t.price::text AS price, t.id
         FROM trades t JOIN markets m ON m.id = t.market_id
         WHERE m.venue_id = $1 AND t.timestamp >= $2
         ORDER BY t.timestamp, t.id",
    )
    .bind(venue::id())
    .bind(start)
    .fetch_all(&db.postgres)
    .await?;
    let mut groups: HashMap<(Uuid, String, String), Vec<(u128, u128, Uuid)>> = HashMap::new();
    for row in rows {
        let taker: Uuid = row.get("taker");
        let market: String = row.get("market_id");
        let side: String = row.get("side");
        let quote: u128 = row.get::<String, _>("quote").parse()?;
        let price: u128 = row.get::<String, _>("price").parse()?;
        let id: Uuid = row.get("id");
        groups
            .entry((taker, market, side))
            .or_default()
            .push((quote, price, id));
    }
    let mut n = 0;
    for ((taker, market, side), prints) in groups {
        if prints.len() < params.push_min_prints as usize {
            continue;
        }
        if prints
            .iter()
            .any(|(quote, _, _)| *quote > params.push_max_print_quote)
        {
            continue;
        }
        let first = prints.first().map(|(_, price, _)| *price).unwrap_or(0);
        let last = prints.last().map(|(_, price, _)| *price).unwrap_or(0);
        if first == 0 {
            continue;
        }
        let move_bps = (last.abs_diff(first) * 10_000) / first;
        if move_bps < params.push_band_bps as u128 {
            continue;
        }
        let book = books.get(&market).await;
        let opposite_empty = match book {
            None => true,
            Some(snapshot) => {
                let levels = if side == "buy" {
                    &snapshot.asks
                } else {
                    &snapshot.bids
                };
                levels.first().map(|level| level.size).unwrap_or(0) == 0
            }
        };
        if !opposite_empty {
            continue;
        }
        let ids: Vec<Uuid> = prints.iter().map(|(_, _, id)| *id).collect();
        if insert_alert(
            db,
            "price_push",
            &[taker],
            window,
            serde_json::json!({ "count": prints.len(), "trade_ids": ids, "market_id": market }),
        )
        .await?
        {
            n += 1;
        }
    }
    Ok(n)
}

async fn risky_withdraw(db: &Db, params: &Params) -> Result<usize> {
    let window = bucket(params.risky_window_seconds);
    let rows = sqlx::query(
        "SELECT w.id, w.account_id, w.token_ticker, ct.tx_hash
         FROM withdrawal_requests w
         JOIN ledger_entries le ON le.owner_account_id = w.account_id
           AND le.business_code = 'deposit_credit'
           AND le.created_at <= w.created_at
           AND le.created_at >= w.created_at - make_interval(secs => $2)
         JOIN chain_transfers ct ON ct.id = le.chain_transfer_id
         WHERE w.venue_id = $1 AND w.status <> 'requested'",
    )
    .bind(venue::id())
    .bind(params.risky_window_seconds)
    .fetch_all(&db.postgres)
    .await?;
    let mut n = 0;
    for row in rows {
        let tx_hash: String = row.get("tx_hash");
        let token: String = row.get("token_ticker");
        let address: Option<String> = sqlx::query_scalar(
            "SELECT counterparty_address FROM chain_observations
             WHERE tx_hash = $1 AND token_ticker = $2 AND counterparty_address IS NOT NULL
             ORDER BY id DESC LIMIT 1",
        )
        .bind(&tx_hash)
        .bind(&token)
        .fetch_optional(&db.postgres)
        .await?;
        let Some(address) = address else {
            continue;
        };
        let any_case = crate::custody::adapter::ignores_case(db, &token, &address).await?;
        let outcome: Option<String> = sqlx::query_scalar(
            "SELECT outcome::text FROM address_screenings
             WHERE venue_id = $1 AND token_ticker = $2
               AND (address = $3 OR ($4 AND lower(address) = lower($3)))
             ORDER BY at DESC LIMIT 1",
        )
        .bind(venue::id())
        .bind(&token)
        .bind(&address)
        .bind(any_case)
        .fetch_optional(&db.postgres)
        .await?;
        let Some(outcome) = outcome else {
            continue;
        };
        if !matches!(
            outcome.as_str(),
            "hit_sanctions" | "hit_pep" | "inconclusive"
        ) {
            continue;
        }
        let account: Uuid = row.get("account_id");
        let withdrawal: Uuid = row.get("id");
        let hash = hex::encode(Sha256::digest(address.as_bytes()));
        if insert_alert(
            db,
            "risky_withdraw",
            &[account],
            window,
            serde_json::json!({
                "count": 1,
                "withdrawal_ids": [withdrawal],
                "address_sha256": hash
            }),
        )
        .await?
        {
            n += 1;
        }
        if outcome == "hit_sanctions" {
            let status: String =
                sqlx::query_scalar("SELECT status::text FROM accounts WHERE id = $1")
                    .bind(account)
                    .fetch_one(&db.postgres)
                    .await?;
            if status == "approved" {
                let system: Uuid = sqlx::query_scalar(
                    "SELECT id FROM staff_members WHERE venue_id = $1 AND is_system",
                )
                .bind(venue::id())
                .fetch_one(&db.postgres)
                .await?;
                let _ = db
                    .apply_account_status(
                        account,
                        crate::models::domain::AccountStatus::Restricted,
                        system,
                        Some("surveillance_sanctions"),
                    )
                    .await;
            }
        }
    }
    Ok(n)
}

async fn shared_device(db: &Db, params: &Params) -> Result<usize> {
    let start = since(params.shared_window_seconds);
    let window = bucket(params.shared_window_seconds);
    let mut n = 0;
    let devices = sqlx::query(
        "SELECT d.ua_hash, array_agg(DISTINCT d.account_id) AS accounts
         FROM devices d JOIN accounts a ON a.id = d.account_id
         WHERE a.venue_id = $1 AND d.last_seen_at >= $2
         GROUP BY d.ua_hash
         HAVING COUNT(DISTINCT d.account_id) >= $3",
    )
    .bind(venue::id())
    .bind(start)
    .bind(params.shared_min_accounts)
    .fetch_all(&db.postgres)
    .await?;
    for row in devices {
        let accounts: Vec<Uuid> = row.get("accounts");
        if insert_alert(
            db,
            "shared_device",
            &accounts,
            window,
            serde_json::json!({ "count": accounts.len() }),
        )
        .await?
        {
            n += 1;
        }
    }
    let ips = sqlx::query(
        "SELECT s.ip, array_agg(DISTINCT s.account_id) AS accounts
         FROM sessions s JOIN accounts a ON a.id = s.account_id
         WHERE a.venue_id = $1 AND s.created_at >= $2 AND s.ip IS NOT NULL
         GROUP BY s.ip
         HAVING COUNT(DISTINCT s.account_id) >= $3",
    )
    .bind(venue::id())
    .bind(start)
    .bind(params.shared_min_accounts)
    .fetch_all(&db.postgres)
    .await?;
    for row in ips {
        let accounts: Vec<Uuid> = row.get("accounts");
        if insert_alert(
            db,
            "shared_device",
            &accounts,
            window,
            serde_json::json!({ "count": accounts.len() }),
        )
        .await?
        {
            n += 1;
        }
    }
    Ok(n)
}

async fn pass_through(db: &Db, params: &Params) -> Result<usize> {
    let start = since(params.pass_window_seconds);
    let window = bucket(params.pass_window_seconds);
    let rows = sqlx::query(
        "SELECT w.account_id, w.id, w.token_ticker, w.amount::text AS amount
         FROM withdrawal_requests w
         WHERE w.venue_id = $1 AND w.created_at >= $2
           AND EXISTS (
               SELECT 1 FROM ledger_entries le
               WHERE le.owner_account_id = w.account_id
                 AND le.business_code = 'deposit_credit'
                 AND le.created_at >= $2
           )
           AND NOT EXISTS (
               SELECT 1 FROM trades t
               WHERE (t.buyer_account_id = w.account_id OR t.seller_account_id = w.account_id)
                 AND t.timestamp >= $2
           )",
    )
    .bind(venue::id())
    .bind(start)
    .fetch_all(&db.postgres)
    .await?;
    let mut n = 0;
    for row in rows {
        let token: String = row.get("token_ticker");
        let amount: u128 = row.get::<String, _>("amount").parse()?;
        let valuation = beneficiary::valuation(&db.postgres, venue::id(), &token, amount).await?;
        if valuation.missing_price {
            continue;
        }
        let (Some(value), Some(threshold)) = (valuation.value_vnd, valuation.threshold_vnd) else {
            continue;
        };
        let floor = threshold * params.pass_near_bps as u128 / 10_000;
        if value >= floor && value < threshold {
            let account: Uuid = row.get("account_id");
            let id: Uuid = row.get("id");
            if insert_alert(
                db,
                "pass_through",
                &[account],
                window,
                serde_json::json!({ "count": 1, "withdrawal_ids": [id] }),
            )
            .await?
            {
                n += 1;
            }
        }
    }
    Ok(n)
}
