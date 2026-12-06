use crate::audit::record_audit;
use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::services::olm_service;
use crate::state::AppState;
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use nexus_core::models::{
    AttendanceDto, OlmAnomalyDto, OlmClockOutRequest, OlmClockOutResponse, OlmGateEventRequest,
    OlmGateEventResponse,
};
use nexus_core::permissions::{
    PERM_ADMIN_FULL_SYSTEM, PERM_OLM_CLOCK_IN_OUT, PERM_OLM_FORCE_CHECKOUT, PERM_OLM_VIEW_ALL,
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct ClockInBody {
    pub shift_code: Option<String>,
}

pub async fn clock_in(
    State(state): State<AppState>,
    user: AuthUser,
    body: Option<Json<ClockInBody>>,
) -> AppResult<Json<AttendanceDto>> {
    user.require_perm(PERM_OLM_CLOCK_IN_OUT)?;
    let shift = body
        .and_then(|b| b.0.shift_code)
        .unwrap_or_else(|| "DE".to_string());
    let att = olm_service::clock_in(
        &state,
        user.operator_id,
        &user.code,
        &shift,
        &user.source_ip,
    )
    .await?;
    Ok(Json(att))
}

pub async fn clock_out(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<OlmClockOutRequest>,
) -> AppResult<Json<OlmClockOutResponse>> {
    let target_op_id = req.operator_id.unwrap_or(user.operator_id);
    if target_op_id != user.operator_id {
        user.require_perm(PERM_OLM_FORCE_CHECKOUT)?;
    } else {
        user.require_perm(PERM_OLM_CLOCK_IN_OUT)?;
    }

    let reason = req
        .reason
        .unwrap_or_else(|| "USER_CLOCKOUT".to_string());
    let resp = olm_service::clock_out(
        &state,
        target_op_id,
        user.operator_id,
        &user.code,
        &reason,
        req.force,
        &user.source_ip,
    )
    .await?;
    Ok(Json(resp))
}

pub async fn list_attendance(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<AttendanceDto>>> {
    let all = olm_service::list_attendance(&state).await?;
    if user.has_perm(PERM_OLM_VIEW_ALL) {
        Ok(Json(all))
    } else {
        Ok(Json(
            all.into_iter()
                .filter(|a| a.operator_id == user.operator_id)
                .collect(),
        ))
    }
}

pub async fn list_anomalies(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<OlmAnomalyDto>>> {
    user.require_perm(PERM_OLM_VIEW_ALL)?;
    Ok(Json(olm_service::list_anomalies(&state).await?))
}

#[derive(Deserialize)]
pub struct ResolveAnomalyBody {
    pub note: String,
}

pub async fn resolve_anomaly(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Json(body): Json<ResolveAnomalyBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_OLM_FORCE_CHECKOUT)?;
    sqlx::query(
        "UPDATE olm_anomalies SET resolved = 1, resolved_by = ?, resolution_note = ? WHERE id = ?",
    )
    .bind(&user.code)
    .bind(&body.note)
    .bind(id)
    .execute(&state.db)
    .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "OLM_ANOMALY_RESOLVED",
        "olm_anomalies",
        &id.to_string(),
        None,
        Some(format!(r#"{{"note":"{}"}}"#, body.note)),
    )
    .await?;

    Ok(Json(json!({ "status": "resolved" })))
}

/// Külső OLM / kapubeléptető rendszer webhookja (X-OLM-API-Key vagy Bearer vagy body.api_key alapú hitelesítéssel)
pub async fn gate_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<OlmGateEventRequest>,
) -> AppResult<Json<OlmGateEventResponse>> {
    let header_key = headers
        .get("x-olm-api-key")
        .or_else(|| headers.get("X-OLM-API-Key"))
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
                .map(str::to_string)
        });
    let resp = olm_service::handle_gate_event(
        &state,
        req,
        header_key.as_deref(),
        "OLM-GATE-WEBHOOK",
        false,
    )
    .await?;
    Ok(Json(resp))
}

/// Admin / műszakvezető belső kapuszimulátor végpont az Admin felülethez
pub async fn gate_simulate(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<OlmGateEventRequest>,
) -> AppResult<Json<OlmGateEventResponse>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let resp = olm_service::handle_gate_event(
        &state,
        req,
        None,
        &format!("ADMIN-SIM:{}", user.code),
        true,
    )
    .await?;
    Ok(Json(resp))
}
