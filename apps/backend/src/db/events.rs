use serde_json::Value;
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::{ExchangeError, Result};
use crate::models::domain::CommandBody;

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

impl Db {
    pub async fn insert_received(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        kind: &str,
        request: &CommandBody,
        ip: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO engine_events (command_id, account_id, market_id, kind, state, request, ip)
            VALUES ($1, $2, $3, $4, 'received', $5, $6)
            "#,
        )
        .bind(command_id)
        .bind(account_id)
        .bind(market_id)
        .bind(kind)
        .bind(serde_json::to_value(request).unwrap_or(Value::Null))
        .bind(ip)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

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
        ip: Option<&str>,
    ) -> Result<()> {
        let result = serde_json::json!({
            "http_status": http_status,
            "body": body,
        });
        sqlx::query(
            r#"
            INSERT INTO engine_events (
                command_id, account_id, market_id, kind, state, request, result, ip
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(command_id)
        .bind(account_id)
        .bind(market_id)
        .bind(kind)
        .bind(state)
        .bind(serde_json::to_value(request).unwrap_or(Value::Null))
        .bind(result)
        .bind(ip)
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
        let request: CommandBody = serde_json::from_value(request).map_err(|error| ExchangeError::InvalidParameter {
            message: error.to_string(),
        })?;
        Ok(Some(StoredCommand {
            account_id: account_id.unwrap(),
            request,
            outcome,
        }))
    }

    pub async fn dangling_received(&self) -> Result<Vec<(Uuid, String, Uuid, Option<String>, CommandBody)>> {
        use sqlx::Row;
        let rows = sqlx::query(
            r#"
            SELECT e.command_id, e.kind, e.account_id, e.market_id, e.request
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
            out.push((
                row.get("command_id"),
                row.get("kind"),
                row.get("account_id"),
                row.get("market_id"),
                request,
            ));
        }
        Ok(out)
    }
}
