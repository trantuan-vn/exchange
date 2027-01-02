//! Two staff sessions for one action. Seat 1 records the request. Seat 2 confirms.
//! The confirming session is `actor_b`. A client cannot name the other person.

use serde_json::Value;
use sqlx::Row;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::ops::StaffSession;

fn redact(mut payload: Value) -> Value {
    if let Some(map) = payload.as_object_mut() {
        map.remove("credential");
        map.remove("credential_sealed");
    }
    payload
}

fn comparable(payload: &Value) -> Value {
    let mut next = payload.clone();
    if let Some(map) = next.as_object_mut() {
        map.remove("credential");
        map.remove("credential_sealed");
        map.remove("credential_set");
    }
    next
}

pub async fn run<T, F, Fut>(
    db: &Db,
    session: &StaffSession,
    kind: &str,
    target: &str,
    role: &str,
    peer_role: &str,
    payload: &Value,
    reason: impl AsRef<str>,
    action: F,
) -> Result<T>
where
    F: FnOnce(DualSeat, Db) -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let pair = seat(
        db,
        session,
        kind,
        target,
        role,
        peer_role,
        payload,
        reason.as_ref(),
    )
    .await?;
    match action(pair, db.clone()).await {
        Ok(value) => {
            finish(db, kind, target, session.staff_id).await?;
            Ok(value)
        }
        Err(error) => {
            let _ = abandon(db, kind, target).await;
            Err(error)
        }
    }
}

#[derive(Clone)]
pub struct DualSeat {
    pub actor_a: Uuid,
    pub actor_b: Uuid,
    pub payload: Value,
}

pub async fn open_list(db: &Db, session: &StaffSession, kind: Option<&str>) -> Result<Vec<Value>> {
    let rows = sqlx::query(
        r#"
        SELECT id, kind, target_key, actor_a, reason, payload, role, peer_role, created_at
        FROM staff_dual_requests
        WHERE venue_id = $1 AND status = 'awaiting_second'
          AND ($2::text IS NULL OR kind = $2)
        ORDER BY created_at
        "#,
    )
    .bind(crate::venue::id())
    .bind(kind)
    .fetch_all(&db.postgres)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            let actor_a: Uuid = row.get("actor_a");
            let peer: String = row.get("peer_role");
            actor_a == session.staff_id || session.roles.iter().any(|have| have == &peer)
        })
        .map(|row| {
            serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "kind": row.get::<String, _>("kind"),
                "target": row.get::<String, _>("target_key"),
                "actor_a": row.get::<Uuid, _>("actor_a"),
                "reason": row.get::<String, _>("reason"),
                "payload": redact(row.get::<Value, _>("payload")),
                "role": row.get::<String, _>("role"),
                "peer_role": row.get::<String, _>("peer_role"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            })
        })
        .collect())
}

pub async fn pending(db: &Db, kind: &str, target: &str) -> Result<Option<Value>> {
    let row = sqlx::query(
        r#"
        SELECT id, kind, target_key, actor_a, reason, payload, created_at
        FROM staff_dual_requests
        WHERE venue_id = $1 AND kind = $2 AND target_key = $3 AND status = 'awaiting_second'
        "#,
    )
    .bind(crate::venue::id())
    .bind(kind)
    .bind(target)
    .fetch_optional(&db.postgres)
    .await?;
    Ok(row.map(|row| {
        serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "kind": row.get::<String, _>("kind"),
            "target": row.get::<String, _>("target_key"),
            "actor_a": row.get::<Uuid, _>("actor_a"),
            "reason": row.get::<String, _>("reason"),
            "payload": redact(row.get::<Value, _>("payload")),
            "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        })
    }))
}

