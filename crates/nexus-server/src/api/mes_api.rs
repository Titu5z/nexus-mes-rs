use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::services::mes_service;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{DateTime, Utc};
use nexus_core::models::{
    ActiveJobDto, AttachCrewRequest, BomRequirementDto, DetachOperatorRequest, DowntimeLogDto,
    DowntimeReasonDto, OperationQueueDto, ReportProductionRequest, ReportProductionResponse,
    ScrapReasonDto, SetupLogDto, StartDowntimeRequest, StartJobRequest,
};
use nexus_core::permissions::{
    PERM_MES_DOWNTIME_LOG, PERM_MES_JOB_START_REPORT, PERM_MES_OVERRIDE_OTHER_JOB,
    PERM_MES_SETUP_SMED,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Deserialize)]
pub struct OpFilter {
    pub workstation: Option<String>,
    pub hall_of: Option<String>,
    pub include_closed: Option<bool>,
}

pub async fn list_operations(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(filter): Query<OpFilter>,
) -> AppResult<Json<Vec<OperationQueueDto>>> {
    let list = mes_service::list_operations_queue(
        &state,
        filter.workstation.as_deref().filter(|s| !s.trim().is_empty()),
        filter.hall_of.as_deref().filter(|s| !s.trim().is_empty()),
        filter.include_closed.unwrap_or(false),
    )
    .await?;
    Ok(Json(list))
}

#[derive(Deserialize)]
pub struct ActiveJobsFilter {
    pub all: Option<bool>,
}

pub async fn list_active_jobs(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ActiveJobsFilter>,
) -> AppResult<Json<Vec<ActiveJobDto>>> {
    let filter_op = if q.all.unwrap_or(false) && user.has_perm(PERM_MES_OVERRIDE_OTHER_JOB) {
        None
    } else {
        Some(user.operator_id)
    };
    Ok(Json(mes_service::list_active_jobs(&state, filter_op).await?))
}

pub async fn start_job(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<StartJobRequest>,
) -> AppResult<Json<ActiveJobDto>> {
    user.require_perm(PERM_MES_JOB_START_REPORT)?;
    let job = mes_service::start_job(
        &state,
        user.operator_id,
        &user.code,
        body.operation_id,
        body.workstation_code.as_deref(),
        body.co_operator_ids,
        &user.source_ip,
    )
    .await?;
    Ok(Json(job))
}

pub async fn attach_crew(
    State(state): State<AppState>,
    user: AuthUser,
    Path(operation_id): Path<i64>,
    Json(body): Json<AttachCrewRequest>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_JOB_START_REPORT)?;
    let added = mes_service::attach_crew_to_operation(
        &state,
        operation_id,
        body.operator_ids,
        user.operator_id,
        &user.code,
        &user.source_ip,
    )
    .await?;
    Ok(Json(json!({ "added": added })))
}

pub async fn detach_operator(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<DetachOperatorRequest>,
) -> AppResult<Json<ReportProductionResponse>> {
    user.require_perm(PERM_MES_JOB_START_REPORT)?;
    let can_override = user.has_perm(PERM_MES_OVERRIDE_OTHER_JOB);
    let resp = mes_service::detach_operator_from_job(
        &state,
        body,
        user.operator_id,
        &user.code,
        can_override,
        &user.source_ip,
    )
    .await?;
    Ok(Json(resp))
}

pub async fn remove_job(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_JOB_START_REPORT)?;
    let can_override = user.has_perm(PERM_MES_OVERRIDE_OTHER_JOB);
    mes_service::remove_active_job(
        &state,
        id,
        user.operator_id,
        &user.code,
        can_override,
        &user.source_ip,
    )
    .await?;
    Ok(Json(json!({ "status": "removed" })))
}

#[derive(Deserialize)]
pub struct SetupNotesBody {
    pub notes: Option<String>,
}

pub async fn start_setup(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    body: Option<Json<SetupNotesBody>>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_SETUP_SMED)?;
    let notes = body.and_then(|b| b.0.notes);
    let setup_id = mes_service::start_setup(
        &state,
        id,
        user.operator_id,
        &user.code,
        notes.as_deref(),
        &user.source_ip,
    )
    .await?;
    Ok(Json(json!({ "setup_id": setup_id })))
}

