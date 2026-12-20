use crate::audit::{list_audit_logs, record_audit, verify_audit_chain};
use crate::auth::{hash_secret, AuthUser};
use crate::error::{AppError, AppResult};
use crate::services::printer_service::send_zpl_to_network_printer;
use crate::services::{analytics_service, csv_engine, olm_service};
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::Response,
    Json,
};
use nexus_core::crypto::CryptoVault;
use nexus_core::models::{
    AnalyticsOverviewDto, AuditLogDto, AuditVerifyResponse, BomComponentUpsertDto, BreakDto,
    CsvImportRequest, CsvImportResult, DowntimeReasonDto, FloorMapElementDto, FlowMapSnapshotDto,
    HallDto, ItemDto, OlmMode, OperationUpsertDto, OperatorDto, OperatorQrCardDto, PlantDto,
    PlantSupervisionDto, PrintOperatorQrRequest, QadImportResultDto, RenameTerminalRequest,
    RoleDto, SaveFloorMapElementsRequest, SaveFlowLayoutRequest, ScrapReasonDto, ShiftDto,
    SystemSettingsDto, TerminalInfoDto, WorkOrderDto, WorkstationDto, WorkstationLiveStatusDto,
    WsEvent,
};
use nexus_core::permissions::{
    all_permissions_catalog, PERM_ADMIN_CSV, PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES,
    PERM_ERP_MANAGE_WORKORDERS, PERM_INV_NEGATIVE_STOCK, PERM_MAP_EDIT, PERM_MAP_VIEW,
    PERM_STATS_VIEW_OWN, PERM_STATS_VIEW_PLANT, PERM_USERS_VIEW,
};
use nexus_core::qr::encode_qr;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Deserialize)]
pub struct AnalyticsFilter {
    pub workstation: Option<String>,
    pub hall: Option<String>,
    pub operator_id: Option<i64>,
}

pub async fn analytics_overview(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<AnalyticsFilter>,
) -> AppResult<Json<AnalyticsOverviewDto>> {
    user.require_any(&[PERM_STATS_VIEW_PLANT, PERM_STATS_VIEW_OWN])?;
    Ok(Json(
        analytics_service::get_analytics_overview(
            &state,
            q.workstation.as_deref(),
            q.hall.as_deref(),
            q.operator_id,
        )
        .await?,
    ))
}

pub async fn workstations_live(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<WorkstationLiveStatusDto>>> {
    Ok(Json(analytics_service::get_workstations_live_status(&state).await?))
}

async fn resolve_user_plant_scope(state: &AppState, user: &AuthUser) -> AppResult<Option<String>> {
    if user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        return Ok(None);
    }
    if user.role_code == "SHIFT_LEAD" {
        let p: Option<String> = sqlx::query_scalar("SELECT default_plant_code FROM operators WHERE id = ?")
            .bind(user.operator_id)
            .fetch_optional(&state.db)
            .await?
            .flatten()
            .filter(|s: &String| !s.trim().is_empty());
        return Ok(p);
    }
    Ok(None)
}

#[derive(Deserialize)]
pub struct PlantFilter {
    pub plant: Option<String>,
}

pub async fn plant_supervision(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<PlantFilter>,
) -> AppResult<Json<PlantSupervisionDto>> {
    user.require_any(&[PERM_STATS_VIEW_PLANT, PERM_USERS_VIEW, PERM_ADMIN_FULL_SYSTEM])?;
    let forced_plant = resolve_user_plant_scope(&state, &user).await?;
    let eff_plant = forced_plant.or_else(|| q.plant.filter(|s| !s.trim().is_empty()));
    Ok(Json(
        analytics_service::get_plant_supervision(&state, eff_plant.as_deref()).await?,
    ))
}

pub async fn flow_map_snapshot(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<FlowMapSnapshotDto>> {
    let mut snap = analytics_service::get_flow_map_snapshot(&state).await?;
    if let Some(ref pc) = resolve_user_plant_scope(&state, &user).await? {
        snap.plants.retain(|p| &p.code == pc);
        snap.halls.retain(|h| &h.plant_code == pc);
        snap.workstations.retain(|w| &w.plant_code == pc);
        snap.live_processes.retain(|lp| &lp.plant_code == pc);
    }
    Ok(Json(snap))
}

pub async fn save_flow_layout(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SaveFlowLayoutRequest>,
) -> AppResult<Json<Value>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_ERP_MANAGE_WORKORDERS,
        PERM_STATS_VIEW_PLANT,
        PERM_MAP_EDIT,
    ])?;
    analytics_service::save_flow_layout(
        &state,
        user.operator_id,
        &user.code,
        &user.source_ip,
        body,
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn read_setting_raw(state: &AppState, key: &str) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar::<_, String>("SELECT value FROM system_settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&state.db)
        .await?)
}

fn decrypt_or_plain(state: &AppState, raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    state.vault.decrypt(raw).unwrap_or_else(|_| raw.to_string())
}

pub async fn get_settings(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<SystemSettingsDto>> {
    let olm_mode = olm_service::get_effective_olm_mode(&state, None).await?;

    let min_samples: usize = read_setting_raw(&state, "takt_min_samples")
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(state.config.takt_learning.min_samples);

    let threshold: f64 = read_setting_raw(&state, "takt_threshold_percent")
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(state.config.takt_learning.deviation_threshold_percent);

    let hb: i64 = read_setting_raw(&state, "heartbeat_timeout_sec")
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(state.config.olm.heartbeat_timeout_sec);

    let max_h: i64 = read_setting_raw(&state, "max_shift_hours")
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(state.config.olm.max_shift_hours);

    let can_view_secrets = user.has_perm(PERM_ADMIN_FULL_SYSTEM);
    let olm_inbound_api_key = if can_view_secrets {
        read_setting_raw(&state, "olm_inbound_api_key_enc")
            .await?
            .map(|v| decrypt_or_plain(&state, &v))
            .unwrap_or_else(|| "MES-OLM-GATE-KEY-2026".to_string())
    } else {
        String::new()
    };
    let olm_external_api_url = read_setting_raw(&state, "olm_external_api_url")
        .await?
        .unwrap_or_default();
    let olm_external_api_key = if can_view_secrets {
        read_setting_raw(&state, "olm_external_api_key_enc")
            .await?
            .map(|v| decrypt_or_plain(&state, &v))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let olm_auto_close_jobs_on_gate_exit = read_setting_raw(&state, "olm_auto_close_jobs_on_gate_exit")
        .await?
        .map(|v| v != "false" && v != "0")
        .unwrap_or(true);
    let daily_task_plan_enabled = read_setting_raw(&state, "daily_task_plan_enabled")
        .await?
        .map(|v| v != "false" && v != "0")
        .unwrap_or(true);

    Ok(Json(SystemSettingsDto {
        olm_mode,
        takt_min_samples: min_samples,
        takt_threshold_percent: threshold,
        heartbeat_timeout_sec: hb,
        max_shift_hours: max_h,
        olm_inbound_api_key,
        olm_external_api_url,
        olm_external_api_key,
        olm_auto_close_jobs_on_gate_exit,
        daily_task_plan_enabled,
    }))
}

pub async fn update_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SystemSettingsDto>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;

    let inbound_enc = if body.olm_inbound_api_key.trim().is_empty() {
        String::new()
    } else {
        state
            .vault
            .encrypt(body.olm_inbound_api_key.trim())
            .map_err(AppError::Internal)?
    };
    let external_enc = if body.olm_external_api_key.trim().is_empty() {
        String::new()
    } else {
        state
            .vault
            .encrypt(body.olm_external_api_key.trim())
            .map_err(AppError::Internal)?
    };

    let pairs = [
        ("olm_mode", body.olm_mode.as_str().to_string()),
        ("takt_min_samples", body.takt_min_samples.to_string()),
        ("takt_threshold_percent", body.takt_threshold_percent.to_string()),
        ("heartbeat_timeout_sec", body.heartbeat_timeout_sec.to_string()),
        ("max_shift_hours", body.max_shift_hours.to_string()),
        ("olm_inbound_api_key_enc", inbound_enc),
        ("olm_external_api_url", body.olm_external_api_url.trim().to_string()),
        ("olm_external_api_key_enc", external_enc),
        (
            "olm_auto_close_jobs_on_gate_exit",
            if body.olm_auto_close_jobs_on_gate_exit {
                "true".to_string()
            } else {
                "false".to_string()
            },
        ),
        (
            "daily_task_plan_enabled",
            if body.daily_task_plan_enabled {
                "true".to_string()
            } else {
                "false".to_string()
            },
        ),
    ];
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

    let mut sanitized = body.clone();
    if !sanitized.olm_inbound_api_key.is_empty() {
        sanitized.olm_inbound_api_key = "***MASKED***".into();
    }
    if !sanitized.olm_external_api_key.is_empty() {
        sanitized.olm_external_api_key = "***MASKED***".into();
    }

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "SETTINGS_UPDATE",
        "system_settings",
        "global",
        None,
        serde_json::to_string(&sanitized).ok(),
    )
    .await?;

    Ok(Json(json!({ "ok": true })))
}

