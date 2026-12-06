use crate::audit::record_audit;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use chrono::{DateTime, Utc};
use nexus_core::crypto::CryptoVault;
use nexus_core::models::{
    AttendanceDto, OlmAnomalyDto, OlmClockOutResponse, OlmGateEventRequest, OlmGateEventResponse,
    OlmMode, WsEvent,
};
use serde_json::json;
use sqlx::{Row, Sqlite, Transaction};

pub async fn get_effective_olm_mode(
    state: &AppState,
    workstation_code: Option<&str>,
) -> AppResult<OlmMode> {
    if let Some(ws) = workstation_code {
        let hall_override: Option<String> = sqlx::query_scalar(
            "SELECT h.olm_mode_override FROM workstations w
             LEFT JOIN halls h ON h.code = w.hall_code
             WHERE w.code = ?",
        )
        .bind(ws)
        .fetch_optional(&state.db)
        .await?
        .flatten();

        if let Some(mode_str) = hall_override {
            if !mode_str.trim().is_empty() {
                return Ok(OlmMode::from_str_lossy(&mode_str));
            }
        }
    }

    let global_mode: Option<String> =
        sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'olm_mode'")
            .fetch_optional(&state.db)
            .await?;

    Ok(OlmMode::from_str_lossy(
        global_mode
            .as_deref()
            .unwrap_or(&state.config.olm.default_mode),
    ))
}

