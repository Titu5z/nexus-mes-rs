use crate::audit::record_audit;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::services::{ai_service, erp_backup_service, quality_service};
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::Response,
    Json,
};
use nexus_core::models::{
    AiChatRequest, AiChatResponse, AiConfigDto, AiPatchProposalDto, ApproveFaiRequest,
    BackupInfoDto, ClientUpdateManifestDto, CompetencyDto, ErpSyncStatusDto, FaiRecordDto,
    LotTraceResultDto, ToolingItemDto, UiThemeConfigDto, UpsertCompetencyRequest, WsEvent,
};
use nexus_core::themes::{normalize_theme_key, DEFAULT_UI_THEME_KEY};
use nexus_core::permissions::{
    PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES, PERM_ERP_MANAGE_WORKORDERS,
    PERM_STATS_VIEW_PLANT, PERM_USERS_VIEW,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::path::PathBuf;

// --- BACKUP & ERP WATCH FOLDER ---

pub async fn list_backups(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<BackupInfoDto>>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    Ok(Json(erp_backup_service::list_backups(&state).await?))
}

pub async fn run_backup(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<BackupInfoDto>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    Ok(Json(
        erp_backup_service::run_sqlite_backup_now(
            &state,
            Some(user.operator_id),
            Some(&user.code),
            &user.source_ip,
        )
        .await?,
    ))
}

#[derive(Deserialize)]
pub struct ErpConfigBody {
    pub watch_enabled: bool,
    pub inbox_dir: Option<String>,
    pub outbox_dir: Option<String>,
}

pub async fn get_erp_sync(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<ErpSyncStatusDto>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    Ok(Json(erp_backup_service::get_erp_status(&state).await?))
}

pub async fn update_erp_config(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ErpConfigBody>,
) -> AppResult<Json<ErpSyncStatusDto>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let mut pairs = vec![(
        "erp_watch_enabled",
        if body.watch_enabled { "true" } else { "false" }.to_string(),
    )];
    if let Some(inb) = body.inbox_dir.filter(|s| !s.trim().is_empty()) {
        pairs.push(("erp_inbox_dir", inb));
    }
    if let Some(outb) = body.outbox_dir.filter(|s| !s.trim().is_empty()) {
        pairs.push(("erp_outbox_dir", outb));
    }
    for (k, v) in pairs {
        sqlx::query(
            "INSERT INTO system_settings (key, value) VALUES (?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(k)
        .bind(v)
        .execute(&state.db)
        .await?;
    }
    Ok(Json(erp_backup_service::get_erp_status(&state).await?))
}

pub async fn run_erp_sync(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<ErpSyncStatusDto>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    Ok(Json(
        erp_backup_service::run_erp_watch_cycle(&state, &user.code).await?,
    ))
}

// --- MEO FAI, LOT TRACEABILITY, TOOLING & COMPETENCIES ---

#[derive(Deserialize)]
pub struct FaiFilter {
    pub operation_id: Option<i64>,
}

pub async fn list_fai(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(q): Query<FaiFilter>,
) -> AppResult<Json<Vec<FaiRecordDto>>> {
    Ok(Json(quality_service::list_fai(&state, q.operation_id).await?))
}

pub async fn approve_fai(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ApproveFaiRequest>,
) -> AppResult<Json<FaiRecordDto>> {
    Ok(Json(quality_service::approve_fai(&state, &user, req).await?))
}

#[derive(Deserialize)]
pub struct TraceFilter {
    pub q: String,
}

pub async fn trace_lot(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(f): Query<TraceFilter>,
) -> AppResult<Json<LotTraceResultDto>> {
    Ok(Json(quality_service::trace_lot_or_gyr(&state, &f.q).await?))
}

pub async fn list_tooling(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<ToolingItemDto>>> {
    Ok(Json(quality_service::list_tooling(&state).await?))
}

pub async fn upsert_tooling(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ToolingItemDto>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_STATS_VIEW_PLANT])?;
    sqlx::query(
        "INSERT INTO tooling_items (tool_code, name, workstation_code, calibration_due, max_cycles, current_cycles, status, active)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(tool_code) DO UPDATE SET
           name = excluded.name,
           workstation_code = excluded.workstation_code,
           calibration_due = excluded.calibration_due,
           max_cycles = excluded.max_cycles,
           current_cycles = excluded.current_cycles,
           status = excluded.status,
           active = excluded.active",
    )
    .bind(body.tool_code.trim())
    .bind(body.name.trim())
    .bind(&body.workstation_code)
    .bind(&body.calibration_due)
    .bind(body.max_cycles)
    .bind(body.current_cycles)
    .bind(&body.status)
    .bind(if body.active { 1 } else { 0 })
    .execute(&state.db)
    .await?;
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "TOOLING_UPSERT",
        "tooling_items",
        &body.tool_code,
        None,
        serde_json::to_string(&body).ok(),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn delete_tooling(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_STATS_VIEW_PLANT])?;
    sqlx::query("DELETE FROM tooling_items WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "action": "deleted" })))
}

