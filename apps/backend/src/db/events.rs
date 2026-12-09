use serde_json::Value;
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::{ExchangeError, Result};
use crate::models::domain::{CommandBody, CommandOrigin};

#[derive(Debug)]
pub struct StoredCommand {
    pub account_id: Uuid,
    pub request: CommandBody,
    pub outcome: Option<StoredOutcome>,
}

#[derive(Debug)]
pub struct StoredOutcome {
    pub state: String,
    pub http_status: u16,
    pub body: Value,
}

/// A `received` row with no terminal row, to replay on startup.
#[derive(Debug)]
pub struct DanglingCommand {
    pub command_id: Uuid,
    pub kind: String,
    pub account_id: Uuid,
    pub market_id: Option<String>,
    pub request: CommandBody,
    pub origin: CommandOrigin,
}

impl Db {
    pub async fn insert_received(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        kind: &str,
        request: &CommandBody,
        origin: &CommandOrigin,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO engine_events (command_id, account_id, market_id, kind, state, request, ip, device_id, source)
            VALUES ($1, $2, $3, $4, 'received', $5, $6, $7, $8)
            "#,
        )
        .bind(command_id)
        .bind(account_id)
        .bind(market_id)
        .bind(kind)
        .bind(serde_json::to_value(request).unwrap_or(Value::Null))
        .bind(origin.ip.as_deref())
        .bind(origin.device_id)
        .bind(origin.source.map(|source| source.as_str()))
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_terminal(
        tx: &mut Transaction<'_, Postgres>,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        kind: &str,
        state: &str,
        request: &CommandBody,
        http_status: u16,
        body: &Value,
        origin: &CommandOrigin,
    ) -> Result<()> {
        let result = serde_json::json!({
            "http_status": http_status,
            "body": body,
        });
        sqlx::query(
            r#"
            INSERT INTO engine_events (
                command_id, account_id, market_id, kind, state, request, result, ip, device_id, source
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            "#,
        )
        .bind(command_id)
        .bind(account_id)
        .bind(market_id)
        .bind(kind)
        .bind(state)
        .bind(serde_json::to_value(request).unwrap_or(Value::Null))
        .bind(result)
        .bind(origin.ip.as_deref())
        .bind(origin.device_id)
        .bind(origin.source.map(|source| source.as_str()))
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn load_command(&self, command_id: Uuid) -> Result<Option<StoredCommand>> {
        let rows = sqlx::query(
            r#"
            SELECT state, account_id, request, result
            FROM engine_events
            WHERE command_id = $1
            ORDER BY seq
            "#,
        )
        .bind(command_id)
        .fetch_all(&self.postgres)
        .await?;
        if rows.is_empty() {
            return Ok(None);
        }
        use sqlx::Row;
        let mut account_id = None;
        let mut request = None;
        let mut outcome = None;
        for row in rows {
            let state: String = row.get("state");
            account_id = Some(row.get("account_id"));
            request = Some(row.get("request"));
            if state == "committed" || state == "rejected" {
                let result: Value = row.get("result");
                let http_status = result
                    .get("http_status")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(500) as u16;
                let body = result.get("body").cloned().unwrap_or(Value::Null);
                outcome = Some(StoredOutcome {
                    state,
                    http_status,
                    body,
                });
            }
        }
        let request: Value = request.unwrap_or(Value::Null);
        let request: CommandBody =
            serde_json::from_value(request).map_err(|error| ExchangeError::InvalidParameter {
                message: error.to_string(),
            })?;
        Ok(Some(StoredCommand {
            account_id: account_id.unwrap(),
            request,
            outcome,
        }))
    }

    pub async fn dangling_received(&self) -> Result<Vec<DanglingCommand>> {
        use sqlx::Row;
        let rows = sqlx::query(
            r#"
            SELECT e.command_id, e.kind, e.account_id, e.market_id, e.request,
                   e.ip, e.device_id, e.source
            FROM engine_events e
            WHERE e.state = 'received'
              AND NOT EXISTS (
                SELECT 1 FROM engine_events t
                WHERE t.command_id = e.command_id
                  AND t.state IN ('committed', 'rejected')
              )
            ORDER BY e.seq
            "#,
        )
        .fetch_all(&self.postgres)
        .await?;
        let mut out = Vec::new();
        for row in rows {
            let request: Value = row.get("request");
            let request: CommandBody = serde_json::from_value(request).map_err(|error| {
                ExchangeError::InvalidParameter {
                    message: error.to_string(),
                }
            })?;
            let source: Option<String> = row.get("source");
            out.push(DanglingCommand {
                command_id: row.get("command_id"),
                kind: row.get("kind"),
                account_id: row.get("account_id"),
                market_id: row.get("market_id"),
                request,
                origin: CommandOrigin {
                    ip: row.get("ip"),
                    device_id: row.get("device_id"),
                    source: source.and_then(|value| value.parse().ok()),
                },
            });
        }
        Ok(out)
    }
}