pub async fn get_active_attendance(
    state: &AppState,
    operator_id: i64,
) -> AppResult<Option<AttendanceDto>> {
    let row = sqlx::query(
        "SELECT a.id, a.operator_id, o.code as operator_code, o.full_name_enc, a.shift_code,
                a.clock_in_at, a.clock_out_at, a.total_seconds, a.status, a.close_reason
         FROM attendance_logs a
         JOIN operators o ON o.id = a.operator_id
         WHERE a.operator_id = ? AND a.clock_out_at IS NULL
         ORDER BY a.id DESC LIMIT 1",
    )
    .bind(operator_id)
    .fetch_optional(&state.db)
    .await?;

    Ok(row.map(|r| {
        let enc_name: String = r.get("full_name_enc");
        let name = state.vault.decrypt(&enc_name).unwrap_or_else(|_| r.get("operator_code"));
        let clock_in_str: String = r.get("clock_in_at");
        let clock_in_at = DateTime::parse_from_rfc3339(&clock_in_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        AttendanceDto {
            id: r.get("id"),
            operator_id: r.get("operator_id"),
            operator_code: r.get("operator_code"),
            operator_name: name,
            shift_code: r.get("shift_code"),
            clock_in_at,
            clock_out_at: None,
            total_seconds: r.get("total_seconds"),
            status: r.get("status"),
            close_reason: r.get("close_reason"),
        }
    }))
}

pub async fn clock_in(
    state: &AppState,
    operator_id: i64,
    operator_code: &str,
    shift_code: &str,
    source_ip: &str,
) -> AppResult<AttendanceDto> {
    if let Some(existing) = get_active_attendance(state, operator_id).await? {
        return Ok(existing);
    }

    let now = Utc::now();
    let res = sqlx::query(
        "INSERT INTO attendance_logs (operator_id, shift_code, clock_in_at, status)
         VALUES (?, ?, ?, 'OPEN')",
    )
    .bind(operator_id)
    .bind(shift_code)
    .bind(now.to_rfc3339())
    .execute(&state.db)
    .await?;

    let id = res.last_insert_rowid();
    record_audit(
        state,
        Some(operator_id),
        Some(operator_code),
        source_ip,
        "OLM_CLOCK_IN",
        "attendance_logs",
        &id.to_string(),
        None,
        Some(format!(r#"{{"shift":"{shift_code}"}}"#)),
    )
    .await?;

    if !source_ip.contains("OLM-GATE") {
        spawn_external_olm_webhook(state, "CLOCK_IN", operator_code, shift_code);
    }

    get_active_attendance(state, operator_id)
        .await?
        .ok_or_else(|| AppError::Internal("OLM belépés létrehozása sikertelen".into()))
}

async fn close_operator_open_work_in_tx(
    tx: &mut Transaction<'_, Sqlite>,
    operator_id: i64,
    attendance_id: Option<i64>,
    reason: &str,
    now: DateTime<Utc>,
) -> AppResult<Vec<i64>> {
    let stuck_jobs = sqlx::query(
        "SELECT id, operation_id, workstation_code, started_at, paused_seconds
         FROM active_jobs
         WHERE operator_id = ? AND status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
    )
    .bind(operator_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut kicked_job_ids = Vec::new();
    let mut touched_op_ids = Vec::new();

    for job in &stuck_jobs {
        let job_id: i64 = job.get("id");
        let op_id: i64 = job.get("operation_id");
        let ws_code: String = job.get("workstation_code");
        let started_str: String = job.get("started_at");
        let paused_sec: i64 = job.get("paused_seconds");
        let started_at = DateTime::parse_from_rfc3339(&started_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now);
        let elapsed = ((now - started_at).num_seconds() - paused_sec).max(0);

        kicked_job_ids.push(job_id);
        if !touched_op_ids.contains(&op_id) {
            touched_op_ids.push(op_id);
        }

        sqlx::query(
            "UPDATE active_jobs SET status = 'AUTO_KICKED_ON_CLOCKOUT', ended_at = ? WHERE id = ?",
        )
        .bind(now.to_rfc3339())
        .bind(job_id)
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            "INSERT INTO production_reports
             (operation_id, operator_id, workstation_code, good_qty, scrap_qty, gross_seconds, net_duration_seconds, report_type, notes, reported_at)
             VALUES (?, ?, ?, 0, 0, ?, ?, 'AUTO_KICKOUT_UNREPORTED', ?, ?)",
        )
        .bind(op_id)
        .bind(operator_id)
        .bind(&ws_code)
        .bind(elapsed)
        .bind(elapsed)
        .bind(format!("Automatikus lezárás 0 db-bal OLM kicsekkoláskor ({reason})."))
        .bind(now.to_rfc3339())
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            "INSERT INTO olm_anomalies (operator_id, attendance_id, operation_id, anomaly_type, lost_seconds, resolved, created_at)
             VALUES (?, ?, ?, 'UNREPORTED_JOB_AT_CLOCKOUT', ?, 0, ?)",
        )
        .bind(operator_id)
        .bind(attendance_id)
        .bind(op_id)
        .bind(elapsed)
        .bind(now.to_rfc3339())
        .execute(&mut **tx)
        .await?;
    }

    // Ha nem maradt más aktív dolgozó a műveleten, állítsuk vissza OPEN státuszba (ha IN_PROGRESS volt)
    for op_id in touched_op_ids {
        let remaining: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM active_jobs WHERE operation_id = ? AND status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
        )
        .bind(op_id)
        .fetch_one(&mut **tx)
        .await?;
        if remaining == 0 {
            sqlx::query(
                "UPDATE operations SET status = 'OPEN' WHERE id = ? AND status = 'IN_PROGRESS'",
            )
            .bind(op_id)
            .execute(&mut **tx)
            .await?;
        }
    }

    // Close any open downtime logs
    let open_dts = sqlx::query(
        "SELECT id, started_at FROM downtime_logs WHERE operator_id = ? AND ended_at IS NULL",
    )
    .bind(operator_id)
    .fetch_all(&mut **tx)
    .await?;

    for dt in open_dts {
        let dt_id: i64 = dt.get("id");
        let s_str: String = dt.get("started_at");
        let s_at = DateTime::parse_from_rfc3339(&s_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now);
        let dur = (now - s_at).num_seconds().max(0);
        sqlx::query(
            "UPDATE downtime_logs SET ended_at = ?, duration_seconds = ?, auto_closed = 1 WHERE id = ?",
        )
        .bind(now.to_rfc3339())
        .bind(dur)
        .bind(dt_id)
        .execute(&mut **tx)
        .await?;
    }

    // Close any open SMED setup logs
    let open_setups = sqlx::query(
        "SELECT id, started_at FROM setup_logs WHERE operator_id = ? AND ended_at IS NULL",
    )
    .bind(operator_id)
    .fetch_all(&mut **tx)
    .await?;
    for st in open_setups {
        let st_id: i64 = st.get("id");
        let s_str: String = st.get("started_at");
        let s_at = DateTime::parse_from_rfc3339(&s_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now);
        let dur = (now - s_at).num_seconds().max(0);
        sqlx::query("UPDATE setup_logs SET ended_at = ?, actual_sec = ? WHERE id = ?")
            .bind(now.to_rfc3339())
            .bind(dur)
            .bind(st_id)
            .execute(&mut **tx)
            .await?;
    }

    // Invalidate all active MES sessions (Force Logout)
    sqlx::query(
        "UPDATE user_sessions SET is_active = 0, terminated_reason = 'OLM_CLOCKOUT', ended_at = ?
         WHERE operator_id = ? AND is_active = 1",
    )
    .bind(now.to_rfc3339())
    .bind(operator_id)
    .execute(&mut **tx)
    .await?;

    Ok(kicked_job_ids)
}

pub async fn clock_out(
    state: &AppState,
    operator_id: i64,
    actor_id: i64,
    actor_code: &str,
    reason: &str,
    force: bool,
    source_ip: &str,
) -> AppResult<OlmClockOutResponse> {
    let now = Utc::now();
    let att_row = sqlx::query(
        "SELECT id, clock_in_at FROM attendance_logs WHERE operator_id = ? AND clock_out_at IS NULL ORDER BY id DESC LIMIT 1",
    )
    .bind(operator_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::BadRequest("A dolgozó jelenleg nincs belépve az OLM rendszerbe.".into()))?;

    let attendance_id: i64 = att_row.get("id");
    let clock_in_str: String = att_row.get("clock_in_at");
    let clock_in_at = DateTime::parse_from_rfc3339(&clock_in_str)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(now);

    let stuck_job_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM active_jobs WHERE operator_id = ? AND status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
    )
    .bind(operator_id)
    .fetch_all(&state.db)
    .await?;

    if !stuck_job_ids.is_empty() && !force {
        return Ok(OlmClockOutResponse {
            status: "BLOCKED_UNREPORTED_JOBS".into(),
            message: format!(
                "{} db le nem jelentett aktív munka található! Jelentsd le őket, vagy erősítsd meg a kényszerített kilépést.",
                stuck_job_ids.len()
            ),
            kicked_job_ids: stuck_job_ids,
            total_worked_seconds: (now - clock_in_at).num_seconds().max(0),
        });
    }

    let mut tx = state.db.begin().await?;
    let kicked_job_ids =
        close_operator_open_work_in_tx(&mut tx, operator_id, Some(attendance_id), reason, now)
            .await?;

    let total_worked = (now - clock_in_at).num_seconds().max(0);
    let att_status = if kicked_job_ids.is_empty() {
        "CLOSED_CLEAN"
    } else {
        "CLOSED_WITH_ANOMALY"
    };
    sqlx::query(
        "UPDATE attendance_logs SET clock_out_at = ?, total_seconds = ?, status = ?, close_reason = ? WHERE id = ?",
    )
    .bind(now.to_rfc3339())
    .bind(total_worked)
    .bind(att_status)
    .bind(reason)
    .bind(attendance_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "OLM_CLOCK_OUT",
        "attendance_logs",
        &attendance_id.to_string(),
        None,
        Some(format!(
            r#"{{"status":"{att_status}","kicked_jobs":{},"reason":"{reason}"}}"#,
            kicked_job_ids.len()
        )),
    )
    .await?;

    // Real-time WebSocket push: kick operator out of all terminals + update dashboards
    state
        .ws_hub
        .force_logout_operator(operator_id, "OLM kicsekkolás megtörtént – munkamenet lezárva.");
    state.ws_hub.broadcast(WsEvent::OlmClockOut {
        operator_id,
        kicked_jobs_count: kicked_job_ids.len(),
        has_anomaly: !kicked_job_ids.is_empty(),
    });

    if !source_ip.contains("OLM-GATE") {
        spawn_external_olm_webhook(state, "CLOCK_OUT", actor_code, reason);
    }

    Ok(OlmClockOutResponse {
        status: "CLOCKED_OUT".into(),
        message: if kicked_job_ids.is_empty() {
            "Tiszta OLM kicsekkolás megtörtént.".into()
        } else {
            format!(
                "Kicsekkolás kész, {} db bennragadt munka automatikusan lezárva és anomáliaként rögzítve!",
                kicked_job_ids.len()
            )
        },
        kicked_job_ids,
        total_worked_seconds: total_worked,
    })
}