pub async fn list_competencies(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<CompetencyDto>>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES, PERM_USERS_VIEW, PERM_STATS_VIEW_PLANT])?;
    Ok(Json(quality_service::list_competencies(&state).await?))
}

pub async fn upsert_competency(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<UpsertCompetencyRequest>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES, PERM_STATS_VIEW_PLANT])?;
    quality_service::upsert_competency(&state, user.operator_id, &user.code, &user.source_ip, req)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn delete_competency(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES, PERM_STATS_VIEW_PLANT])?;
    sqlx::query("DELETE FROM operator_competencies WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "action": "deleted" })))
}

#[derive(Deserialize)]
pub struct DowntimeApproveBody {
    pub approval_status: String, // "APPROVED" | "REJECTED"
}

pub async fn approve_downtime(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Json(body): Json<DowntimeApproveBody>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_STATS_VIEW_PLANT])?;
    sqlx::query("UPDATE downtime_logs SET approval_status = ?, approved_by = ? WHERE id = ?")
        .bind(&body.approval_status)
        .bind(&user.code)
        .bind(id)
        .execute(&state.db)
        .await?;
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "DOWNTIME_APPROVAL",
        "downtime_logs",
        &id.to_string(),
        None,
        Some(format!(r#"{{"status":"{}"}}"#, body.approval_status)),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

// --- LAN CLIENT AUTO-UPDATER ---

pub async fn update_manifest() -> Json<ClientUpdateManifestDto> {
    Json(ai_service::get_update_manifest())
}

pub async fn download_client_exe() -> AppResult<Response> {
    let exe_path = PathBuf::from("updates/nexus-client.exe");
    if !exe_path.exists() {
        return Err(AppError::NotFound(
            "Nincs letölthető frissítés (updates/nexus-client.exe).".into(),
        ));
    }
    let bytes = std::fs::read(&exe_path)
        .map_err(|e| AppError::Internal(format!("Kliens fájl olvasási hiba: {e}")))?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"nexus-client.exe\"",
        )
        .body(axum::body::Body::from(bytes))
        .unwrap())
}

#[derive(Deserialize)]
pub struct PublishUpdateBody {
    pub exe_path: Option<String>,
    pub version: Option<String>,
    pub release_notes: Option<String>,
}

pub async fn publish_update(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PublishUpdateBody>,
) -> AppResult<Json<ClientUpdateManifestDto>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let src = if let Some(p) = body.exe_path.filter(|s| !s.trim().is_empty()) {
        PathBuf::from(p)
    } else {
        let local_next = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("nexus-client.exe")))
            .filter(|p| p.exists());
        local_next.unwrap_or_else(|| PathBuf::from("target/release/nexus-client.exe"))
    };
    let manifest = ai_service::publish_client_binary(
        &state,
        &src,
        body.version.as_deref().unwrap_or("3.0.1-lan"),
        body.release_notes
            .as_deref()
            .unwrap_or("Helyi hálózati manuális/admin kliens frissítés"),
    )?;
    Ok(Json(manifest))
}