// --- CRUD: PLANTS, HALLS, WORKSTATIONS ---

pub async fn list_plants(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<PlantDto>>> {
    let rows = sqlx::query("SELECT code, name, flow_x, flow_y, active FROM plants ORDER BY code")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| PlantDto {
                code: r.get("code"),
                name: r.get("name"),
                flow_x: r.get("flow_x"),
                flow_y: r.get("flow_y"),
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

pub async fn upsert_plant(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PlantDto>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let fx = if body.flow_x == 0 && body.flow_y == 0 { 220 } else { body.flow_x };
    let fy = if body.flow_x == 0 && body.flow_y == 0 { 160 } else { body.flow_y };
    sqlx::query(
        "INSERT INTO plants (code, name, flow_x, flow_y, active) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name, active = excluded.active",
    )
    .bind(&body.code)
    .bind(&body.name)
    .bind(fx)
    .bind(fy)
    .bind(if body.active { 1 } else { 0 })
    .execute(&state.db)
    .await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "PLANT_UPSERT", "plants", &body.code, None, serde_json::to_string(&body).ok()).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_halls(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<HallDto>>> {
    let rows = sqlx::query("SELECT code, name, plant_code, olm_mode_override, flow_x, flow_y, active FROM halls ORDER BY code")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| HallDto {
                code: r.get("code"),
                name: r.get("name"),
                plant_code: r.get("plant_code"),
                olm_mode_override: r.get("olm_mode_override"),
                flow_x: r.get("flow_x"),
                flow_y: r.get("flow_y"),
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

pub async fn upsert_hall(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<HallDto>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let fx = if body.flow_x == 0 && body.flow_y == 0 { 320 } else { body.flow_x };
    let fy = if body.flow_x == 0 && body.flow_y == 0 { 220 } else { body.flow_y };
    sqlx::query(
        "INSERT INTO halls (code, name, plant_code, olm_mode_override, flow_x, flow_y, active) VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name, plant_code = excluded.plant_code,
         olm_mode_override = excluded.olm_mode_override, active = excluded.active",
    )
    .bind(&body.code)
    .bind(&body.name)
    .bind(&body.plant_code)
    .bind(&body.olm_mode_override)
    .bind(fx)
    .bind(fy)
    .bind(if body.active { 1 } else { 0 })
    .execute(&state.db)
    .await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "HALL_UPSERT", "halls", &body.code, None, serde_json::to_string(&body).ok()).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_workstations(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<WorkstationDto>>> {
    let rows = sqlx::query("SELECT code, name, plant_code, hall_code, flow_x, flow_y, allow_parallel_jobs, require_competency, active FROM workstations ORDER BY code")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| WorkstationDto {
                code: r.get("code"),
                name: r.get("name"),
                plant_code: r.get("plant_code"),
                hall_code: r.get("hall_code"),
                flow_x: r.get("flow_x"),
                flow_y: r.get("flow_y"),
                allow_parallel_jobs: r.get::<i64, _>("allow_parallel_jobs") == 1,
                require_competency: r.get::<i64, _>("require_competency") == 1,
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

pub async fn upsert_workstation(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<WorkstationDto>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    sqlx::query(
        "INSERT INTO workstations (code, name, plant_code, hall_code, flow_x, flow_y, allow_parallel_jobs, require_competency, active)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name, plant_code = excluded.plant_code,
         hall_code = excluded.hall_code, flow_x = excluded.flow_x, flow_y = excluded.flow_y,
         allow_parallel_jobs = excluded.allow_parallel_jobs, require_competency = excluded.require_competency, active = excluded.active",
    )
    .bind(&body.code)
    .bind(&body.name)
    .bind(&body.plant_code)
    .bind(&body.hall_code)
    .bind(body.flow_x)
    .bind(body.flow_y)
    .bind(if body.allow_parallel_jobs { 1 } else { 0 })
    .bind(if body.require_competency { 1 } else { 0 })
    .bind(if body.active { 1 } else { 0 })
    .execute(&state.db)
    .await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "WORKSTATION_UPSERT", "workstations", &body.code, None, serde_json::to_string(&body).ok()).await?;
    Ok(Json(json!({ "ok": true })))
}

// --- OPERATORS, ROLES, SHIFTS, BREAKS ---

pub async fn list_operators(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<OperatorDto>>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_ADMIN_USERS_ROLES,
        PERM_USERS_VIEW,
        nexus_core::permissions::PERM_OLM_VIEW_ALL,
    ])?;
    let rows = sqlx::query(
        "SELECT id, code, full_name_enc, rfid_enc, wage_grade_enc, role_code, default_plant_code, custom_permissions_json, active
         FROM operators ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| OperatorDto {
                id: r.get("id"),
                code: r.get("code"),
                full_name: state
                    .vault
                    .decrypt(&r.get::<String, _>("full_name_enc"))
                    .unwrap_or_else(|_| r.get("code")),
                rfid_card_uid: r
                    .get::<Option<String>, _>("rfid_enc")
                    .and_then(|e| state.vault.decrypt(&e).ok()),
                role_code: r.get("role_code"),
                default_plant_code: r.get("default_plant_code"),
                wage_grade: r
                    .get::<Option<String>, _>("wage_grade_enc")
                    .and_then(|e| state.vault.decrypt(&e).ok()),
                custom_permissions: serde_json::from_str(&r.get::<String, _>("custom_permissions_json")).unwrap_or_default(),
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct CreateOperatorBody {
    pub code: String,
    pub full_name: String,
    pub rfid_card_uid: Option<String>,
    pub wage_grade: Option<String>,
    pub password: String,
    pub pin: Option<String>,
    pub role_code: String,
    pub default_plant_code: Option<String>,
    #[serde(default)]
    pub custom_permissions: Vec<String>,
    pub active: bool,
}

pub async fn create_operator(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateOperatorBody>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES])?;
    let name_enc = state.vault.encrypt(&body.full_name).map_err(AppError::Internal)?;
    let rfid_plain = body.rfid_card_uid.as_deref().filter(|s| !s.is_empty());
    let rfid_enc = rfid_plain.map(|r| state.vault.encrypt(r)).transpose().map_err(AppError::Internal)?;
    let rfid_idx = rfid_plain.map(CryptoVault::blind_index);
    let grade_enc = body.wage_grade.as_deref().filter(|s| !s.is_empty()).map(|g| state.vault.encrypt(g)).transpose().map_err(AppError::Internal)?;
    let custom_json = serde_json::to_string(&body.custom_permissions).unwrap_or_else(|_| "[]".into());

    let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operators WHERE code = ?")
        .bind(&body.code)
        .fetch_one(&state.db)
        .await?;

    if exists > 0 {
        // Update existing user; only re-hash password if non-empty
        if !body.password.trim().is_empty() {
            let pass_hash = hash_secret(&body.password).map_err(AppError::Internal)?;
            let pin_hash = body.pin.as_deref().filter(|s| !s.is_empty()).map(hash_secret).transpose().map_err(AppError::Internal)?;
            sqlx::query(
                "UPDATE operators SET full_name_enc = ?, rfid_enc = COALESCE(?, rfid_enc), rfid_blind_idx = COALESCE(?, rfid_blind_idx),
                 wage_grade_enc = COALESCE(?, wage_grade_enc), password_hash = ?, pin_hash = COALESCE(?, pin_hash),
                 role_code = ?, default_plant_code = ?, custom_permissions_json = ?, active = ? WHERE code = ?",
            )
            .bind(name_enc).bind(rfid_enc).bind(rfid_idx).bind(grade_enc)
            .bind(pass_hash).bind(pin_hash)
            .bind(&body.role_code).bind(&body.default_plant_code).bind(&custom_json).bind(if body.active { 1 } else { 0 }).bind(&body.code)
            .execute(&state.db).await?;
        } else {
            sqlx::query(
                "UPDATE operators SET full_name_enc = ?, rfid_enc = COALESCE(?, rfid_enc), rfid_blind_idx = COALESCE(?, rfid_blind_idx),
                 wage_grade_enc = COALESCE(?, wage_grade_enc), role_code = ?, default_plant_code = ?, custom_permissions_json = ?, active = ? WHERE code = ?",
            )
            .bind(name_enc).bind(rfid_enc).bind(rfid_idx).bind(grade_enc)
            .bind(&body.role_code).bind(&body.default_plant_code).bind(&custom_json).bind(if body.active { 1 } else { 0 }).bind(&body.code)
            .execute(&state.db).await?;
        }
    } else {
        let pass_raw = if body.password.trim().is_empty() { "1234" } else { body.password.trim() };
        let pass_hash = hash_secret(pass_raw).map_err(AppError::Internal)?;
        let pin_hash = body.pin.as_deref().filter(|s| !s.is_empty()).map(hash_secret).transpose().map_err(AppError::Internal)?;
        let new_qr = format!(
            "{:016X}",
            uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF_FFFF_FFFF
        );
        sqlx::query(
            "INSERT INTO operators (code, full_name_enc, rfid_enc, rfid_blind_idx, wage_grade_enc, password_hash, pin_hash, role_code, default_plant_code, custom_permissions_json, qr_token, active)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&body.code).bind(name_enc).bind(rfid_enc).bind(rfid_idx).bind(grade_enc)
        .bind(pass_hash).bind(pin_hash).bind(&body.role_code).bind(&body.default_plant_code).bind(&custom_json).bind(&new_qr).bind(if body.active { 1 } else { 0 })
        .execute(&state.db).await?;
    }

    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "OPERATOR_UPSERT", "operators", &body.code, None, Some(format!(r#"{{"role":"{}"}}"#, body.role_code))).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_roles(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<RoleDto>>> {
    let rows = sqlx::query("SELECT code, name, permissions_json FROM roles ORDER BY code")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| RoleDto {
                code: r.get("code"),
                name: r.get("name"),
                permissions: serde_json::from_str(&r.get::<String, _>("permissions_json")).unwrap_or_default(),
            })
            .collect(),
    ))
}

pub async fn upsert_role(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<RoleDto>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES])?;
    let perms_json = serde_json::to_string(&body.permissions).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO roles (code, name, permissions_json) VALUES (?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name, permissions_json = excluded.permissions_json",
    )
    .bind(&body.code)
    .bind(&body.name)
    .bind(&perms_json)
    .execute(&state.db)
    .await?;

    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "ROLE_UPSERT", "roles", &body.code, None, Some(perms_json)).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn permissions_catalog(_user: AuthUser) -> Json<Vec<Value>> {
    Json(
        all_permissions_catalog()
            .into_iter()
            .map(|(k, lbl)| json!({ "key": k, "label": lbl }))
            .collect(),
    )
}

// --- ITEMS, WORK ORDERS, OPERATIONS, BOM CRUD ---

pub async fn list_items(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<ItemDto>>> {
    let rows = sqlx::query(
        "SELECT i.code, i.name, i.unit, i.allow_negative_stock,
                CAST(COALESCE(i.min_stock_qty, 0.0) AS REAL) as min_q,
                CAST(COALESCE((SELECT SUM(free_qty) FROM inventory_lots WHERE item_code = i.code), 0.0) AS REAL) as total_free
         FROM items i ORDER BY i.code",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| ItemDto {
                code: r.get("code"),
                name: r.get("name"),
                unit: r.get("unit"),
                allow_negative_stock: r.get::<i64, _>("allow_negative_stock") == 1,
                total_free_stock: r.get("total_free"),
                min_stock_qty: r.get("min_q"),
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct UpsertItemBody {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub allow_negative_stock: bool,
    #[serde(default)]
    pub min_stock_qty: f64,
}

pub async fn upsert_item(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpsertItemBody>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    sqlx::query(
        "INSERT INTO items (code, name, unit, allow_negative_stock, min_stock_qty) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name, unit = excluded.unit, allow_negative_stock = excluded.allow_negative_stock, min_stock_qty = excluded.min_stock_qty",
    )
    .bind(&body.code)
    .bind(&body.name)
    .bind(&body.unit)
    .bind(if body.allow_negative_stock { 1 } else { 0 })
    .bind(body.min_stock_qty.max(0.0))
    .execute(&state.db)
    .await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "ITEM_UPSERT", "items", &body.code, None, None).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ToggleNegativeStockBody {
    pub allow_negative_stock: bool,
}

pub async fn toggle_item_negative_stock(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(body): Json<ToggleNegativeStockBody>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_INV_NEGATIVE_STOCK])?;
    let res = sqlx::query("UPDATE items SET allow_negative_stock = ? WHERE code = ?")
        .bind(if body.allow_negative_stock { 1 } else { 0 })
        .bind(&code)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Termék nem található".into()));
    }
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "ITEM_NEGATIVE_STOCK",
        "items",
        &code,
        None,
        Some(format!(r#"{{"allow_negative_stock":{}}}"#, body.allow_negative_stock)),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_work_orders(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<WorkOrderDto>>> {
    let rows = sqlx::query(
        "SELECT w.gyr_id, w.gyr_number, w.item_code, i.name as item_name, w.ordered_qty, w.due_date, w.status, w.radan_sent
         FROM work_orders w LEFT JOIN items i ON i.code = w.item_code
         ORDER BY w.due_date DESC, w.gyr_id DESC LIMIT 300",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| WorkOrderDto {
                gyr_id: r.get("gyr_id"),
                gyr_number: r.get("gyr_number"),
                item_code: r.get("item_code"),
                item_name: r.get("item_name"),
                ordered_qty: r.get("ordered_qty"),
                due_date: r.get("due_date"),
                status: r.get("status"),
                radan_sent: r.get::<i64, _>("radan_sent") == 1,
            })
            .collect(),
    ))
}

pub async fn upsert_work_order(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<WorkOrderDto>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    sqlx::query(
        "INSERT INTO work_orders (gyr_id, gyr_number, item_code, ordered_qty, due_date, status, radan_sent)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(gyr_id) DO UPDATE SET gyr_number = excluded.gyr_number, item_code = excluded.item_code,
         ordered_qty = excluded.ordered_qty, due_date = excluded.due_date, status = excluded.status, radan_sent = excluded.radan_sent",
    )
    .bind(&body.gyr_id).bind(&body.gyr_number).bind(&body.item_code)
    .bind(body.ordered_qty).bind(&body.due_date).bind(&body.status).bind(if body.radan_sent { 1 } else { 0 })
    .execute(&state.db).await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "WO_UPSERT", "work_orders", &body.gyr_id, None, serde_json::to_string(&body).ok()).await?;
    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "*".into(),
        action: format!("WO_UPDATED:{}", body.gyr_id),
    });
    Ok(Json(json!({ "ok": true })))
}

pub async fn upsert_operation(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<OperationUpsertDto>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    sqlx::query(
        "INSERT INTO operations (gyr_id, op_number, op_name, workstation_code, machine_code, is_key_op, std_time_sec_per_unit, planned_setup_sec, open_qty, status, notes)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(gyr_id, op_number) DO UPDATE SET op_name = excluded.op_name, workstation_code = excluded.workstation_code,
         machine_code = excluded.machine_code, is_key_op = excluded.is_key_op, std_time_sec_per_unit = excluded.std_time_sec_per_unit,
         planned_setup_sec = excluded.planned_setup_sec, open_qty = excluded.open_qty, status = excluded.status, notes = excluded.notes",
    )
    .bind(&body.gyr_id).bind(body.op_number).bind(&body.op_name).bind(&body.workstation_code)
    .bind(&body.machine_code).bind(if body.is_key_op { 1 } else { 0 })
    .bind(body.std_time_sec_per_unit).bind(body.planned_setup_sec)
    .bind(body.open_qty).bind(&body.status).bind(&body.notes)
    .execute(&state.db).await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "OP_UPSERT", "operations", &format!("{}:{}", body.gyr_id, body.op_number), None, serde_json::to_string(&body).ok()).await?;
    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: body.workstation_code.clone(),
        action: format!("OP_UPDATED:{}:{}", body.gyr_id, body.op_number),
    });
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_bom(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<BomComponentUpsertDto>>> {
    let rows = sqlx::query("SELECT gyr_id, op_number, component_item_code, qty_per_unit FROM bom_components ORDER BY gyr_id, op_number")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| BomComponentUpsertDto {
                gyr_id: r.get("gyr_id"),
                op_number: r.get("op_number"),
                component_item_code: r.get("component_item_code"),
                qty_per_unit: r.get("qty_per_unit"),
            })
            .collect(),
    ))
}