pub async fn list_attendance(state: &AppState) -> AppResult<Vec<AttendanceDto>> {
    let rows = sqlx::query(
        "SELECT a.id, a.operator_id, o.code as operator_code, o.full_name_enc, a.shift_code,
                a.clock_in_at, a.clock_out_at, a.total_seconds, a.status, a.close_reason
         FROM attendance_logs a
         JOIN operators o ON o.id = a.operator_id
         ORDER BY a.id DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let enc: String = r.get("full_name_enc");
            let name = state.vault.decrypt(&enc).unwrap_or_else(|_| r.get("operator_code"));
            let ci_str: String = r.get("clock_in_at");
            let co_str: Option<String> = r.get("clock_out_at");
            let clock_in_at = DateTime::parse_from_rfc3339(&ci_str)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let clock_out_at = co_str.and_then(|s| {
                DateTime::parse_from_rfc3339(&s)
                    .ok()
                    .map(|d| d.with_timezone(&Utc))
            });
            AttendanceDto {
                id: r.get("id"),
                operator_id: r.get("operator_id"),
                operator_code: r.get("operator_code"),
                operator_name: name,
                shift_code: r.get("shift_code"),
                clock_in_at,
                clock_out_at,
                total_seconds: r.get("total_seconds"),
                status: r.get("status"),
                close_reason: r.get("close_reason"),
            }
        })
        .collect())
}

