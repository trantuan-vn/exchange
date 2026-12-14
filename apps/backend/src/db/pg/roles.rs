//! Primary roles for scale S4. `report` cannot CONNECT. History uses `replica_reader`.
//! Timeouts live on the roles: edge 2s, sequencer 5s.

use sqlx::PgPool;

const ROLES: [&str; 4] = ["edge", "sequencer", "report", "replica_reader"];

pub async fn ensure(pool: &PgPool) -> anyhow::Result<()> {
    for name in ROLES {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                .bind(name)
                .fetch_one(pool)
                .await?;
        if !exists {
            sqlx::query(&format!(
                "CREATE ROLE {name} NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE"
            ))
            .execute(pool)
            .await?;
        }
    }
    sqlx::query("ALTER ROLE edge SET statement_timeout = '2s'")
        .execute(pool)
        .await?;
    sqlx::query("ALTER ROLE sequencer SET statement_timeout = '5s'")
        .execute(pool)
        .await?;

    let database: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(pool)
        .await?;
    sqlx::query(&format!(
        "REVOKE CONNECT ON DATABASE \"{database}\" FROM PUBLIC"
    ))
    .execute(pool)
    .await?;
    sqlx::query(&format!(
        "REVOKE CONNECT ON DATABASE \"{database}\" FROM report"
    ))
    .execute(pool)
    .await?;

    let logins: Vec<String> = sqlx::query_scalar(
        "SELECT rolname FROM pg_roles WHERE rolcanlogin AND rolname <> 'report'",
    )
    .fetch_all(pool)
    .await?;
    for role in logins.into_iter().chain(
        ["edge", "sequencer", "replica_reader"]
            .into_iter()
            .map(str::to_string),
    ) {
        sqlx::query(&format!(
            "GRANT CONNECT ON DATABASE \"{database}\" TO \"{role}\""
        ))
        .execute(pool)
        .await?;
    }

    sqlx::query("GRANT USAGE ON SCHEMA public, archive TO edge, sequencer, replica_reader")
        .execute(pool)
        .await?;
    sqlx::query(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO edge, sequencer",
    )
    .execute(pool)
    .await?;
    sqlx::query("GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO edge, sequencer")
        .execute(pool)
        .await?;
    sqlx::query("GRANT SELECT ON ALL TABLES IN SCHEMA public TO replica_reader")
        .execute(pool)
        .await?;
    sqlx::query("GRANT SELECT ON ALL TABLES IN SCHEMA archive TO replica_reader")
        .execute(pool)
        .await?;
    sqlx::query("GRANT replica_reader TO edge")
        .execute(pool)
        .await?;
    sqlx::query("GRANT replica_reader TO CURRENT_USER")
        .execute(pool)
        .await?;
    Ok(())
}