pub async fn upsert_bom(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<BomComponentUpsertDto>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    let exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM bom_components WHERE gyr_id = ? AND op_number = ? AND component_item_code = ?",
    )
    .bind(&body.gyr_id).bind(body.op_number).bind(&body.component_item_code)
    .fetch_one(&state.db).await?;
    if exists > 0 {
        sqlx::query("UPDATE bom_components SET qty_per_unit = ? WHERE gyr_id = ? AND op_number = ? AND component_item_code = ?")
            .bind(body.qty_per_unit).bind(&body.gyr_id).bind(body.op_number).bind(&body.component_item_code)
            .execute(&state.db).await?;
    } else {
        sqlx::query("INSERT INTO bom_components (gyr_id, op_number, component_item_code, qty_per_unit) VALUES (?, ?, ?, ?)")
            .bind(&body.gyr_id).bind(body.op_number).bind(&body.component_item_code).bind(body.qty_per_unit)
            .execute(&state.db).await?;
    }
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "BOM_UPSERT", "bom_components", &format!("{}:{}:{}", body.gyr_id, body.op_number, body.component_item_code), None, serde_json::to_string(&body).ok()).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_all_downtime_reasons(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<DowntimeReasonDto>>> {
    let rows = sqlx::query("SELECT code, description, category, is_planned, active FROM downtime_reasons ORDER BY code")
        .fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|r| DowntimeReasonDto {
        code: r.get("code"),
        description: r.get("description"),
        category: r.get("category"),
        is_planned: r.get::<i64, _>("is_planned") == 1,
        active: r.get::<i64, _>("active") == 1,
    }).collect()))
}