pub async fn list_anomalies(state: &AppState) -> AppResult<Vec<OlmAnomalyDto>> {
    let rows = sqlx::query(
        "SELECT an.id, an.operator_id, o.code as operator_code, o.full_name_enc,
                an.attendance_id, an.operation_id, w.gyr_number, an.anomaly_type,
                an.lost_seconds, an.resolved, an.resolved_by, an.resolution_note, an.created_at
         FROM olm_anomalies an
         JOIN operators o ON o.id = an.operator_id
         LEFT JOIN operations op ON op.id = an.operation_id
         LEFT JOIN work_orders w ON w.gyr_id = op.gyr_id
         ORDER BY an.resolved ASC, an.id DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let enc: String = r.get("full_name_enc");
            let name = state.vault.decrypt(&enc).unwrap_or_else(|_| r.get("operator_code"));
            let c_str: String = r.get("created_at");
            let created_at = DateTime::parse_from_rfc3339(&c_str)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            OlmAnomalyDto {
                id: r.get("id"),
                operator_id: r.get("operator_id"),
                operator_code: r.get("operator_code"),
                operator_name: name,
                attendance_id: r.get("attendance_id"),
                operation_id: r.get("operation_id"),
                gyr_number: r.get("gyr_number"),
                anomaly_type: r.get("anomaly_type"),
                lost_seconds: r.get("lost_seconds"),
                resolved: r.get::<i64, _>("resolved") == 1,
                resolved_by: r.get("resolved_by"),
                resolution_note: r.get("resolution_note"),
                created_at,
            }
        })
        .collect())
}

pub struct OlmApiSettings {
    pub inbound_api_key: String,
    pub external_api_url: String,
    pub external_api_key: String,
    pub auto_close_jobs_on_gate_exit: bool,
}

pub async fn load_olm_api_settings(state: &AppState) -> AppResult<OlmApiSettings> {
    let inbound_raw: Option<String> =
        sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'olm_inbound_api_key_enc'")
            .fetch_optional(&state.db)
            .await?;
    let inbound_api_key = inbound_raw
        .filter(|v| !v.trim().is_empty())
        .map(|v| state.vault.decrypt(&v).unwrap_or(v))
        .unwrap_or_else(|| "MES-OLM-GATE-KEY-2026".to_string());

    let external_api_url =
        sqlx::query_scalar::<_, String>("SELECT value FROM system_settings WHERE key = 'olm_external_api_url'")
            .fetch_optional(&state.db)
            .await?
            .unwrap_or_default();

    let ext_key_raw: Option<String> =
        sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'olm_external_api_key_enc'")
            .fetch_optional(&state.db)
            .await?;
    let external_api_key = ext_key_raw
        .filter(|v| !v.trim().is_empty())
        .map(|v| state.vault.decrypt(&v).unwrap_or(v))
        .unwrap_or_default();

    let auto_close_jobs_on_gate_exit = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'olm_auto_close_jobs_on_gate_exit'",
    )
    .fetch_optional(&state.db)
    .await?
    .map(|v| v != "false" && v != "0")
    .unwrap_or(true);

    Ok(OlmApiSettings {
        inbound_api_key,
        external_api_url,
        external_api_key,
        auto_close_jobs_on_gate_exit,
    })
}