/// Record seat 1, or return both actors when a different session confirms seat 2.
pub async fn seat(
    db: &Db,
    session: &StaffSession,
    kind: &str,
    target: &str,
    role: &str,
    peer_role: &str,
    payload: &Value,
    reason: impl AsRef<str>,
) -> Result<DualSeat> {
    if !session.may_approve {
        return Err(ExchangeError::RoleForbidden);
    }
    let reason = reason.as_ref().trim();
    if !reason.is_empty() {
        crate::kyc::validate_reason(reason)
            .map_err(|message| ExchangeError::InvalidParameter { message })?;
    }
    let mut tx = db.begin_transaction().await?;
    let open = sqlx::query(
        r#"
        SELECT id, actor_a, payload, reason, role, peer_role
        FROM staff_dual_requests
        WHERE venue_id = $1 AND kind = $2 AND target_key = $3 AND status = 'awaiting_second'
        FOR UPDATE
        "#,
    )
    .bind(crate::venue::id())
    .bind(kind)
    .bind(target)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(open) = open else {
        if !session.roles.iter().any(|have| have == role) {
            return Err(ExchangeError::RoleForbidden);
        }
        sqlx::query(
            r#"
            INSERT INTO staff_dual_requests (
                venue_id, kind, target_key, payload, reason, role, peer_role, actor_a, status
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'awaiting_second')
            "#,
        )
        .bind(crate::venue::id())
        .bind(kind)
        .bind(target)
        .bind(payload)
        .bind(reason)
        .bind(role)
        .bind(peer_role)
        .bind(session.staff_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Err(ExchangeError::ApprovalNeedsSecond);
    };
    let actor_a: Uuid = open.try_get("actor_a")?;
    if actor_a == session.staff_id {
        return Err(ExchangeError::SelfApproval);
    }
    let stored_peer: String = open.try_get("peer_role")?;
    if !session.roles.iter().any(|have| have == &stored_peer) {
        return Err(ExchangeError::RoleForbidden);
    }
    let stored_payload: Value = open.try_get("payload")?;
    let stored_reason: String = open.try_get("reason")?;
    if comparable(&stored_payload) != comparable(payload) || stored_reason != reason {
        return Err(ExchangeError::InvalidParameter {
            message: "second seat must confirm the same request".to_string(),
        });
    }
    let claimed = sqlx::query(
        r#"
        UPDATE staff_dual_requests
        SET actor_b = $2
        WHERE id = $1 AND status = 'awaiting_second' AND (actor_b IS NULL OR actor_b = $2)
        "#,
    )
    .bind(open.try_get::<Uuid, _>("id")?)
    .bind(session.staff_id)
    .execute(&mut *tx)
    .await?;
    if claimed.rows_affected() == 0 {
        return Err(ExchangeError::ApprovalNeedsSecond);
    }
    tx.commit().await?;
    Ok(DualSeat {
        actor_a,
        actor_b: session.staff_id,
        payload: stored_payload,
    })
}

pub async fn release(db: &Db, kind: &str, target: &str, actor_b: Uuid) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE staff_dual_requests
        SET actor_b = NULL
        WHERE venue_id = $1 AND kind = $2 AND target_key = $3
          AND status = 'awaiting_second' AND actor_b = $4
        "#,
    )
    .bind(crate::venue::id())
    .bind(kind)
    .bind(target)
    .bind(actor_b)
    .execute(&db.postgres)
    .await?;
    Ok(())
}

async fn abandon(db: &Db, kind: &str, target: &str) -> Result<()> {
    sqlx::query(
        r#"
        DELETE FROM staff_dual_requests
        WHERE venue_id = $1 AND kind = $2 AND target_key = $3 AND status = 'awaiting_second'
        "#,
    )
    .bind(crate::venue::id())
    .bind(kind)
    .bind(target)
    .execute(&db.postgres)
    .await?;
    Ok(())
}

pub async fn finish(db: &Db, kind: &str, target: &str, actor_b: Uuid) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE staff_dual_requests
        SET status = 'posted', actor_b = $4, posted_at = CURRENT_TIMESTAMP
        WHERE venue_id = $1 AND kind = $2 AND target_key = $3 AND status = 'awaiting_second'
        "#,
    )
    .bind(crate::venue::id())
    .bind(kind)
    .bind(target)
    .bind(actor_b)
    .execute(&db.postgres)
    .await?;
    Ok(())
}