pub async fn list_all_scrap_reasons(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<ScrapReasonDto>>> {
    let rows = sqlx::query("SELECT code, description, category, active FROM scrap_reasons ORDER BY code")
        .fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|r| ScrapReasonDto {
        code: r.get("code"),
        description: r.get("description"),
        category: r.get("category"),
        active: r.get::<i64, _>("active") == 1,
    }).collect()))
}

pub async fn list_shifts(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<ShiftDto>>> {
    let rows = sqlx::query("SELECT id, code, name, start_hhmm, end_hhmm, planned_minutes, active FROM shifts ORDER BY id")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| ShiftDto {
                id: r.get("id"),
                code: r.get("code"),
                name: r.get("name"),
                start_hhmm: r.get("start_hhmm"),
                end_hhmm: r.get("end_hhmm"),
                planned_minutes: r.get("planned_minutes"),
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

pub async fn create_shift(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ShiftDto>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    sqlx::query(
        "INSERT INTO shifts (code, name, start_hhmm, end_hhmm, planned_minutes, active) VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET name = excluded.name, start_hhmm = excluded.start_hhmm, end_hhmm = excluded.end_hhmm, planned_minutes = excluded.planned_minutes, active = excluded.active",
    )
    .bind(&body.code).bind(&body.name).bind(&body.start_hhmm).bind(&body.end_hhmm).bind(body.planned_minutes).bind(if body.active { 1 } else { 0 })
    .execute(&state.db).await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "SHIFT_UPSERT", "shifts", &body.code, None, serde_json::to_string(&body).ok()).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_breaks(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Vec<BreakDto>>> {
    let rows = sqlx::query("SELECT id, hall_code, shift_code, name, start_hhmm, end_hhmm, is_paid, auto_deduct, active FROM breaks ORDER BY start_hhmm")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| BreakDto {
                id: r.get("id"),
                hall_code: r.get("hall_code"),
                shift_code: r.get("shift_code"),
                name: r.get("name"),
                start_hhmm: r.get("start_hhmm"),
                end_hhmm: r.get("end_hhmm"),
                is_paid: r.get::<i64, _>("is_paid") == 1,
                auto_deduct: r.get::<i64, _>("auto_deduct") == 1,
                active: r.get::<i64, _>("active") == 1,
            })
            .collect(),
    ))
}

pub async fn create_break(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<BreakDto>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let id = if body.id > 0 {
        sqlx::query(
            "UPDATE breaks SET hall_code = ?, shift_code = ?, name = ?, start_hhmm = ?, end_hhmm = ?, is_paid = ?, auto_deduct = ?, active = ? WHERE id = ?",
        )
        .bind(&body.hall_code)
        .bind(&body.shift_code)
        .bind(&body.name)
        .bind(&body.start_hhmm)
        .bind(&body.end_hhmm)
        .bind(if body.is_paid { 1 } else { 0 })
        .bind(if body.auto_deduct { 1 } else { 0 })
        .bind(if body.active { 1 } else { 0 })
        .bind(body.id)
        .execute(&state.db)
        .await?;
        body.id
    } else {
        let res = sqlx::query(
            "INSERT INTO breaks (hall_code, shift_code, name, start_hhmm, end_hhmm, is_paid, auto_deduct, active) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&body.hall_code)
        .bind(&body.shift_code)
        .bind(&body.name)
        .bind(&body.start_hhmm)
        .bind(&body.end_hhmm)
        .bind(if body.is_paid { 1 } else { 0 })
        .bind(if body.auto_deduct { 1 } else { 0 })
        .bind(if body.active { 1 } else { 0 })
        .execute(&state.db)
        .await?;
        res.last_insert_rowid()
    };
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "BREAK_UPSERT", "breaks", &id.to_string(), None, serde_json::to_string(&body).ok()).await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
pub struct DowntimeReasonBody {
    pub code: String,
    pub description: String,
    pub category: String,
    pub is_planned: bool,
    pub active: bool,
}

pub async fn upsert_downtime_reason(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<DowntimeReasonBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    sqlx::query(
        "INSERT INTO downtime_reasons (code, description, category, is_planned, active) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET description = excluded.description, category = excluded.category, is_planned = excluded.is_planned, active = excluded.active",
    )
    .bind(&body.code).bind(&body.description).bind(&body.category)
    .bind(if body.is_planned { 1 } else { 0 }).bind(if body.active { 1 } else { 0 })
    .execute(&state.db).await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "DOWNTIME_REASON_UPSERT", "downtime_reasons", &body.code, None, Some(format!(r#"{{"desc":"{}"}}"#, body.description))).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ScrapReasonBody {
    pub code: String,
    pub description: String,
    pub category: String,
    pub active: bool,
}

pub async fn upsert_scrap_reason(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ScrapReasonBody>,
) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    sqlx::query(
        "INSERT INTO scrap_reasons (code, description, category, active) VALUES (?, ?, ?, ?)
         ON CONFLICT(code) DO UPDATE SET description = excluded.description, category = excluded.category, active = excluded.active",
    )
    .bind(&body.code).bind(&body.description).bind(&body.category).bind(if body.active { 1 } else { 0 })
    .execute(&state.db).await?;
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "SCRAP_REASON_UPSERT", "scrap_reasons", &body.code, None, Some(format!(r#"{{"desc":"{}"}}"#, body.description))).await?;
    Ok(Json(json!({ "ok": true })))
}

// --- DELETE / DEACTIVATE HANDLERS FOR FULL CRUD ---

async fn delete_or_deactivate_code(
    state: &AppState,
    user: &AuthUser,
    table: &str,
    code_col: &str,
    code: &str,
    has_active_col: bool,
) -> AppResult<Json<Value>> {
    let del_sql = format!("DELETE FROM {table} WHERE {code_col} = ?");
    match sqlx::query(&del_sql).bind(code).execute(&state.db).await {
        Ok(res) if res.rows_affected() > 0 => {
            record_audit(state, Some(user.operator_id), Some(&user.code), &user.source_ip, "DELETE", table, code, None, None).await?;
            Ok(Json(json!({ "action": "deleted" })))
        }
        Ok(_) => Err(AppError::NotFound(format!("{table} ({code}) nem található"))),
        Err(_) if has_active_col => {
            let deact_sql = format!("UPDATE {table} SET active = 0 WHERE {code_col} = ?");
            sqlx::query(&deact_sql).bind(code).execute(&state.db).await?;
            record_audit(state, Some(user.operator_id), Some(&user.code), &user.source_ip, "DEACTIVATE", table, code, None, Some(r#"{"reason":"fk_referenced"}"#.into())).await?;
            Ok(Json(json!({ "action": "deactivated" })))
        }
        Err(e) => Err(AppError::Conflict(format!("Nem törölhető, mert hivatkozik rá más rekord ({e})"))),
    }
}

pub async fn delete_plant(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    delete_or_deactivate_code(&state, &user, "plants", "code", &code, true).await
}

pub async fn delete_hall(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    delete_or_deactivate_code(&state, &user, "halls", "code", &code, true).await
}

pub async fn delete_workstation(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    delete_or_deactivate_code(&state, &user, "workstations", "code", &code, true).await
}

pub async fn delete_operator(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES])?;
    if code == user.code {
        return Err(AppError::Conflict("Saját bejelentkezett fiókodat nem törölheted.".into()));
    }
    let res = delete_or_deactivate_code(&state, &user, "operators", "code", &code, true).await?;
    // Terminate any active sessions for deleted/deactivated user
    let _ = sqlx::query("UPDATE user_sessions SET is_active = 0, terminated_reason = 'USER_REMOVED' WHERE operator_id IN (SELECT id FROM operators WHERE code = ?)")
        .bind(&code)
        .execute(&state.db)
        .await;
    Ok(res)
}

pub async fn delete_role(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES])?;
    if code == "ADMIN" || code == "OPERATOR" {
        return Err(AppError::Conflict("Az alaprendszeri ADMIN és OPERATOR szerepkör nem törölhető.".into()));
    }
    delete_or_deactivate_code(&state, &user, "roles", "code", &code, false).await
}

pub async fn delete_item(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    delete_or_deactivate_code(&state, &user, "items", "code", &code, false).await
}

pub async fn delete_work_order(State(state): State<AppState>, user: AuthUser, Path(gyr_id): Path<String>) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    delete_or_deactivate_code(&state, &user, "work_orders", "gyr_id", &gyr_id, false).await
}

pub async fn delete_operation(State(state): State<AppState>, user: AuthUser, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    match sqlx::query("DELETE FROM operations WHERE id = ?").bind(id).execute(&state.db).await {
        Ok(r) if r.rows_affected() > 0 => {
            record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "DELETE", "operations", &id.to_string(), None, None).await?;
            state.ws_hub.broadcast(WsEvent::MesUpdated {
                workstation_code: "*".into(),
                action: format!("OP_DELETED:{id}"),
            });
            Ok(Json(json!({ "action": "deleted" })))
        }
        Ok(_) => Err(AppError::NotFound("Művelet nem található".into())),
        Err(e) => Err(AppError::Conflict(format!("Művelet nem törölhető (már van lejelentése): {e}"))),
    }
}

pub async fn delete_bom(
    State(state): State<AppState>,
    user: AuthUser,
    Path((gyr_id, op_number, comp_code)): Path<(String, i32, String)>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ERP_MANAGE_WORKORDERS])?;
    let r = sqlx::query("DELETE FROM bom_components WHERE gyr_id = ? AND op_number = ? AND component_item_code = ?")
        .bind(&gyr_id).bind(op_number).bind(&comp_code)
        .execute(&state.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("DBJ tétel nem található".into()));
    }
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "DELETE", "bom_components", &format!("{gyr_id}:{op_number}:{comp_code}"), None, None).await?;
    Ok(Json(json!({ "action": "deleted" })))
}