pub fn spawn_external_olm_webhook(state: &AppState, event_type: &str, operator_code: &str, details: &str) {
    let state_cl = state.clone();
    let ev = event_type.to_string();
    let op = operator_code.to_string();
    let det = details.to_string();
    tokio::spawn(async move {
        if let Ok(cfg) = load_olm_api_settings(&state_cl).await {
            let url = cfg.external_api_url.trim();
            if url.starts_with("http://") || url.starts_with("https://") {
                let payload = json!({
                    "event_type": ev,
                    "operator_code": op,
                    "details": det,
                    "timestamp": Utc::now().to_rfc3339(),
                    "source": "MES",
                });
                let client = reqwest::Client::new();
                let mut req = client
                    .post(url)
                    .header("Content-Type", "application/json")
                    .body(payload.to_string());
                if !cfg.external_api_key.trim().is_empty() {
                    req = req.header("X-OLM-API-Key", cfg.external_api_key.trim());
                }
                match req.send().await {
                    Ok(resp) => tracing::info!(
                        "[OLM-OUTBOUND] POST {} ({} / {}) -> HTTP {}",
                        url,
                        ev,
                        op,
                        resp.status().as_u16()
                    ),
                    Err(e) => tracing::warn!(
                        "[OLM-OUTBOUND] POST {} ({} / {}) hiba: {}",
                        url,
                        ev,
                        op,
                        e
                    ),
                }
            }
        }
    });
}

