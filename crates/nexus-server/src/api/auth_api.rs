use crate::audit::record_audit;
use crate::auth::{create_jwt, verify_secret, AuthUser, PeerIp};
use crate::error::{AppError, AppResult};
use crate::services::olm_service::{clock_in, get_active_attendance, get_effective_olm_mode};
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    Json,
};
use chrono::Utc;
use nexus_core::crypto::CryptoVault;
use nexus_core::models::{
    LoginRequest, LoginResponse, OperatorDirectoryDto, OperatorDto, SwitchWorkstationRequest,
    TerminalIdentityDto, WorkstationDto, WsEvent,
};
use nexus_core::permissions::{PERM_ADMIN_FULL_SYSTEM, PERM_USERS_VIEW};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct TerminalMeQuery {
    pub client_id: String,
    pub workstation: Option<String>,
    pub device_info: Option<String>,
}

#[derive(Deserialize)]
pub struct HeartbeatQuery {
    pub client_id: Option<String>,
    pub workstation: Option<String>,
}

/// Registers or updates a terminal's IP address, workstation, and last seen operator; returns custom_name if assigned.
pub async fn upsert_terminal_seen(
    state: &AppState,
    client_instance_id: &str,
    ip_address: &str,
    device_info: Option<&str>,
    workstation_code: Option<&str>,
    operator_code: Option<&str>,
    operator_name: Option<&str>,
) -> AppResult<Option<String>> {
    let cid = client_instance_id.trim();
    if cid.is_empty() {
        return Ok(None);
    }
    let now = Utc::now().to_rfc3339();
    let ws = workstation_code.map(|s| s.trim()).filter(|s| !s.is_empty());
    let dev = device_info.map(|s| s.trim()).filter(|s| !s.is_empty());
    let op_c = operator_code.map(|s| s.trim()).filter(|s| !s.is_empty());
    let op_n = operator_name.map(|s| s.trim()).filter(|s| !s.is_empty());

    sqlx::query(
        "INSERT INTO terminals (client_instance_id, ip_address, device_info, workstation_code, last_operator_code, last_operator_name, last_seen_at, first_seen_at)
         VALUES (?, ?, COALESCE(?, ''), ?, ?, ?, ?, ?)
         ON CONFLICT(client_instance_id) DO UPDATE SET
            ip_address = excluded.ip_address,
            device_info = CASE WHEN ? IS NOT NULL THEN ? ELSE terminals.device_info END,
            workstation_code = COALESCE(excluded.workstation_code, terminals.workstation_code),
            last_operator_code = COALESCE(excluded.last_operator_code, terminals.last_operator_code),
            last_operator_name = COALESCE(excluded.last_operator_name, terminals.last_operator_name),
            last_seen_at = excluded.last_seen_at",
    )
    .bind(cid)
    .bind(ip_address)
    .bind(dev)
    .bind(ws)
    .bind(op_c)
    .bind(op_n)
    .bind(&now)
    .bind(&now)
    .bind(dev)
    .bind(dev)
    .execute(&state.db)
    .await?;

    let row = sqlx::query("SELECT custom_name FROM terminals WHERE client_instance_id = ?")
        .bind(cid)
        .fetch_optional(&state.db)
        .await?;
    Ok(row
        .and_then(|r| r.get::<Option<String>, _>("custom_name"))
        .filter(|s| !s.trim().is_empty()))
}

pub async fn terminal_identity(
    PeerIp(ip_address): PeerIp,
    State(state): State<AppState>,
    Query(q): Query<TerminalMeQuery>,
) -> AppResult<Json<TerminalIdentityDto>> {
    let custom_name = upsert_terminal_seen(
        &state,
        &q.client_id,
        &ip_address,
        q.device_info.as_deref(),
        q.workstation.as_deref(),
        None,
        None,
    )
    .await?;
    let ws = sqlx::query_scalar::<_, Option<String>>(
        "SELECT workstation_code FROM terminals WHERE client_instance_id = ?",
    )
    .bind(q.client_id.trim())
    .fetch_optional(&state.db)
    .await?
    .flatten();
    Ok(Json(TerminalIdentityDto {
        client_instance_id: q.client_id,
        custom_name,
        workstation_code: ws,
        ip_address,
    }))
}

pub async fn health(State(state): State<AppState>) -> Json<Value> {
    let clients = state.ws_hub.connected_count().await;
    let lan_urls = crate::network::lan_http_urls(state.config.server.port);
    Json(json!({
        "status": "ok",
        "service": "nexus-server",
        "version": "3.0.0",
        "connected_ws_clients": clients,
        "lan_urls": lan_urls,
        "server_time": Utc::now(),
    }))
}