pub async fn delete_shift(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    delete_or_deactivate_code(&state, &user, "shifts", "code", &code, true).await
}

pub async fn delete_break(State(state): State<AppState>, user: AuthUser, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let r = sqlx::query("DELETE FROM breaks WHERE id = ?").bind(id).execute(&state.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Szünet nem található".into()));
    }
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "DELETE", "breaks", &id.to_string(), None, None).await?;
    Ok(Json(json!({ "action": "deleted" })))
}

pub async fn delete_downtime_reason(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    delete_or_deactivate_code(&state, &user, "downtime_reasons", "code", &code, true).await
}

pub async fn delete_scrap_reason(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    delete_or_deactivate_code(&state, &user, "scrap_reasons", "code", &code, true).await
}

pub async fn delete_printer(State(state): State<AppState>, user: AuthUser, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let r = sqlx::query("DELETE FROM printers WHERE id = ?").bind(id).execute(&state.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Nyomtató nem található".into()));
    }
    record_audit(&state, Some(user.operator_id), Some(&user.code), &user.source_ip, "DELETE", "printers", &id.to_string(), None, None).await?;
    Ok(Json(json!({ "action": "deleted" })))
}

pub async fn get_server_logs(user: AuthUser) -> AppResult<Json<Value>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let raw = std::fs::read_to_string("logs/mes_server.log").unwrap_or_default();
    let lines: Vec<&str> = raw.lines().rev().take(300).collect();
    let ordered: Vec<&str> = lines.into_iter().rev().collect();
    Ok(Json(json!({ "lines": ordered })))
}