pub async fn handle_gate_event(
    state: &AppState,
    req: OlmGateEventRequest,
    provided_key: Option<&str>,
    source_ip: &str,
    bypass_key_check: bool,
) -> AppResult<OlmGateEventResponse> {
    let api_cfg = load_olm_api_settings(state).await?;
    if !bypass_key_check {
        let candidate = provided_key
            .or(req.api_key.as_deref())
            .map(str::trim)
            .unwrap_or("");
        if api_cfg.inbound_api_key.trim().is_empty() || candidate != api_cfg.inbound_api_key.trim() {
            tracing::warn!("[OLM-GATE] Érvénytelen API kulcs kísérlet innen: {}", source_ip);
            let _ = record_audit(
                state,
                None,
                None,
                source_ip,
                "OLM_GATE_AUTH_FAILED",
                "olm_gate",
                req.gate_id.as_deref().unwrap_or("GATE"),
                None,
                Some(format!(r#"{{"event_type":"{}"}}"#, req.event_type)),
            )
            .await;
            return Err(AppError::Unauthorized("Érvénytelen OLM API kulcs!".into()));
        }
    }

    let op_row = if let Some(code) = req.operator_code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sqlx::query("SELECT id, code, full_name_enc, active FROM operators WHERE code = ?")
            .bind(code)
            .fetch_optional(&state.db)
            .await?
    } else if let Some(rfid) = req.rfid_card_uid.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let blind = CryptoVault::blind_index(rfid);
        sqlx::query("SELECT id, code, full_name_enc, active FROM operators WHERE rfid_blind_idx = ?")
            .bind(blind)
            .fetch_optional(&state.db)
            .await?
    } else {
        return Err(AppError::BadRequest(
            "Add meg az operator_code vagy az rfid_card_uid mezőt!".into(),
        ));
    };

    let op_row = op_row.ok_or_else(|| AppError::NotFound("Ismeretlen dolgozó a kapueseményben.".into()))?;
    let active: i64 = op_row.get("active");
    if active != 1 {
        return Err(AppError::Forbidden("Inaktív dolgozói fiók.".into()));
    }

    let op_id: i64 = op_row.get("id");
    let op_code: String = op_row.get("code");
    let enc_name: String = op_row.get("full_name_enc");
    let op_name = state.vault.decrypt(&enc_name).unwrap_or_else(|_| op_code.clone());
    let gate_id = req.gate_id.clone().unwrap_or_else(|| "MAIN-GATE".into());
    let ev_upper = req.event_type.trim().to_uppercase();

    match ev_upper.as_str() {
        "CHECK_IN" | "IN" | "ENTER" => {
            let shift = req.shift_code.as_deref().unwrap_or("DE");
            let att = clock_in(state, op_id, &op_code, shift, source_ip).await?;
            record_audit(
                state,
                Some(op_id),
                Some(&op_code),
                source_ip,
                "OLM_GATE_CHECK_IN",
                "attendance_logs",
                &att.id.to_string(),
                None,
                Some(format!(r#"{{"gate_id":"{gate_id}","shift":"{shift}"}}"#)),
            )
            .await?;
            state.ws_hub.broadcast(WsEvent::MesUpdated {
                workstation_code: gate_id.clone(),
                action: format!("OLM_GATE_CHECK_IN:{op_code}"),
            });
            tracing::info!("[OLM-GATE] Kapu BELÉPÉS: {} ({}) @ {}", op_code, op_name, gate_id);
            Ok(OlmGateEventResponse {
                status: "CHECKED_IN".into(),
                event_type: "CHECK_IN".into(),
                operator_code: op_code,
                operator_name: op_name.clone(),
                closed_jobs_zero_qty: Vec::new(),
                message: format!("{op_name} automatikusan beléptetve az OLM-be (kapu: {gate_id}). Mostantól felveheti a munkát."),
            })
        }
        "CHECK_OUT" | "OUT" | "EXIT" => {
            let reason = format!("GATE_EXIT:{gate_id}");
            let force_close = api_cfg.auto_close_jobs_on_gate_exit;
            let closed_jobs = if get_active_attendance(state, op_id).await?.is_some() {
                let res = clock_out(state, op_id, op_id, &op_code, &reason, force_close, source_ip).await?;
                if res.status == "BLOCKED_UNREPORTED_JOBS" {
                    return Err(AppError::Conflict(res.message));
                }
                res.kicked_job_ids
            } else if force_close {
                // Ha esetleg laza OLM módban nyitva maradt aktív munka jelenléti sor nélkül is zárjuk le 0 darabbal!
                let now = Utc::now();
                let mut tx = state.db.begin().await?;
                let kicked = close_operator_open_work_in_tx(&mut tx, op_id, None, &reason, now).await?;
                tx.commit().await?;
                if !kicked.is_empty() {
                    state.ws_hub.force_logout_operator(
                        op_id,
                        "OLM kapu kilépés észlelve – elfelejtett munkák 0 darabbal lezárva.",
                    );
                    state.ws_hub.broadcast(WsEvent::OlmClockOut {
                        operator_id: op_id,
                        kicked_jobs_count: kicked.len(),
                        has_anomaly: true,
                    });
                }
                kicked
            } else {
                Vec::new()
            };

            record_audit(
                state,
                Some(op_id),
                Some(&op_code),
                source_ip,
                "OLM_GATE_CHECK_OUT",
                "attendance_logs",
                &op_code,
                None,
                Some(format!(
                    r#"{{"gate_id":"{gate_id}","closed_jobs_zero_qty":{:?}}}"#,
                    closed_jobs
                )),
            )
            .await?;
            state.ws_hub.broadcast(WsEvent::MesUpdated {
                workstation_code: gate_id.clone(),
                action: format!("OLM_GATE_CHECK_OUT:{op_code}"),
            });
            tracing::info!(
                "[OLM-GATE] Kapu KILÉPÉS: {} ({}) @ {} | 0 db-bal lezárt munkák: {:?}",
                op_code,
                op_name,
                gate_id,
                closed_jobs
            );
            let msg = if closed_jobs.is_empty() {
                format!("{op_name} kilépett a kapun ({gate_id}); nem volt lezáratlan munkafolyamata.")
            } else {
                format!(
                    "{op_name} kilépett a kapun ({gate_id}): {} db nyitott/elfelejtett munkafolyamat automatikusan lezárva 0 darabbal!",
                    closed_jobs.len()
                )
            };
            Ok(OlmGateEventResponse {
                status: "CHECKED_OUT".into(),
                event_type: "CHECK_OUT".into(),
                operator_code: op_code,
                operator_name: op_name,
                closed_jobs_zero_qty: closed_jobs,
                message: msg,
            })
        }
        _ => Err(AppError::BadRequest(
            "Ismeretlen event_type! Használd a CHECK_IN vagy CHECK_OUT értéket.".into(),
        )),
    }
}
