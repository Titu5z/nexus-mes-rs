use crate::audit::record_audit;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::services::printer_service::{
    build_job_label_zpl, build_pallet_label_zpl, probe_printer_tcp, send_zpl_to_network_printer,
};
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::Response,
    Json,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::{DateTime, Utc};
use nexus_core::models::{
    CommentDto, DrawingDto, InventoryLotDto, LowStockAlertDto, PrintLabelRequest,
    PrintPalletLabelRequest, PrinterDto, SharedBrowseResponseDto, SharedDrawingEntryDto,
    SharedDrawingsConfigDto, TaktProposalDto, TicketDto, WsEvent,
};
use nexus_core::permissions::{
    PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS, PERM_INV_STOCK_MOVE,
    PERM_MES_PRINT_LABEL, PERM_MES_VIEW_DRAWINGS_DOCS, PERM_TAKT_APPROVE, PERM_TICKET_CREATE,
    PERM_TICKET_MANAGE,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::fs;
use std::path::{Path as FsPath, PathBuf};

// --- TAKT PROPOSALS ---

pub async fn list_takt_proposals(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<TaktProposalDto>>> {
    let rows = sqlx::query(
        "SELECT id, operation_template_key, item_code, op_number, op_name, proposal_kind,
                configured_sec, learned_sec, deviation_percent, sample_count, status,
                decided_by, decision_note, created_at, decided_at
         FROM takt_proposals ORDER BY CASE status WHEN 'PENDING_APPROVAL' THEN 0 ELSE 1 END, id DESC LIMIT 100",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let c_str: String = r.get("created_at");
                let d_str: Option<String> = r.get("decided_at");
                TaktProposalDto {
                    id: r.get("id"),
                    operation_template_key: r.get("operation_template_key"),
                    item_code: r.get("item_code"),
                    op_number: r.get("op_number"),
                    op_name: r.get("op_name"),
                    proposal_kind: r.get("proposal_kind"),
                    configured_sec: r.get("configured_sec"),
                    learned_sec: r.get("learned_sec"),
                    deviation_percent: r.get("deviation_percent"),
                    sample_count: r.get("sample_count"),
                    status: r.get("status"),
                    decided_by: r.get("decided_by"),
                    decision_note: r.get("decision_note"),
                    created_at: DateTime::parse_from_rfc3339(&c_str)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    decided_at: d_str.and_then(|s| {
                        DateTime::parse_from_rfc3339(&s)
                            .ok()
                            .map(|d| d.with_timezone(&Utc))
                    }),
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct TaktDecisionBody {
    pub note: Option<String>,
}

pub async fn approve_takt_proposal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    body: Option<Json<TaktDecisionBody>>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_TAKT_APPROVE)?;
    let row = sqlx::query(
        "SELECT item_code, op_number, proposal_kind, configured_sec, learned_sec, status
         FROM takt_proposals WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Taktidő javaslat nem található".into()))?;

    let status: String = row.get("status");
    if status != "PENDING_APPROVAL" {
        return Err(AppError::Conflict("Ez a javaslat már el lett bírálva.".into()));
    }

    let item_code: String = row.get("item_code");
    let op_num: i32 = row.get("op_number");
    let kind: String = row.get("proposal_kind");
    let old_val: f64 = row.get("configured_sec");
    let new_val: f64 = row.get("learned_sec");
    let note = body.and_then(|b| b.0.note);
    let now = Utc::now().to_rfc3339();

    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE takt_proposals SET status = 'APPROVED', decided_by = ?, decision_note = ?, decided_at = ? WHERE id = ?",
    )
    .bind(&user.code)
    .bind(&note)
    .bind(&now)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    if kind == "SMED_SETUP" {
        sqlx::query(
            "UPDATE operations SET planned_setup_sec = ?
             WHERE op_number = ? AND status != 'C' AND gyr_id IN (SELECT gyr_id FROM work_orders WHERE item_code = ?)",
        )
        .bind(new_val)
        .bind(op_num)
        .bind(&item_code)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE operations SET std_time_sec_per_unit = ?
             WHERE op_number = ? AND status != 'C' AND gyr_id IN (SELECT gyr_id FROM work_orders WHERE item_code = ?)",
        )
        .bind(new_val)
        .bind(op_num)
        .bind(&item_code)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "TAKT_APPROVE",
        "takt_proposals",
        &id.to_string(),
        Some(format!(r#"{{"configured_sec":{old_val}}}"#)),
        Some(format!(r#"{{"learned_sec":{new_val},"kind":"{kind}"}}"#)),
    )
    .await?;

    Ok(Json(json!({ "status": "APPROVED", "new_sec": new_val })))
}

pub async fn reject_takt_proposal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    body: Option<Json<TaktDecisionBody>>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_TAKT_APPROVE)?;
    let note = body.and_then(|b| b.0.note);
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE takt_proposals SET status = 'REJECTED', decided_by = ?, decision_note = ?, decided_at = ?
         WHERE id = ? AND status = 'PENDING_APPROVAL'",
    )
    .bind(&user.code)
    .bind(&note)
    .bind(&now)
    .bind(id)
    .execute(&state.db)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::Conflict("A javaslat nem található vagy már elbírálva.".into()));
    }

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "TAKT_REJECT",
        "takt_proposals",
        &id.to_string(),
        None,
        note.as_ref().map(|n| format!(r#"{{"note":"{n}"}}"#)),
    )
    .await?;

    Ok(Json(json!({ "status": "REJECTED" })))
}

// --- TICKETS ---

pub async fn list_tickets(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<TicketDto>>> {
    let rows = sqlx::query(
        "SELECT id, title, description_enc, category, priority, status, workstation_code, machine_code,
                operation_id, downtime_log_id, reporter_code, assignee_code, mttr_seconds, created_at, resolved_at, closed_at
         FROM tickets ORDER BY CASE status WHEN 'CLOSED' THEN 2 WHEN 'RESOLVED' THEN 1 ELSE 0 END, id DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let desc_enc: String = r.get("description_enc");
                let description = state.vault.decrypt(&desc_enc).unwrap_or_default();
                let c_str: String = r.get("created_at");
                let r_str: Option<String> = r.get("resolved_at");
                let cl_str: Option<String> = r.get("closed_at");
                TicketDto {
                    id: r.get("id"),
                    title: r.get("title"),
                    description,
                    category: r.get("category"),
                    priority: r.get("priority"),
                    status: r.get("status"),
                    workstation_code: r.get("workstation_code"),
                    machine_code: r.get("machine_code"),
                    operation_id: r.get("operation_id"),
                    downtime_log_id: r.get("downtime_log_id"),
                    reporter_code: r.get("reporter_code"),
                    assignee_code: r.get("assignee_code"),
                    mttr_seconds: r.get("mttr_seconds"),
                    created_at: DateTime::parse_from_rfc3339(&c_str)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    resolved_at: r_str.and_then(|s| {
                        DateTime::parse_from_rfc3339(&s)
                            .ok()
                            .map(|d| d.with_timezone(&Utc))
                    }),
                    closed_at: cl_str.and_then(|s| {
                        DateTime::parse_from_rfc3339(&s)
                            .ok()
                            .map(|d| d.with_timezone(&Utc))
                    }),
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct CreateTicketBody {
    pub title: String,
    pub description: String,
    pub category: String,
    pub priority: String,
    pub workstation_code: Option<String>,
    pub machine_code: Option<String>,
    pub operation_id: Option<i64>,
    pub downtime_log_id: Option<i64>,
}

pub async fn create_ticket(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateTicketBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_TICKET_CREATE)?;
    let desc_enc = state
        .vault
        .encrypt(&body.description)
        .map_err(AppError::Internal)?;
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "INSERT INTO tickets (title, description_enc, category, priority, status, workstation_code, machine_code, operation_id, downtime_log_id, reporter_code, created_at)
         VALUES (?, ?, ?, ?, 'OPEN', ?, ?, ?, ?, ?, ?)",
    )
    .bind(&body.title)
    .bind(desc_enc)
    .bind(&body.category)
    .bind(&body.priority)
    .bind(&body.workstation_code)
    .bind(&body.machine_code)
    .bind(body.operation_id)
    .bind(body.downtime_log_id)
    .bind(&user.code)
    .bind(&now)
    .execute(&state.db)
    .await?;

    let tid = res.last_insert_rowid();
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "TICKET_CREATE",
        "tickets",
        &tid.to_string(),
        None,
        Some(format!(r#"{{"title":"{}","priority":"{}"}}"#, body.title, body.priority)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::TicketUpdated {
        ticket_id: tid,
        priority: body.priority,
        status: "OPEN".into(),
    });

    Ok(Json(json!({ "id": tid })))
}

#[derive(Deserialize)]
pub struct UpdateTicketStatusBody {
    pub status: String,
    pub assignee_code: Option<String>,
}

pub async fn update_ticket_status(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Json(body): Json<UpdateTicketStatusBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_TICKET_MANAGE)?;
    let row = sqlx::query("SELECT priority, created_at, resolved_at FROM tickets WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Hibaticket nem található".into()))?;

    let priority: String = row.get("priority");
    let created_str: String = row.get("created_at");
    let created_at = DateTime::parse_from_rfc3339(&created_str)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let now = Utc::now();

    let mut resolved_at: Option<String> = row.get("resolved_at");
    let mut closed_at: Option<String> = None;
    let mut mttr: Option<i64> = None;

    if body.status == "RESOLVED" || body.status == "CLOSED" {
        if resolved_at.is_none() {
            resolved_at = Some(now.to_rfc3339());
            mttr = Some((now - created_at).num_seconds().max(0));
        }
        if body.status == "CLOSED" {
            closed_at = Some(now.to_rfc3339());
        }
    }

    sqlx::query(
        "UPDATE tickets SET status = ?, assignee_code = COALESCE(?, assignee_code),
         resolved_at = COALESCE(?, resolved_at), closed_at = COALESCE(?, closed_at),
         mttr_seconds = COALESCE(?, mttr_seconds) WHERE id = ?",
    )
    .bind(&body.status)
    .bind(&body.assignee_code)
    .bind(&resolved_at)
    .bind(&closed_at)
    .bind(mttr)
    .bind(id)
    .execute(&state.db)
    .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "TICKET_STATUS",
        "tickets",
        &id.to_string(),
        None,
        Some(format!(r#"{{"status":"{}"}}"#, body.status)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::TicketUpdated {
        ticket_id: id,
        priority,
        status: body.status,
    });

    Ok(Json(json!({ "ok": true })))
}

// --- UNIVERSAL COMMENTS ---

#[derive(Deserialize)]
pub struct CommentQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
}

pub async fn list_comments(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(q): Query<CommentQuery>,
) -> AppResult<Json<Vec<CommentDto>>> {
    let rows = match (q.entity_type.as_deref(), q.entity_id.as_deref()) {
        (Some(et), Some(eid)) => {
            sqlx::query(
                "SELECT id, entity_type, entity_id, author_code, author_name_enc, body_enc, is_pinned_warning, created_at
                 FROM universal_comments WHERE entity_type = ? AND entity_id = ? ORDER BY is_pinned_warning DESC, id DESC LIMIT 100",
            )
            .bind(et)
            .bind(eid)
            .fetch_all(&state.db)
            .await?
        }
        _ => {
            sqlx::query(
                "SELECT id, entity_type, entity_id, author_code, author_name_enc, body_enc, is_pinned_warning, created_at
                 FROM universal_comments ORDER BY is_pinned_warning DESC, id DESC LIMIT 100",
            )
            .fetch_all(&state.db)
            .await?
        }
    };

    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let author_name = state
                    .vault
                    .decrypt(&r.get::<String, _>("author_name_enc"))
                    .unwrap_or_else(|_| r.get("author_code"));
                let body = state
                    .vault
                    .decrypt(&r.get::<String, _>("body_enc"))
                    .unwrap_or_default();
                let c_str: String = r.get("created_at");
                CommentDto {
                    id: r.get("id"),
                    entity_type: r.get("entity_type"),
                    entity_id: r.get("entity_id"),
                    author_code: r.get("author_code"),
                    author_name,
                    body,
                    is_pinned_warning: r.get::<i64, _>("is_pinned_warning") == 1,
                    created_at: DateTime::parse_from_rfc3339(&c_str)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct CreateCommentBody {
    pub entity_type: String,
    pub entity_id: String,
    pub body: String,
    pub is_pinned_warning: bool,
}

pub async fn create_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateCommentBody>,
) -> AppResult<Json<Value>> {
    let author_enc = state
        .vault
        .encrypt(&user.full_name)
        .map_err(AppError::Internal)?;
    let body_enc = state.vault.encrypt(&req.body).map_err(AppError::Internal)?;
    let now = Utc::now().to_rfc3339();

    let res = sqlx::query(
        "INSERT INTO universal_comments (entity_type, entity_id, author_code, author_name_enc, body_enc, is_pinned_warning, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&req.entity_type)
    .bind(&req.entity_id)
    .bind(&user.code)
    .bind(author_enc)
    .bind(body_enc)
    .bind(if req.is_pinned_warning { 1 } else { 0 })
    .bind(&now)
    .execute(&state.db)
    .await?;

    let cid = res.last_insert_rowid();
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "COMMENT_ADD",
        &req.entity_type,
        &req.entity_id,
        None,
        None,
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::CommentAdded {
        entity_type: req.entity_type,
        entity_id: req.entity_id,
        is_pinned_warning: req.is_pinned_warning,
    });

    Ok(Json(json!({ "id": cid })))
}

// --- DRAWINGS (RAJZTÁR) ---

#[derive(Deserialize)]
pub struct DrawingFilter {
    pub item_code: Option<String>,
}

pub async fn list_drawings(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<DrawingFilter>,
) -> AppResult<Json<Vec<DrawingDto>>> {
    user.require_perm(PERM_MES_VIEW_DRAWINGS_DOCS)?;
    let rows = if let Some(ic) = q.item_code.as_deref().filter(|s| !s.is_empty()) {
        sqlx::query(
            "SELECT id, item_code, op_number, version_tag, file_name, mime_type, file_size, uploaded_by, created_at
             FROM drawings WHERE item_code = ? ORDER BY id DESC",
        )
        .bind(ic)
        .fetch_all(&state.db)
        .await?
    } else {
        sqlx::query(
            "SELECT id, item_code, op_number, version_tag, file_name, mime_type, file_size, uploaded_by, created_at
             FROM drawings ORDER BY id DESC LIMIT 200",
        )
        .fetch_all(&state.db)
        .await?
    };

    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let c_str: String = r.get("created_at");
                DrawingDto {
                    id: r.get("id"),
                    item_code: r.get("item_code"),
                    op_number: r.get("op_number"),
                    version_tag: r.get("version_tag"),
                    file_name: r.get("file_name"),
                    mime_type: r.get("mime_type"),
                    file_size: r.get("file_size"),
                    uploaded_by: r.get("uploaded_by"),
                    created_at: DateTime::parse_from_rfc3339(&c_str)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct UploadDrawingBody {
    pub item_code: String,
    pub op_number: Option<i32>,
    pub version_tag: String,
    pub file_name: String,
    pub mime_type: String,
    pub content_base64: String,
}

pub async fn upload_drawing(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UploadDrawingBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_VIEW_DRAWINGS_DOCS)?;
    let bytes = B64
        .decode(body.content_base64.trim())
        .map_err(|e| AppError::BadRequest(format!("Érvénytelen Base64 rajzfájl: {e}")))?;

    let safe_name = body
        .file_name
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let rel_path = format!("drawings/{}_{}_{}", body.item_code, Utc::now().timestamp(), safe_name);
    let full_path = FsPath::new(&state.config.server.vault_dir).join(&rel_path);
    if let Some(p) = full_path.parent() {
        fs::create_dir_all(p).map_err(|e| AppError::Internal(e.to_string()))?;
    }
    fs::write(&full_path, &bytes).map_err(|e| AppError::Internal(e.to_string()))?;

    let res = sqlx::query(
        "INSERT INTO drawings (item_code, op_number, version_tag, file_name, stored_rel_path, mime_type, file_size, uploaded_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&body.item_code)
    .bind(body.op_number)
    .bind(&body.version_tag)
    .bind(&safe_name)
    .bind(&rel_path)
    .bind(&body.mime_type)
    .bind(bytes.len() as i64)
    .bind(&user.code)
    .bind(Utc::now().to_rfc3339())
    .execute(&state.db)
    .await?;

    let did = res.last_insert_rowid();
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "DRAWING_UPLOAD",
        "drawings",
        &did.to_string(),
        None,
        Some(format!(r#"{{"item":"{}","rev":"{}"}}"#, body.item_code, body.version_tag)),
    )
    .await?;

    Ok(Json(json!({ "id": did })))
}

pub async fn get_drawing_content(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let row = sqlx::query("SELECT stored_rel_path, mime_type FROM drawings WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Rajz nem található".into()))?;

    let rel: String = row.get("stored_rel_path");
    let mime: String = row.get("mime_type");
    let full = FsPath::new(&state.config.server.vault_dir).join(rel);
    let data = fs::read(&full).map_err(|e| AppError::NotFound(format!("Rajzfájl hiányzik: {e}")))?;

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .body(Body::from(data))
        .unwrap())
}

// --- HÁLÓZATI MEGOSZTOTT PDF RAJZTÁR (SZERVEROLDALI TALLÓZÁS & LETÖLTÉS) ---

async fn load_shared_drawings_root(state: &AppState) -> String {
    sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'drawings_shared_dir'",
    )
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
    .unwrap_or_else(|| "vault/shared_drawings".to_string())
}

fn resolve_safe_subpath(root: &FsPath, rel: &str) -> AppResult<PathBuf> {
    let root_canon = fs::canonicalize(root).map_err(|e| {
        AppError::NotFound(format!(
            "A központi rajzmappa nem elérhető ({}): {e}",
            root.display()
        ))
    })?;
    let mut joined = root_canon.clone();
    for comp in rel.replace('\\', "/").split('/') {
        let c = comp.trim();
        if c.is_empty() || c == "." {
            continue;
        }
        if c == ".." {
            return Err(AppError::Forbidden("Tiltott útvonal (..)!".into()));
        }
        joined.push(c);
    }
    let target_canon = fs::canonicalize(&joined)
        .map_err(|e| AppError::NotFound(format!("Útvonal nem található: {e}")))?;
    if !target_canon.starts_with(&root_canon) {
        return Err(AppError::Forbidden("Mappahatár túllépése tiltott!".into()));
    }
    Ok(target_canon)
}

pub async fn get_shared_drawings_config(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<SharedDrawingsConfigDto>> {
    let shared_dir = load_shared_drawings_root(&state).await;
    let exists = !shared_dir.trim().is_empty() && FsPath::new(shared_dir.trim()).exists();
    Ok(Json(SharedDrawingsConfigDto { shared_dir, exists }))
}

#[derive(Deserialize)]
pub struct SetSharedDirBody {
    pub shared_dir: String,
}

pub async fn set_shared_drawings_config(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SetSharedDirBody>,
) -> AppResult<Json<SharedDrawingsConfigDto>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    let clean = body.shared_dir.trim().to_string();
    sqlx::query(
        "INSERT OR REPLACE INTO system_settings (key, value) VALUES ('drawings_shared_dir', ?)",
    )
    .bind(&clean)
    .execute(&state.db)
    .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "SHARED_DRAWINGS_DIR",
        "system_settings",
        "drawings_shared_dir",
        None,
        Some(clean.clone()),
    )
    .await?;

    let exists = !clean.is_empty() && FsPath::new(&clean).exists();
    Ok(Json(SharedDrawingsConfigDto {
        shared_dir: clean,
        exists,
    }))
}

#[derive(Deserialize)]
pub struct SharedBrowseQuery {
    pub subpath: Option<String>,
    pub q: Option<String>,
}

pub async fn browse_shared_drawings(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SharedBrowseQuery>,
) -> AppResult<Json<SharedBrowseResponseDto>> {
    user.require_perm(PERM_MES_VIEW_DRAWINGS_DOCS)?;
    let root_str = load_shared_drawings_root(&state).await;
    let root_trimmed = root_str.trim();
    if root_trimmed.is_empty() || !FsPath::new(root_trimmed).exists() {
        return Ok(Json(SharedBrowseResponseDto {
            shared_dir: root_str,
            current_subpath: String::new(),
            configured: false,
            entries: Vec::new(),
        }));
    }

    let sub = query.subpath.unwrap_or_default().replace('\\', "/");
    let sub_clean = sub.trim_matches('/').to_string();
    let dir_path = resolve_safe_subpath(FsPath::new(root_trimmed), &sub_clean)?;
    let filter_q = query.q.unwrap_or_default().trim().to_lowercase();

    let mut entries = Vec::new();
    let rd = fs::read_dir(&dir_path)
        .map_err(|e| AppError::Internal(format!("Mappa olvasási hiba: {e}")))?;

    for item in rd.flatten() {
        let fname = item.file_name().to_string_lossy().to_string();
        if fname.starts_with('.') {
            continue;
        }
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let ext = if is_dir {
            String::new()
        } else {
            item.path()
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase()
        };
        if !is_dir && !matches!(ext.as_str(), "pdf" | "svg" | "png" | "jpg" | "jpeg" | "txt") {
            continue;
        }
        if !filter_q.is_empty() && !fname.to_lowercase().contains(&filter_q) && !is_dir {
            continue;
        }
        let rel_path = if sub_clean.is_empty() {
            fname.clone()
        } else {
            format!("{sub_clean}/{fname}")
        };
        let mod_at = meta
            .modified()
            .ok()
            .map(|st| DateTime::<Utc>::from(st).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        entries.push(SharedDrawingEntryDto {
            name: fname,
            rel_path,
            is_dir,
            ext,
            size_bytes: meta.len(),
            modified_at: mod_at,
        });
    }

    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));

    Ok(Json(SharedBrowseResponseDto {
        shared_dir: root_str,
        current_subpath: sub_clean,
        configured: true,
        entries,
    }))
}