// --- UNIVERSAL CSV ENGINE ---

pub async fn csv_entities(_user: AuthUser) -> Json<Vec<&'static str>> {
    Json(csv_engine::supported_entities().to_vec())
}

pub async fn csv_template(
    _user: AuthUser,
    Path(entity): Path<String>,
) -> AppResult<Response> {
    let txt = csv_engine::template_for(&entity)?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{entity}_sablon.csv\""),
        )
        .body(axum::body::Body::from(txt))
        .unwrap())
}

pub async fn csv_export(
    State(state): State<AppState>,
    user: AuthUser,
    Path(entity): Path<String>,
) -> AppResult<Response> {
    user.require_any(&[PERM_ADMIN_CSV, PERM_ADMIN_FULL_SYSTEM])?;
    let txt = csv_engine::export_entity(&state, &entity).await?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{entity}_export.csv\""),
        )
        .body(axum::body::Body::from(txt))
        .unwrap())
}

pub async fn csv_import(
    State(state): State<AppState>,
    user: AuthUser,
    Path(entity): Path<String>,
    Json(req): Json<CsvImportRequest>,
) -> AppResult<Json<CsvImportResult>> {
    user.require_any(&[PERM_ADMIN_CSV, PERM_ADMIN_FULL_SYSTEM])?;
    let res = csv_engine::import_entity(
        &state,
        &entity,
        &req.csv_content,
        req.dry_run,
        user.operator_id,
        &user.code,
        &user.source_ip,
    )
    .await?;
    Ok(Json(res))
}

// --- AUDIT LOG & INTEGRITY VERIFICATION ---

pub async fn list_audit(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<AuditLogDto>>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    Ok(Json(list_audit_logs(&state, 300).await?))
}

pub async fn verify_audit(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<AuditVerifyResponse>> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    Ok(Json(verify_audit_chain(&state).await?))
}

fn build_operator_qr_zpl(code: &str, full_name: &str, role_code: &str, qr_payload: &str) -> String {
    format!(
        "^XA\n^PW520\n^LL320\n^FO28,24^BQN,2,6\n^FDQA,{qr_payload}^FS\n^FO240,40^A0N,34,34^FD{code}^FS\n^FO240,90^A0N,26,26^FD{full_name}^FS\n^FO240,130^A0N,22,22^FD{role_code}^FS\n^FO240,180^A0N,18,18^FDMES Belepokartya^FS\n^XZ"
    )
}

pub async fn get_operator_qr_card(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
) -> AppResult<Json<OperatorQrCardDto>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES, PERM_USERS_VIEW])?;
    let row = sqlx::query(
        "SELECT id, code, full_name_enc, role_code, qr_token FROM operators WHERE code = ?",
    )
    .bind(&code)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Ismeretlen dolgozó: {code}")))?;

    let op_id: i64 = row.get("id");
    let op_code: String = row.get("code");
    let full_name = state
        .vault
        .decrypt(&row.get::<String, _>("full_name_enc"))
        .unwrap_or_else(|_| op_code.clone());
    let role_code: String = row.get("role_code");
    let mut qr_tok: String = row
        .get::<Option<String>, _>("qr_token")
        .unwrap_or_default();
    if qr_tok.trim().is_empty() {
        qr_tok = format!(
            "{:016X}",
            uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF_FFFF_FFFF
        );
        sqlx::query("UPDATE operators SET qr_token = ? WHERE id = ?")
            .bind(&qr_tok)
            .bind(op_id)
            .execute(&state.db)
            .await?;
    }
    let qr_payload = format!("MESQR:{op_code}:{qr_tok}");
    let zpl_label = build_operator_qr_zpl(&op_code, &full_name, &role_code, &qr_payload);
    Ok(Json(OperatorQrCardDto {
        operator_code: op_code,
        full_name,
        role_code,
        qr_payload,
        zpl_label,
    }))
}