pub async fn finish_setup(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_SETUP_SMED)?;
    let actual_sec =
        mes_service::finish_setup(&state, id, user.operator_id, &user.code, &user.source_ip).await?;
    Ok(Json(json!({ "actual_sec": actual_sec })))
}

pub async fn list_setups(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<SetupLogDto>>> {
    Ok(Json(mes_service::list_setup_logs(&state).await?))
}

pub async fn start_downtime(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<StartDowntimeRequest>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_DOWNTIME_LOG)?;
    let dt_id =
        mes_service::start_downtime(&state, user.operator_id, &user.code, req, &user.source_ip)
            .await?;
    Ok(Json(json!({ "downtime_id": dt_id })))
}

#[derive(Deserialize)]
pub struct StopDowntimeBody {
    pub downtime_id: Option<i64>,
    pub active_job_id: Option<i64>,
}

pub async fn stop_downtime(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<StopDowntimeBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_MES_DOWNTIME_LOG)?;
    let dur = mes_service::stop_downtime(
        &state,
        body.downtime_id,
        body.active_job_id,
        user.operator_id,
        &user.code,
        &user.source_ip,
    )
    .await?;
    Ok(Json(json!({ "duration_seconds": dur })))
}

pub async fn list_downtimes(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<DowntimeLogDto>>> {
    let rows = sqlx::query(
        "SELECT dl.id, dl.operator_id, opr.code as op_code, dl.workstation_code, dl.operation_id,
                dl.reason_code, dr.description, dl.started_at, dl.ended_at, dl.duration_seconds, dl.auto_closed
         FROM downtime_logs dl
         JOIN operators opr ON opr.id = dl.operator_id
         JOIN downtime_reasons dr ON dr.code = dl.reason_code
         ORDER BY dl.id DESC LIMIT 150",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let s_str: String = r.get("started_at");
                let e_str: Option<String> = r.get("ended_at");
                DowntimeLogDto {
                    id: r.get("id"),
                    operator_id: r.get("operator_id"),
                    operator_code: r.get("op_code"),
                    workstation_code: r.get("workstation_code"),
                    operation_id: r.get("operation_id"),
                    reason_code: r.get("reason_code"),
                    reason_description: r.get("description"),
                    started_at: DateTime::parse_from_rfc3339(&s_str)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    ended_at: e_str.and_then(|s| {
                        DateTime::parse_from_rfc3339(&s)
                            .ok()
                            .map(|d| d.with_timezone(&Utc))
                    }),
                    duration_seconds: r.get("duration_seconds"),
                    auto_closed: r.get::<i64, _>("auto_closed") == 1,
                }
            })
            .collect(),
    ))
}

pub async fn list_downtime_reasons(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<DowntimeReasonDto>>> {
    let rows = sqlx::query(
        "SELECT code, description, category, is_planned, active FROM downtime_reasons WHERE active = 1 ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| DowntimeReasonDto {
                code: r.get("code"),
                description: r.get("description"),
                category: r.get("category"),
                is_planned: r.get::<i64, _>("is_planned") == 1,
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

pub async fn list_scrap_reasons(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<ScrapReasonDto>>> {
    let rows = sqlx::query(
        "SELECT code, description, category, active FROM scrap_reasons WHERE active = 1 ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| ScrapReasonDto {
                code: r.get("code"),
                description: r.get("description"),
                category: r.get("category"),
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

pub async fn get_bom(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Vec<BomRequirementDto>>> {
    Ok(Json(mes_service::get_operation_bom(&state, id).await?))
}

pub async fn report_production(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ReportProductionRequest>,
) -> AppResult<Json<ReportProductionResponse>> {
    user.require_perm(PERM_MES_JOB_START_REPORT)?;
    Ok(Json(
        mes_service::report_production(&state, user.operator_id, &user.code, req, &user.source_ip)
            .await?,
    ))
}