pub async fn public_workstations(State(state): State<AppState>) -> AppResult<Json<Vec<WorkstationDto>>> {
    let rows = sqlx::query(
        "SELECT code, name, plant_code, hall_code, flow_x, flow_y, allow_parallel_jobs, require_competency, active
         FROM workstations WHERE active = 1 ORDER BY code",
    )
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

pub async fn login(
    PeerIp(client_ip): PeerIp,
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> AppResult<Json<LoginResponse>> {
    let key = req.username_or_code.trim();

    let (op_row, qr_verified) = if let Some(rest) = key.strip_prefix("MESQR:") {
        let mut parts = rest.splitn(2, ':');
        let qr_code = parts.next().unwrap_or("").trim();
        let qr_tok = parts.next().unwrap_or("").trim();
        if qr_code.is_empty() || qr_tok.is_empty() {
            return Err(AppError::Unauthorized("Érvénytelen QR belépőkód formátum".into()));
        }
        let row = sqlx::query(
            "SELECT o.id, o.code, o.full_name_enc, o.rfid_enc, o.wage_grade_enc,
                    o.password_hash, o.pin_hash, o.role_code, o.default_plant_code, o.active,
                    o.custom_permissions_json, r.permissions_json
             FROM operators o
             JOIN roles r ON r.code = o.role_code
             WHERE o.code = ? AND o.qr_token = ?",
        )
        .bind(qr_code)
        .bind(qr_tok)
        .fetch_optional(&state.db)
        .await?;
        let Some(row) = row else {
            tracing::warn!("[LOGIN_FAILED] Érvénytelen vagy visszavont QR kód: {qr_code}");
            let _ = record_audit(
                &state,
                None,
                Some(qr_code),
                "local",
                "LOGIN_FAILED",
                "operators",
                qr_code,
                None,
                Some(r#"{"reason":"invalid_qr_token"}"#.into()),
            )
            .await;
            return Err(AppError::Unauthorized("Érvénytelen vagy visszavont QR belépőkód!".into()));
        };
        (row, true)
    } else {
        let blind_idx = CryptoVault::blind_index(key);
        let row = sqlx::query(
            "SELECT o.id, o.code, o.full_name_enc, o.rfid_enc, o.wage_grade_enc,
                    o.password_hash, o.pin_hash, o.role_code, o.default_plant_code, o.active,
                    o.custom_permissions_json, r.permissions_json
             FROM operators o
             JOIN roles r ON r.code = o.role_code
             WHERE o.code = ? OR o.rfid_blind_idx = ?",
        )
        .bind(key)
        .bind(&blind_idx)
        .fetch_optional(&state.db)
        .await?;

        let Some(row) = row else {
            tracing::warn!("[LOGIN_FAILED] Ismeretlen felhasználó/RFID: {key}");
            let _ = record_audit(
                &state,
                None,
                Some(key),
                "local",
                "LOGIN_FAILED",
                "operators",
                key,
                None,
                Some(r#"{"reason":"unknown_user"}"#.into()),
            )
            .await;
            return Err(AppError::Unauthorized("Ismeretlen felhasználó vagy RFID kártya".into()));
        };
        (row, false)
    };

    if op_row.get::<i64, _>("active") != 1 {
        tracing::warn!("[LOGIN_FAILED] Inaktív fiók: {key}");
        let _ = record_audit(
            &state,
            Some(op_row.get("id")),
            Some(key),
            "local",
            "LOGIN_FAILED",
            "operators",
            key,
            None,
            Some(r#"{"reason":"inactive_account"}"#.into()),
        )
        .await;
        return Err(AppError::Unauthorized("A felhasználói fiók inaktív".into()));
    }

    let pass_hash: String = op_row.get("password_hash");
    let pin_hash: Option<String> = op_row.get("pin_hash");
    let secret = req.password_or_pin.trim();

    let valid_pass = verify_secret(secret, &pass_hash);
    let valid_pin = pin_hash
        .as_deref()
        .map(|h| verify_secret(secret, h))
        .unwrap_or(false);
    // If logged in via RFID card UID or valid QR badge token
    let rfid_tap = key.starts_with("RFID-") && secret.is_empty();

    if !qr_verified && !valid_pass && !valid_pin && !rfid_tap {
        tracing::warn!("[LOGIN_FAILED] Hibás jelszó/PIN: {key}");
        let _ = record_audit(
            &state,
            Some(op_row.get("id")),
            Some(key),
            "local",
            "LOGIN_FAILED",
            "operators",
            key,
            None,
            Some(r#"{"reason":"bad_password_or_pin"}"#.into()),
        )
        .await;
        return Err(AppError::Unauthorized("Hibás jelszó vagy PIN kód".into()));
    }

    let operator_id: i64 = op_row.get("id");
    let op_code: String = op_row.get("code");
    let role_code: String = op_row.get("role_code");
    let full_name = state
        .vault
        .decrypt(&op_row.get::<String, _>("full_name_enc"))
        .unwrap_or_else(|_| op_code.clone());
    let rfid_card_uid = op_row
        .get::<Option<String>, _>("rfid_enc")
        .and_then(|e| state.vault.decrypt(&e).ok());
    let wage_grade = op_row
        .get::<Option<String>, _>("wage_grade_enc")
        .and_then(|e| state.vault.decrypt(&e).ok());
    let mut permissions: Vec<String> =
        serde_json::from_str(&op_row.get::<String, _>("permissions_json")).unwrap_or_default();
    let custom_permissions: Vec<String> =
        serde_json::from_str(&op_row.get::<String, _>("custom_permissions_json")).unwrap_or_default();
    for cp in &custom_permissions {
        if !permissions.contains(cp) {
            permissions.push(cp.clone());
        }
    }

    let ws_code = req
        .workstation_code
        .clone()
        .unwrap_or_else(|| "IDOM".to_string());
    let client_inst = req
        .client_instance_id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let device_info = req
        .device_info
        .clone()
        .unwrap_or_else(|| "Windows Desktop Client".to_string());

    let now = Utc::now().to_rfc3339();
    let sess_res = sqlx::query(
        "INSERT INTO user_sessions (operator_id, workstation_code, client_instance_id, device_info, started_at, last_heartbeat_at, is_active)
         VALUES (?, ?, ?, ?, ?, ?, 1)",
    )
    .bind(operator_id)
    .bind(&ws_code)
    .bind(&client_inst)
    .bind(&device_info)
    .bind(&now)
    .bind(&now)
    .execute(&state.db)
    .await?;

    let session_id = sess_res.last_insert_rowid();

    // Terminál IP + név nyilvántartás frissítése
    let terminal_name = upsert_terminal_seen(
        &state,
        &client_inst,
        &client_ip,
        Some(&device_info),
        Some(&ws_code),
        Some(&op_code),
        Some(&full_name),
    )
    .await?;
    let term_label = terminal_name
        .clone()
        .unwrap_or_else(|| client_inst.clone());

    // Korábbi aktív munkamenetek azonnali lezárása (ne legyen beragadó felhasználó más terminálon!)
    let old_sessions = sqlx::query(
        "SELECT id, client_instance_id, workstation_code
         FROM user_sessions
         WHERE operator_id = ? AND id != ? AND is_active = 1",
    )
    .bind(operator_id)
    .bind(session_id)
    .fetch_all(&state.db)
    .await?;

    if !old_sessions.is_empty() {
        let supersede_reason = format!(
            "Másik terminálon léptél be: {} (Munkahely: {}, IP: {})",
            term_label, ws_code, client_ip
        );
        sqlx::query(
            "UPDATE user_sessions
             SET is_active = 0, terminated_reason = ?, ended_at = ?
             WHERE operator_id = ? AND id != ? AND is_active = 1",
        )
        .bind(&supersede_reason)
        .bind(&now)
        .bind(operator_id)
        .bind(session_id)
        .execute(&state.db)
        .await?;

        for old_r in old_sessions {
            let old_sid: i64 = old_r.get("id");
            let old_cid: String = old_r.get("client_instance_id");
            tracing::info!(
                "[SESSION_SUPERSEDED] operator={} old_sid={} old_client={} -> new_client={} ({})",
                op_code, old_sid, old_cid, client_inst, client_ip
            );
            state.ws_hub.broadcast(WsEvent::SessionSuperseded {
                operator_id,
                session_id: old_sid,
                new_client_instance_id: client_inst.clone(),
                new_terminal_name: term_label.clone(),
                new_workstation_code: ws_code.clone(),
                new_ip: client_ip.clone(),
                reason: supersede_reason.clone(),
            });
        }
        let _ = record_audit(
            &state,
            Some(operator_id),
            Some(&op_code),
            &client_ip,
            "SESSION_SUPERSEDED",
            "user_sessions",
            &session_id.to_string(),
            None,
            Some(supersede_reason),
        )
        .await;
    }

    let token = create_jwt(
        &state.jwt_secret,
        operator_id,
        &op_code,
        &role_code,
        session_id,
        state.config.server.jwt_expiry_hours,
    )?;

    let olm_mode = get_effective_olm_mode(&state, Some(&ws_code)).await?;
    let mut olm_att = get_active_attendance(&state, operator_id).await?;
    if olm_att.is_none() && req.auto_olm_clock_in.unwrap_or(false) {
        olm_att = Some(clock_in(&state, operator_id, &op_code, "DE", &client_ip).await?);
    }

    record_audit(
        &state,
        Some(operator_id),
        Some(&op_code),
        &client_ip,
        "LOGIN",
        "user_sessions",
        &session_id.to_string(),
        None,
        Some(format!(r#"{{"ws":"{ws_code}","device":"{device_info}","ip":"{client_ip}"}}"#)),
    )
    .await?;

    Ok(Json(LoginResponse {
        token,
        session_id,
        operator: OperatorDto {
            id: operator_id,
            code: op_code,
            full_name,
            rfid_card_uid,
            role_code,
            default_plant_code: op_row.get("default_plant_code"),
            wage_grade,
            custom_permissions,
            active: true,
        },
        permissions,
        olm_mode,
        olm_active_attendance: olm_att,
        terminal_name,
    }))
}

pub async fn logout(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    sqlx::query(
        "UPDATE user_sessions SET is_active = 0, terminated_reason = 'USER_LOGOUT', ended_at = ? WHERE id = ?",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(user.session_id)
    .execute(&state.db)
    .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "LOGOUT",
        "user_sessions",
        &user.session_id.to_string(),
        None,
        None,
    )
    .await?;

    Ok(Json(json!({ "status": "logged_out" })))
}

pub async fn heartbeat(
    PeerIp(client_ip): PeerIp,
    State(state): State<AppState>,
    user: AuthUser,
    q: Option<Query<HeartbeatQuery>>,
) -> AppResult<Json<Value>> {
    sqlx::query("UPDATE user_sessions SET last_heartbeat_at = ? WHERE id = ?")
        .bind(Utc::now().to_rfc3339())
        .bind(user.session_id)
        .execute(&state.db)
        .await?;

    let mut terminal_name: Option<String> = None;
    if let Some(Query(hq)) = q {
        if let Some(cid) = hq.client_id.as_deref() {
            terminal_name = upsert_terminal_seen(
                &state,
                cid,
                &client_ip,
                None,
                hq.workstation.as_deref(),
                Some(&user.code),
                Some(&user.full_name),
            )
            .await
            .ok()
            .flatten();
        }
    }
    tracing::debug!("[HEARTBEAT] operator={} session_id={} ip={}", user.code, user.session_id, client_ip);
    Ok(Json(json!({
        "ok": true,
        "server_time": Utc::now(),
        "terminal_name": terminal_name,
    })))
}

pub async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let olm_att = get_active_attendance(&state, user.operator_id).await?;
    let olm_mode = get_effective_olm_mode(&state, None).await?;
    Ok(Json(json!({
        "operator_id": user.operator_id,
        "code": user.code,
        "full_name": user.full_name,
        "role_code": user.role_code,
        "permissions": user.permissions,
        "olm_mode": olm_mode,
        "olm_active_attendance": olm_att,
    })))
}

pub async fn switch_workstation(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<SwitchWorkstationRequest>,
) -> AppResult<Json<Value>> {
    let ws = req.workstation_code.trim();
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM workstations WHERE code = ? AND active = 1")
        .bind(ws)
        .fetch_one(&state.db)
        .await?;
    if exists == 0 {
        return Err(AppError::NotFound(format!("Ismeretlen vagy inaktív munkahely: {ws}")));
    }

    sqlx::query("UPDATE user_sessions SET workstation_code = ? WHERE id = ?")
        .bind(ws)
        .bind(user.session_id)
        .execute(&state.db)
        .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "WORKSTATION_SWITCH",
        "user_sessions",
        &user.session_id.to_string(),
        None,
        Some(format!(r#"{{"workstation":"{ws}"}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws.to_string(),
        action: format!("OPERATOR_MOVED:{}", user.code),
    });
    Ok(Json(json!({ "ok": true, "workstation_code": ws })))
}

/// Live directory of operators (available to Shift Lead, Admin, and operators picking co-workers for a job).
pub async fn users_directory(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<OperatorDirectoryDto>>> {
    let can_full = user.has_perm(PERM_USERS_VIEW);
    let lead_plant: Option<String> = if !user.has_perm(PERM_ADMIN_FULL_SYSTEM)
        && user.role_code == "SHIFT_LEAD"
    {
        sqlx::query_scalar("SELECT default_plant_code FROM operators WHERE id = ?")
            .bind(user.operator_id)
            .fetch_optional(&state.db)
            .await?
            .flatten()
            .filter(|s: &String| !s.trim().is_empty())
    } else {
        None
    };

    let rows = sqlx::query(
        "SELECT id, code, full_name_enc, rfid_enc, role_code, default_plant_code, custom_permissions_json, active
         FROM operators ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let id: i64 = r.get("id");
        let active = r.get::<i64, _>("active") == 1;
        if !can_full && !active {
            continue;
        }
        let op_default_plant: Option<String> = r.get("default_plant_code");
        if let Some(ref lp) = lead_plant {
            let in_default = op_default_plant.as_deref() == Some(lp.as_str());
            let working_in_plant: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM active_jobs aj
                 JOIN workstations ws ON ws.code = aj.workstation_code
                 WHERE aj.operator_id = ? AND aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP') AND ws.plant_code = ?",
            )
            .bind(id)
            .bind(lp)
            .fetch_one(&state.db)
            .await?;
            let sess_in_plant: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM user_sessions us
                 JOIN workstations ws ON ws.code = us.workstation_code
                 WHERE us.operator_id = ? AND us.is_active = 1 AND ws.plant_code = ?",
            )
            .bind(id)
            .bind(lp)
            .fetch_one(&state.db)
            .await?;
            if !in_default && working_in_plant == 0 && sess_in_plant == 0 {
                continue;
            }
        }
        let code: String = r.get("code");
        let full_name = state
            .vault
            .decrypt(&r.get::<String, _>("full_name_enc"))
            .unwrap_or_else(|_| code.clone());

        let olm_clocked_in: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM attendance_logs WHERE operator_id = ? AND clock_out_at IS NULL",
        )
        .bind(id)
        .fetch_one(&state.db)
        .await?;

        let active_job = sqlx::query(
            "SELECT aj.workstation_code, w.gyr_number, o.op_name
             FROM active_jobs aj
             JOIN operations o ON o.id = aj.operation_id
             JOIN work_orders w ON w.gyr_id = o.gyr_id
             WHERE aj.operator_id = ? AND aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP')
             ORDER BY aj.id DESC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&state.db)
        .await?;

        let (busy_in_job, current_workstation, current_job_label) = if let Some(aj) = active_job {
            let ws: String = aj.get("workstation_code");
            let gyr: String = aj.get("gyr_number");
            let op_n: String = aj.get("op_name");
            (true, Some(ws), Some(format!("{gyr} - {op_n}")))
        } else {
            (false, None, None)
        };

        let custom_permissions: Vec<String> = if can_full {
            serde_json::from_str(&r.get::<String, _>("custom_permissions_json")).unwrap_or_default()
        } else {
            Vec::new()
        };

        out.push(OperatorDirectoryDto {
            id,
            code,
            full_name,
            rfid_card_uid: if can_full {
                r.get::<Option<String>, _>("rfid_enc")
                    .and_then(|e| state.vault.decrypt(&e).ok())
            } else {
                None
            },
            role_code: r.get("role_code"),
            default_plant_code: r.get("default_plant_code"),
            custom_permissions,
            active,
            olm_clocked_in: olm_clocked_in > 0,
            busy_in_job,
            current_workstation,
            current_job_label,
        });
    }

    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct ActivateSystemBody {
    pub password: String,
}

pub async fn license_status(State(state): State<AppState>) -> Json<crate::license::LicenseStatusDto> {
    Json(state.license.status())
}

pub async fn activate_system(
    State(state): State<AppState>,
    Json(body): Json<ActivateSystemBody>,
) -> AppResult<Json<crate::license::LicenseStatusDto>> {
    match state.license.activate_with_password(&body.password) {
        Ok(st) => {
            tracing::info!("✓ Rendszer aktiválva és titkosítva mentve (korlátlan használat).");
            Ok(Json(st))
        }
        Err(msg) => {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            Err(AppError::Unauthorized(msg))
        }
    }
}