#[derive(Deserialize)]
pub struct SharedFileQuery {
    pub rel_path: String,
}

pub async fn download_shared_drawing(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SharedFileQuery>,
) -> AppResult<Response> {
    user.require_perm(PERM_MES_VIEW_DRAWINGS_DOCS)?;
    let root_str = load_shared_drawings_root(&state).await;
    let target = resolve_safe_subpath(FsPath::new(root_str.trim()), &query.rel_path)?;
    if target.is_dir() {
        return Err(AppError::BadRequest("Mappa nem tölthető le fájlként.".into()));
    }
    let data = fs::read(&target).map_err(|e| AppError::NotFound(format!("Fájl olvasási hiba: {e}")))?;
    let ext = target
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mime = match ext.as_str() {
        "pdf" => "application/pdf",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    };

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .body(Body::from(data))
        .unwrap())
}

// --- PRINTERS ---

pub async fn list_printers(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<PrinterDto>>> {
    let rows = sqlx::query(
        "SELECT id, name, ip_address, port, protocol, default_workstation, username_enc, password_enc, online, last_checked_at, active
         FROM printers ORDER BY id",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let u_enc: Option<String> = r.get("username_enc");
                let p_enc: Option<String> = r.get("password_enc");
                let lc_str: Option<String> = r.get("last_checked_at");
                PrinterDto {
                    id: r.get("id"),
                    name: r.get("name"),
                    ip_address: r.get("ip_address"),
                    port: r.get::<i64, _>("port") as u16,
                    protocol: r.get("protocol"),
                    default_workstation: r.get("default_workstation"),
                    username: u_enc.and_then(|e| state.vault.decrypt(&e).ok()),
                    has_password: p_enc.is_some(),
                    online: r.get::<i64, _>("online") == 1,
                    last_checked_at: lc_str.and_then(|s| {
                        DateTime::parse_from_rfc3339(&s)
                            .ok()
                            .map(|d| d.with_timezone(&Utc))
                    }),
                    active: r.get::<i64, _>("active") == 1,
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct CreatePrinterBody {
    pub name: String,
    pub ip_address: String,
    pub port: u16,
    pub protocol: String,
    pub default_workstation: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
}

pub async fn create_printer(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreatePrinterBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(nexus_core::permissions::PERM_ADMIN_FULL_SYSTEM)?;
    let u_enc = body
        .username
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| state.vault.encrypt(s))
        .transpose()
        .map_err(AppError::Internal)?;
    let p_enc = body
        .password
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| state.vault.encrypt(s))
        .transpose()
        .map_err(AppError::Internal)?;

    let online = probe_printer_tcp(&body.ip_address, body.port).await;
    let res = sqlx::query(
        "INSERT INTO printers (name, ip_address, port, protocol, default_workstation, username_enc, password_enc, online, last_checked_at, active)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 1)
         ON CONFLICT(name) DO UPDATE SET ip_address = excluded.ip_address, port = excluded.port,
         protocol = excluded.protocol, default_workstation = excluded.default_workstation,
         username_enc = COALESCE(excluded.username_enc, username_enc),
         password_enc = COALESCE(excluded.password_enc, password_enc),
         online = excluded.online, last_checked_at = excluded.last_checked_at",
    )
    .bind(&body.name)
    .bind(&body.ip_address)
    .bind(body.port as i64)
    .bind(&body.protocol)
    .bind(&body.default_workstation)
    .bind(u_enc)
    .bind(p_enc)
    .bind(if online { 1 } else { 0 })
    .bind(Utc::now().to_rfc3339())
    .execute(&state.db)
    .await?;

    let pid = res.last_insert_rowid();
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "PRINTER_UPSERT",
        "printers",
        &pid.to_string(),
        None,
        Some(format!(r#"{{"name":"{}","ip":"{}"}}"#, body.name, body.ip_address)),
    )
    .await?;

    Ok(Json(json!({ "id": pid, "online": online })))
}

pub async fn probe_printer(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let row = sqlx::query("SELECT ip_address, port FROM printers WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Nyomtató nem található".into()))?;
    let ip: String = row.get("ip_address");
    let port: u16 = row.get::<i64, _>("port") as u16;
    let online = probe_printer_tcp(&ip, port).await;
    sqlx::query("UPDATE printers SET online = ?, last_checked_at = ? WHERE id = ?")
        .bind(if online { 1 } else { 0 })
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "online": online })))
}

