use crate::error::AppResult;
use crate::state::AppState;
use chrono::Utc;
use nexus_core::crypto::compute_audit_hash;
use nexus_core::models::{AuditLogDto, AuditVerifyResponse};
use sqlx::Row;

pub async fn record_audit(
    state: &AppState,
    actor_id: Option<i64>,
    actor_code: Option<&str>,
    source_ip: &str,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    old_json: Option<String>,
    new_json: Option<String>,
) -> AppResult<()> {
    let _guard = state.audit_lock.lock().await;
    let prev_hash: String = sqlx::query("SELECT row_hash FROM audit_logs ORDER BY id DESC LIMIT 1")
        .fetch_optional(&state.db)
        .await?
        .map(|r| r.get::<String, _>("row_hash"))
        .unwrap_or_else(|| "GENESIS".to_string());

    let timestamp_ms = Utc::now().timestamp_millis();
    let row_hash = compute_audit_hash(
        &prev_hash,
        timestamp_ms,
        actor_id,
        action,
        entity_type,
        entity_id,
        old_json.as_deref(),
        new_json.as_deref(),
    );

    sqlx::query(
        "INSERT INTO audit_logs (timestamp_ms, actor_id, actor_code, source_ip, action, entity_type, entity_id, old_json, new_json, prev_hash, row_hash)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(timestamp_ms)
    .bind(actor_id)
    .bind(actor_code)
    .bind(source_ip)
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(&old_json)
    .bind(&new_json)
    .bind(&prev_hash)
    .bind(&row_hash)
    .execute(&state.db)
    .await?;

    tracing::info!(
        "[AUDIT] actor={} ip={} action={} entity={}:{} old={} new={}",
        actor_code.unwrap_or("-"),
        source_ip,
        action,
        entity_type,
        entity_id,
        old_json.as_deref().unwrap_or("-"),
        new_json.as_deref().unwrap_or("-")
    );

    Ok(())
}

pub async fn list_audit_logs(state: &AppState, limit: i64) -> AppResult<Vec<AuditLogDto>> {
    let rows = sqlx::query(
        "SELECT id, timestamp_ms, actor_code, source_ip, action, entity_type, entity_id, old_json, new_json, prev_hash, row_hash
         FROM audit_logs ORDER BY id DESC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(&state.db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| AuditLogDto {
            id: r.get("id"),
            timestamp_ms: r.get("timestamp_ms"),
            actor_code: r.get("actor_code"),
            source_ip: r.get("source_ip"),
            action: r.get("action"),
            entity_type: r.get("entity_type"),
            entity_id: r.get("entity_id"),
            old_json: r.get("old_json"),
            new_json: r.get("new_json"),
            prev_hash: r.get("prev_hash"),
            row_hash: r.get("row_hash"),
        })
        .collect())
}

pub async fn verify_audit_chain(state: &AppState) -> AppResult<AuditVerifyResponse> {
    let rows = sqlx::query(
        "SELECT id, timestamp_ms, actor_id, action, entity_type, entity_id, old_json, new_json, prev_hash, row_hash
         FROM audit_logs ORDER BY id ASC",
    )
    .fetch_all(&state.db)
    .await?;

    let mut expected_prev = "GENESIS".to_string();
    let count = rows.len();

    for r in rows {
        let id: i64 = r.get("id");
        let timestamp_ms: i64 = r.get("timestamp_ms");
        let actor_id: Option<i64> = r.get("actor_id");
        let action: String = r.get("action");
        let entity_type: String = r.get("entity_type");
        let entity_id: String = r.get("entity_id");
        let old_json: Option<String> = r.get("old_json");
        let new_json: Option<String> = r.get("new_json");
        let prev_hash: String = r.get("prev_hash");
        let row_hash: String = r.get("row_hash");

        if prev_hash != expected_prev {
            return Ok(AuditVerifyResponse {
                valid: false,
                checked_rows: count,
                first_corrupted_id: Some(id),
            });
        }

        let recomputed = compute_audit_hash(
            &prev_hash,
            timestamp_ms,
            actor_id,
            &action,
            &entity_type,
            &entity_id,
            old_json.as_deref(),
            new_json.as_deref(),
        );

        if recomputed != row_hash {
            return Ok(AuditVerifyResponse {
                valid: false,
                checked_rows: count,
                first_corrupted_id: Some(id),
            });
        }
        expected_prev = row_hash;
    }

    Ok(AuditVerifyResponse {
        valid: true,
        checked_rows: count,
        first_corrupted_id: None,
    })
}