pub async fn rollback_update(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<ClientUpdateManifestDto>> {
    Ok(Json(ai_service::rollback_client_update(&state, &user).await?))
}

// --- AI KONZOL & DEV-AI ---

pub async fn get_ai_config(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<AiConfigDto>> {
    let reveal = user.has_perm(PERM_ADMIN_FULL_SYSTEM);
    Ok(Json(ai_service::get_ai_config(&state, reveal).await?))
}

pub async fn put_ai_config(
    State(state): State<AppState>,
    user: AuthUser,
    Json(cfg): Json<AiConfigDto>,
) -> AppResult<Json<Value>> {
    ai_service::save_ai_config(&state, &user, cfg).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn ai_chat(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<AiChatRequest>,
) -> AppResult<Json<AiChatResponse>> {
    Ok(Json(ai_service::chat_with_ai(&state, &user, req).await?))
}

pub async fn list_ai_proposals(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<AiPatchProposalDto>>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    Ok(Json(ai_service::list_proposals(&state).await?))
}

pub async fn build_ai_proposal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<AiPatchProposalDto>> {
    Ok(Json(
        ai_service::verify_and_build_proposal(&state, &user, id).await?,
    ))
}

pub async fn deploy_ai_proposal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<ClientUpdateManifestDto>> {
    Ok(Json(ai_service::deploy_proposal(&state, &user, id).await?))
}

pub async fn list_ai_history(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<Value>>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_STATS_VIEW_PLANT])?;
    let rows = if user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        sqlx::query("SELECT id, actor_code, provider, prompt, response, created_at FROM ai_chat_logs ORDER BY id DESC LIMIT 40")
            .fetch_all(&state.db)
            .await?
    } else {
        sqlx::query("SELECT id, actor_code, provider, prompt, response, created_at FROM ai_chat_logs WHERE actor_code = ? ORDER BY id DESC LIMIT 40")
            .bind(&user.code)
            .fetch_all(&state.db)
            .await?
    };
    Ok(Json(
        rows.into_iter()
            .map(|r| {
                json!({
                    "id": r.get::<i64, _>("id"),
                    "actor_code": r.get::<String, _>("actor_code"),
                    "provider": r.get::<String, _>("provider"),
                    "prompt": r.get::<String, _>("prompt"),
                    "response": r.get::<String, _>("response"),
                    "created_at": r.get::<String, _>("created_at"),
                })
            })
            .collect(),
    ))
}

// --- ALAPÉRTELMEZETT UI TÉMA SÉMA ---

pub async fn get_default_ui_theme(State(state): State<AppState>) -> AppResult<Json<UiThemeConfigDto>> {
    let raw = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'default_ui_theme'",
    )
    .fetch_optional(&state.db)
    .await?
    .unwrap_or_else(|| DEFAULT_UI_THEME_KEY.to_string());
    Ok(Json(UiThemeConfigDto {
        default_theme_key: normalize_theme_key(&raw).to_string(),
    }))
}

pub async fn put_default_ui_theme(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UiThemeConfigDto>,
) -> AppResult<Json<UiThemeConfigDto>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let norm = normalize_theme_key(&body.default_theme_key).to_string();
    sqlx::query(
        "INSERT INTO system_settings (key, value) VALUES ('default_ui_theme', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(&norm)
    .execute(&state.db)
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "UI".into(),
        action: format!("UI_THEME_CHANGED:{norm}"),
    });

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "UI_THEME_DEFAULT_SET",
        "system_settings",
        "default_ui_theme",
        None,
        Some(format!(r#"{{"default_theme_key":"{norm}"}}"#)),
    )
    .await?;

    Ok(Json(UiThemeConfigDto {
        default_theme_key: norm,
    }))
}