pub async fn print_label(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PrintLabelRequest>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_PRINT_LABEL)?;
    let pr = sqlx::query("SELECT name, ip_address, port, protocol FROM printers WHERE id = ?")
        .bind(req.printer_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Nyomtató nem található".into()))?;

    let op = sqlx::query(
        "SELECT o.op_number, o.op_name, w.gyr_id, w.gyr_number, w.item_code, i.name as item_name
         FROM operations o
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         JOIN items i ON i.code = w.item_code
         WHERE o.id = ?",
    )
    .bind(req.operation_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Művelet nem található".into()))?;

    let zpl = build_job_label_zpl(
        &op.get::<String, _>("gyr_number"),
        &op.get::<String, _>("gyr_id"),
        op.get("op_number"),
        &op.get::<String, _>("op_name"),
        &op.get::<String, _>("item_code"),
        &op.get::<String, _>("item_name"),
        req.qty,
        req.lot_ref.as_deref().unwrap_or("N/A"),
        &user.code,
        req.copies,
    );

    let ip: String = pr.get("ip_address");
    let port: u16 = pr.get::<i64, _>("port") as u16;
    let send_res = send_zpl_to_network_printer(&ip, port, &zpl).await;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "PRINT_LABEL",
        "printers",
        &req.printer_id.to_string(),
        None,
        Some(format!(
            r#"{{"operation_id":{},"qty":{},"sent":{}}}"#,
            req.operation_id,
            req.qty,
            send_res.is_ok()
        )),
    )
    .await?;

    match send_res {
        Ok(()) => Ok(Json(json!({
            "sent": true,
            "message": format!("Címke elküldve a(z) {} ({ip}:{port}) nyomtatóra.", pr.get::<String, _>("name")),
            "zpl_preview": zpl,
        }))),
        Err(err) => Ok(Json(json!({
            "sent": false,
            "message": format!("A nyomtató jelenleg nem elérhető ({err}), ZPL előnézet elkészült."),
            "zpl_preview": zpl,
        }))),
    }
}

