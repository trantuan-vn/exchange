//! Append-only security audit. Requires Docker.
//! `cargo test -p backend --test security_audit_tests`

use backend::assurance;
use backend::db::Db;
use exchange_test_utils::db::TestDb;

#[tokio::test]
async fn security_audit_is_append_only_and_erase_needs_two_staff() {
    let test_db = TestDb::setup().await.expect("postgres");
    let db: Db = test_db.db.clone();
    let staff_a = db
        .insert_staff_member("vn", "An", None)
        .await
        .expect("staff a");
    let staff_b = db
        .insert_staff_member("vn", "Binh", None)
        .await
        .expect("staff b");
    assurance::insert_row(
        &db.postgres,
        "approval",
        "withdrawal_approve",
        "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
        "approved",
        Some(&staff_a.to_string()),
    )
    .await
    .expect("insert");

    let id: i64 =
        sqlx::query_scalar("SELECT id FROM security_audit WHERE action = 'withdrawal_approve'")
            .fetch_one(&db.postgres)
            .await
            .expect("id");

    let updated = sqlx::query("UPDATE security_audit SET result = 'tampered' WHERE id = $1")
        .bind(id)
        .execute(&db.postgres)
        .await
        .unwrap_err();
    assert!(updated.to_string().contains("SECURITY_AUDIT_IMMUTABLE"));

    let deleted = sqlx::query("DELETE FROM security_audit WHERE id = $1")
        .bind(id)
        .execute(&db.postgres)
        .await
        .unwrap_err();
    assert!(deleted.to_string().contains("SECURITY_AUDIT_IMMUTABLE"));

    let same = sqlx::query("SELECT security_audit_erase($1, $2, $2)")
        .bind(id)
        .bind(staff_a)
        .execute(&db.postgres)
        .await
        .unwrap_err();
    assert!(same.to_string().contains("SECURITY_AUDIT_DUAL_CONTROL"));

    let leaked = sqlx::query(
        "INSERT INTO security_audit (source, action, subject, result, detail)
         VALUES ('vault', 'secret_read', 'kv/cex', 'ok', '{\"password\":\"x\"}')",
    )
    .execute(&db.postgres)
    .await
    .unwrap_err();
    assert!(leaked.to_string().contains("SECURITY_AUDIT_REJECTED"));

    sqlx::query("SELECT security_audit_erase($1, $2, $3)")
        .bind(id)
        .bind(staff_a)
        .bind(staff_b)
        .execute(&db.postgres)
        .await
        .expect("dual erase");

    let left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM security_audit WHERE action = 'withdrawal_approve'",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    assert_eq!(left, 0);
    let erasure: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM security_audit WHERE action = 'audit_erasure'")
            .fetch_one(&db.postgres)
            .await
            .unwrap();
    assert_eq!(erasure, 1);
    let erasure_id: i64 =
        sqlx::query_scalar("SELECT id FROM security_audit WHERE action = 'audit_erasure'")
            .fetch_one(&db.postgres)
            .await
            .unwrap();
    let again = sqlx::query("SELECT security_audit_erase($1, $2, $3)")
        .bind(erasure_id)
        .bind(staff_a)
        .bind(staff_b)
        .execute(&db.postgres)
        .await
        .unwrap_err();
    assert!(again.to_string().contains("SECURITY_AUDIT_DUAL_CONTROL"));
}