pub async fn regenerate_operator_qr_token(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
) -> AppResult<Json<OperatorQrCardDto>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES])?;
    let row = sqlx::query(
        "SELECT id, code, full_name_enc, role_code FROM operators WHERE code = ?",
    )
    .bind(&code)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Ismeretlen dolgozó: {code}")))?;

    let op_id: i64 = row.get("id");
    let op_code: String = row.get("code");
    let full_name = state
        .vault
        .decrypt(&row.get::<String, _>("full_name_enc"))
        .unwrap_or_else(|_| op_code.clone());
    let role_code: String = row.get("role_code");
    let new_tok = format!(
        "{:016X}",
        uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF_FFFF_FFFF
    );
    sqlx::query("UPDATE operators SET qr_token = ? WHERE id = ?")
        .bind(&new_tok)
        .bind(op_id)
        .execute(&state.db)
        .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "OPERATOR_QR_REGEN",
        "operators",
        &op_code,
        None,
        Some(r#"{"qr_token":"***REGENERATED***"}"#.into()),
    )
    .await?;

    let qr_payload = format!("MESQR:{op_code}:{new_tok}");
    let zpl_label = build_operator_qr_zpl(&op_code, &full_name, &role_code, &qr_payload);
    Ok(Json(OperatorQrCardDto {
        operator_code: op_code,
        full_name,
        role_code,
        qr_payload,
        zpl_label,
    }))
}
pub async fn list_terminals(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<TerminalInfoDto>>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_ADMIN_USERS_ROLES,
        PERM_USERS_VIEW,
    ])?;

    let ws_live = state.ws_hub.connected_clients_snapshot().await;
    let rows = sqlx::query(
        "SELECT client_instance_id, custom_name, ip_address, device_info, workstation_code,
                last_operator_code, last_operator_name, last_seen_at, first_seen_at
         FROM terminals
         ORDER BY last_seen_at DESC",
    )
    .fetch_all(&state.db)
    .await?;

    let mut seen_ids = std::collections::HashSet::new();
    let mut out: Vec<TerminalInfoDto> = rows
        .into_iter()
        .map(|r| {
            let cid: String = r.get("client_instance_id");
            seen_ids.insert(cid.clone());
            let live = ws_live.get(&cid);
            TerminalInfoDto {
                client_instance_id: cid,
                custom_name: r
                    .get::<Option<String>, _>("custom_name")
                    .filter(|s| !s.trim().is_empty()),
                ip_address: live
                    .map(|l| l.ip_address.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| r.get("ip_address")),
                device_info: r.get("device_info"),
                workstation_code: live
                    .and_then(|l| l.workstation_code.clone())
                    .or_else(|| r.get("workstation_code")),
                last_operator_code: r.get("last_operator_code"),
                last_operator_name: r.get("last_operator_name"),
                online: live.is_some(),
                last_seen_at: r.get("last_seen_at"),
                first_seen_at: r.get("first_seen_at"),
            }
        })
        .collect();

    for (cid, l) in ws_live {
        if !seen_ids.contains(&cid) {
            out.push(TerminalInfoDto {
                client_instance_id: cid,
                custom_name: None,
                ip_address: l.ip_address,
                device_info: String::new(),
                workstation_code: l.workstation_code,
                last_operator_code: None,
                last_operator_name: None,
                online: true,
                last_seen_at: chrono::Utc::now().to_rfc3339(),
                first_seen_at: chrono::Utc::now().to_rfc3339(),
            });
        }
    }

    out.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| b.last_seen_at.cmp(&a.last_seen_at)));
    Ok(Json(out))
}

pub async fn rename_terminal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(client_id): Path<String>,
    Json(body): Json<RenameTerminalRequest>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES])?;
    let cid = client_id.trim();
    if cid.is_empty() {
        return Err(AppError::BadRequest("Üres kliens azonosító".into()));
    }
    let clean_name = body.custom_name.trim().to_string();
    let custom_opt = if clean_name.is_empty() {
        None
    } else {
        Some(clean_name.clone())
    };
    let ws_opt = body
        .workstation_code
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO terminals (client_instance_id, custom_name, ip_address, device_info, workstation_code, last_seen_at, first_seen_at)
         VALUES (?, ?, '', '', ?, ?, ?)
         ON CONFLICT(client_instance_id) DO UPDATE SET
            custom_name = excluded.custom_name,
            workstation_code = COALESCE(excluded.workstation_code, terminals.workstation_code)",
    )
    .bind(cid)
    .bind(&custom_opt)
    .bind(&ws_opt)
    .bind(&now)
    .bind(&now)
    .execute(&state.db)
    .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "RENAME_TERMINAL",
        "terminals",
        cid,
        None,
        Some(serde_json::to_string(&body).unwrap_or_default()),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::TerminalRenamed {
        client_instance_id: cid.to_string(),
        custom_name: custom_opt.clone(),
        workstation_code: ws_opt.clone(),
    });

    Ok(Json(json!({
        "ok": true,
        "client_instance_id": cid,
        "custom_name": custom_opt,
        "workstation_code": ws_opt,
    })))
}

pub async fn print_operator_qr(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(body): Json<PrintOperatorQrRequest>,
) -> AppResult<Json<Value>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_ADMIN_USERS_ROLES,
        PERM_USERS_VIEW,
    ])?;

    let pr = sqlx::query("SELECT name, ip_address, port FROM printers WHERE id = ?")
        .bind(body.printer_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Kiválasztott nyomtató nem található".into()))?;

    let row = sqlx::query(
        "SELECT id, code, full_name_enc, role_code, qr_token FROM operators WHERE code = ?",
    )
    .bind(&code)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Ismeretlen dolgozó: {code}")))?;

    let op_id: i64 = row.get("id");
    let op_code: String = row.get("code");
    let full_name = state
        .vault
        .decrypt(&row.get::<String, _>("full_name_enc"))
        .unwrap_or_else(|_| op_code.clone());
    let role_code: String = row.get("role_code");
    let mut qr_tok: String = row.get::<Option<String>, _>("qr_token").unwrap_or_default();
    if qr_tok.trim().is_empty() {
        qr_tok = format!(
            "{:016X}",
            uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF_FFFF_FFFF
        );
        sqlx::query("UPDATE operators SET qr_token = ? WHERE id = ?")
            .bind(&qr_tok)
            .bind(op_id)
            .execute(&state.db)
            .await?;
    }

    let qr_payload = format!("MESQR:{op_code}:{qr_tok}");
    let copies = body.copies.clamp(1, 20);
    let base_zpl = build_operator_qr_zpl(&op_code, &full_name, &role_code, &qr_payload);
    let zpl_with_copies = base_zpl.replacen("^XZ", &format!("^PQ{copies}\n^XZ"), 1);

    let p_name: String = pr.get("name");
    let ip: String = pr.get("ip_address");
    let port: u16 = pr.get::<i64, _>("port") as u16;
    let send_res = send_zpl_to_network_printer(&ip, port, &zpl_with_copies).await;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "PRINT_OPERATOR_QR",
        "operators",
        &op_code,
        None,
        Some(format!(
            r#"{{"printer":"{p_name}","ip":"{ip}:{port}","copies":{copies},"sent":{}}}"#,
            send_res.is_ok()
        )),
    )
    .await?;

    match send_res {
        Ok(()) => Ok(Json(json!({
            "sent": true,
            "message": format!("{op_code} QR belépőkártyája elküldve a(z) {p_name} ({ip}:{port}) nyomtatóra ({copies} példány)."),
            "zpl_preview": zpl_with_copies,
        }))),
        Err(err) => Ok(Json(json!({
            "sent": false,
            "message": format!("A(z) {p_name} ({ip}:{port}) nyomtató nem érhető el ({err}). ZPL kód kimásolható."),
            "zpl_preview": zpl_with_copies,
        }))),
    }
}