// --- INVENTORY LOTS & TRANSFER ---

pub async fn list_inventory_lots(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<InventoryLotDto>>> {
    let rows = sqlx::query(
        "SELECT l.id, l.item_code, i.name as item_name, l.warehouse_code, l.lot_ref, l.free_qty
         FROM inventory_lots l
         JOIN items i ON i.code = l.item_code
         ORDER BY l.item_code, l.warehouse_code, l.lot_ref",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| InventoryLotDto {
                id: r.get("id"),
                item_code: r.get("item_code"),
                item_name: Some(r.get("item_name")),
                warehouse_code: r.get("warehouse_code"),
                lot_ref: r.get("lot_ref"),
                free_qty: r.get("free_qty"),
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct TransferInventoryBody {
    pub lot_id: i64,
    pub target_warehouse: String,
    pub qty: f64,
}

pub async fn transfer_inventory(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<TransferInventoryBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_INV_STOCK_MOVE)?;
    if body.qty <= 0.0 {
        return Err(AppError::BadRequest("Az átmozgatandó mennyiség legyen pozitív.".into()));
    }

    let mut tx = state.db.begin().await?;
    let src = sqlx::query("SELECT item_code, warehouse_code, lot_ref, free_qty FROM inventory_lots WHERE id = ?")
        .bind(body.lot_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Forrás LOT nem található".into()))?;

    let item_code: String = src.get("item_code");
    let from_wh: String = src.get("warehouse_code");
    let lot_ref: String = src.get("lot_ref");
    let free: f64 = src.get("free_qty");
    if free < body.qty {
        return Err(AppError::Conflict("Nincs elegendő szabad készlet a forrás raktárban.".into()));
    }

    sqlx::query("UPDATE inventory_lots SET free_qty = free_qty - ? WHERE id = ?")
        .bind(body.qty)
        .bind(body.lot_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO inventory_lots (item_code, warehouse_code, lot_ref, free_qty) VALUES (?, ?, ?, ?)
         ON CONFLICT(item_code, warehouse_code, lot_ref) DO UPDATE SET free_qty = free_qty + excluded.free_qty",
    )
    .bind(&item_code)
    .bind(&body.target_warehouse)
    .bind(&lot_ref)
    .bind(body.qty)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO inventory_movements (item_code, from_warehouse, to_warehouse, lot_ref, qty, movement_type, actor_code, created_at)
         VALUES (?, ?, ?, ?, ?, 'TRANSFER', ?, ?)",
    )
    .bind(&item_code)
    .bind(&from_wh)
    .bind(&body.target_warehouse)
    .bind(&lot_ref)
    .bind(body.qty)
    .bind(&user.code)
    .bind(Utc::now().to_rfc3339())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "INVENTORY_TRANSFER",
        "inventory_lots",
        &body.lot_id.to_string(),
        None,
        Some(format!(r#"{{"from":"{from_wh}","to":"{}","qty":{}}}"#, body.target_warehouse, body.qty)),
    )
    .await?;

    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ReceiveInventoryBody {
    pub item_code: String,
    pub warehouse_code: String,
    pub lot_ref: String,
    pub qty: f64,
}

pub async fn receive_inventory(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ReceiveInventoryBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_INV_STOCK_MOVE)?;
    if body.qty == 0.0 {
        return Err(AppError::BadRequest("A mennyiség nem lehet 0.".into()));
    }
    let now = Utc::now().to_rfc3339();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO inventory_lots (item_code, warehouse_code, lot_ref, free_qty)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(item_code, warehouse_code, lot_ref) DO UPDATE SET free_qty = free_qty + excluded.free_qty",
    )
    .bind(&body.item_code)
    .bind(&body.warehouse_code)
    .bind(&body.lot_ref)
    .bind(body.qty)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO inventory_movements (item_code, from_warehouse, to_warehouse, lot_ref, qty, movement_type, actor_code, created_at)
         VALUES (?, NULL, ?, ?, ?, 'RECEIPT', ?, ?)",
    )
    .bind(&body.item_code)
    .bind(&body.warehouse_code)
    .bind(&body.lot_ref)
    .bind(body.qty)
    .bind(&user.code)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "INVENTORY_RECEIVE",
        "inventory_lots",
        &body.item_code,
        None,
        Some(format!(r#"{{"wh":"{}","lot":"{}","qty":{}}}"#, body.warehouse_code, body.lot_ref, body.qty)),
    )
    .await?;

    Ok(Json(json!({ "ok": true })))
}

pub async fn print_pallet_label(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PrintPalletLabelRequest>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_PRINT_LABEL)?;
    let pr = sqlx::query("SELECT name, ip_address, port FROM printers WHERE id = ?")
        .bind(req.printer_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Nyomtató nem található".into()))?;
    let pallet_id = req
        .pallet_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("RAK-{}", Utc::now().format("%m%d%H%M")));
    let customer = req
        .customer_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Kiszállítás / Raktár");
    let zpl = build_pallet_label_zpl(
        &pallet_id,
        customer,
        &req.gyr_numbers,
        &req.items_summary,
        req.total_qty,
        &user.code,
        req.copies,
    );
    let ip: String = pr.get("ip_address");
    let port: u16 = pr.get::<i64, _>("port") as u16;
    let send_res = send_zpl_to_network_printer(&ip, port, &zpl).await;
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "PRINT_PALLET_LABEL",
        "printers",
        &req.printer_id.to_string(),
        None,
        Some(format!(r#"{{"pallet":"{pallet_id}","sent":{}}}"#, send_res.is_ok())),
    )
    .await?;

    match send_res {
        Ok(()) => Ok(Json(json!({
            "sent": true,
            "pallet_id": pallet_id,
            "message": format!("Raklap-összesítő címke elküldve ({}:{})", ip, port),
            "zpl": zpl
        }))),
        Err(err) => Ok(Json(json!({
            "sent": false,
            "pallet_id": pallet_id,
            "message": format!("Nyomtató nem elérhető ({err}) — ZPL generálva."),
            "zpl": zpl
        }))),
    }
}

pub async fn list_low_stock_alerts(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<LowStockAlertDto>>> {
    let rows = sqlx::query(
        "SELECT i.code, i.name, i.unit, CAST(COALESCE(i.min_stock_qty, 0.0) AS REAL) as min_q,
                CAST(COALESCE((SELECT SUM(free_qty) FROM inventory_lots WHERE item_code = i.code), 0.0) AS REAL) as free_q
         FROM items i
         WHERE COALESCE(i.min_stock_qty, 0.0) > 0.0
         ORDER BY (min_q - free_q) DESC",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .filter_map(|r| {
                let min_q: f64 = r.get("min_q");
                let free_q: f64 = r.get("free_q");
                if free_q < min_q {
                    Some(LowStockAlertDto {
                        item_code: r.get("code"),
                        item_name: r.get("name"),
                        unit: r.get("unit"),
                        total_free_stock: free_q,
                        min_stock_qty: min_q,
                        deficit_qty: ((min_q - free_q) * 100.0).round() / 100.0,
                    })
                } else {
                    None
                }
            })
            .collect(),
    ))
}