pub async fn list_floor_map_elements(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<FloorMapElementDto>>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_MAP_VIEW,
        PERM_MAP_EDIT,
        PERM_STATS_VIEW_PLANT,
    ])?;
    let rows = sqlx::query(
        "SELECT id, kind, label, x, y, x2, y2, w, h, rotation_deg, color_hex, stroke_width, linked_code, layer_order
         FROM floor_map_elements ORDER BY layer_order ASC, id ASC",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| FloorMapElementDto {
                id: r.get("id"),
                kind: r.get("kind"),
                label: r.get("label"),
                x: r.get("x"),
                y: r.get("y"),
                x2: r.get("x2"),
                y2: r.get("y2"),
                w: r.get("w"),
                h: r.get("h"),
                rotation_deg: r.get("rotation_deg"),
                color_hex: r.get("color_hex"),
                stroke_width: r.get("stroke_width"),
                linked_code: r.get("linked_code"),
                layer_order: r.get("layer_order"),
            })
            .collect(),
    ))
}

pub async fn save_floor_map_elements(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SaveFloorMapElementsRequest>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_MAP_EDIT])?;

    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM floor_map_elements")
        .execute(&mut *tx)
        .await?;

    for el in &body.elements {
        sqlx::query(
            "INSERT INTO floor_map_elements (kind, label, x, y, x2, y2, w, h, rotation_deg, color_hex, stroke_width, linked_code, layer_order)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&el.kind)
        .bind(&el.label)
        .bind(el.x)
        .bind(el.y)
        .bind(el.x2)
        .bind(el.y2)
        .bind(el.w)
        .bind(el.h)
        .bind(el.rotation_deg)
        .bind(&el.color_hex)
        .bind(el.stroke_width)
        .bind(&el.linked_code)
        .bind(el.layer_order)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('v33_floor_map_seeded', '1')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "FLOOR_MAP_SAVE",
        "floor_map_elements",
        "factory_floor",
        None,
        Some(format!(r#"{{"elements":{}}}"#, body.elements.len())),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "*".into(),
        action: "FLOOR_MAP_UPDATED".into(),
    });

    Ok(Json(json!({ "ok": true, "saved": body.elements.len() })))
}

pub async fn get_operators_qr_sheet(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Response> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES, PERM_USERS_VIEW])?;
    let rows = sqlx::query(
        "SELECT code, full_name_enc, role_code, default_plant_code, qr_token
         FROM operators WHERE active = 1 ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;

    let mut cards_html = String::new();
    for r in rows {
        let code: String = r.get("code");
        let name = state
            .vault
            .decrypt(&r.get::<String, _>("full_name_enc"))
            .unwrap_or_else(|_| code.clone());
        let role: String = r.get("role_code");
        let plant: String = r.get::<Option<String>, _>("default_plant_code").unwrap_or_default();
        let tok: String = r.get::<Option<String>, _>("qr_token").unwrap_or_default();
        let payload = format!("MESQR:{code}:{tok}");
        let svg_qr = match encode_qr(&payload) {
            Ok(m) => {
                let sz = m.size + 4;
                let mut rects = String::new();
                for row_i in 0..m.size {
                    for col_i in 0..m.size {
                        if m.get(row_i, col_i) {
                            rects.push_str(&format!(
                                "<rect x=\"{}\" y=\"{}\" width=\"1\" height=\"1\" fill=\"#000\"/>",
                                col_i + 2,
                                row_i + 2
                            ));
                        }
                    }
                }
                format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {sz} {sz}\" width=\"120\" height=\"120\" shape-rendering=\"crispEdges\"><rect width=\"{sz}\" height=\"{sz}\" fill=\"#fff\"/>{rects}</svg>")
            }
            Err(_) => String::from("<div style='width:120px;height:120px;border:1px solid #000'>QR Hiba</div>"),
        };
        cards_html.push_str(&format!(
            "<div class='card'>\
               <div class='hdr'>MES BELÉPŐKÁRTYA</div>\
               {svg_qr}\
               <div class='name'>{name}</div>\
               <div class='meta'><b>{code}</b> | {role} | Üzem: {plant}</div>\
             </div>\n"
        ));
    }

    let html = format!(
        "<!DOCTYPE html><html lang='hu'><head><meta charset='utf-8'><title>MES QR Belépőkártyák (A4)</title>\
         <style>\
         @page {{ size: A4; margin: 10mm; }}\
         body {{ font-family: 'Segoe UI', Arial, sans-serif; margin: 12px; color: #111; }}\
         .toolbar {{ margin-bottom: 12px; padding: 8px; background: #f1f5f9; border-radius: 6px; display:flex; gap:12px; align-items:center; }}\
         .grid {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }}\
         .card {{ border: 1.5px dashed #475569; border-radius: 8px; padding: 10px; text-align: center; page-break-inside: avoid; }}\
         .hdr {{ font-size: 10px; font-weight: bold; color: #0284c7; letter-spacing: 0.6px; margin-bottom: 4px; }}\
         .name {{ font-size: 13px; font-weight: bold; margin-top: 4px; }}\
         .meta {{ font-size: 11px; color: #334155; margin-top: 2px; }}\
         @media print {{ .toolbar {{ display: none; }} }}\
         </style></head><body>\
         <div class='toolbar'>\
           <button onclick='window.print()' style='padding:6px 14px;font-weight:bold;cursor:pointer'>🖨 Nyomtatás / Mentés PDF-ként (A4)</button>\
           <span>Készítette: Titusz&AG MES — Valamennyi aktív dolgozó QR belépőkártyája</span>\
         </div>\
         <div class='grid'>{cards_html}</div></body></html>"
    );

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(axum::body::Body::from(html))
        .unwrap())
}

pub async fn qad_combined_import(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CsvImportRequest>,
) -> AppResult<Json<QadImportResultDto>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_CSV, PERM_ERP_MANAGE_WORKORDERS])?;
    Ok(Json(
        csv_engine::import_qad_combined(
            &state,
            &body.csv_content,
            body.dry_run,
            user.operator_id,
            &user.code,
            &user.source_ip,
        )
        .await?,
    ))
}

fn _unused_olm_mode_check(_m: OlmMode) {}
