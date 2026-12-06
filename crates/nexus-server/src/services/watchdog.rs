use crate::services::erp_backup_service;
use crate::services::printer_service::probe_printer_tcp;
use crate::state::AppState;
use chrono::{DateTime, Duration, Local, NaiveTime, Utc};
use nexus_core::models::WsEvent;
use sqlx::Row;

pub fn spawn_watchdog(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
        let mut tick_count: u64 = 0;
        loop {
            interval.tick().await;
            tick_count += 1;
            if let Err(e) = run_watchdog_tick(&state, tick_count).await {
                tracing::warn!("Watchdog ciklus hiba: {e}");
            }
        }
    });
}

fn time_in_break_window(now_t: NaiveTime, start_hhmm: &str, end_hhmm: &str) -> bool {
    let Ok(s) = NaiveTime::parse_from_str(start_hhmm.trim(), "%H:%M") else {
        return false;
    };
    let Ok(e) = NaiveTime::parse_from_str(end_hhmm.trim(), "%H:%M") else {
        return false;
    };
    if s <= e {
        now_t >= s && now_t < e
    } else {
        now_t >= s || now_t < e
    }
}

async fn run_watchdog_tick(state: &AppState, tick_count: u64) -> anyhow::Result<()> {
    let now = Utc::now();

    // 1. Check heartbeat timeouts on active sessions
    let hb_timeout_sec: i64 = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'heartbeat_timeout_sec'",
    )
    .fetch_optional(&state.db)
    .await?
    .and_then(|v| v.parse().ok())
    .unwrap_or(state.config.olm.heartbeat_timeout_sec);

    let active_sessions = sqlx::query(
        "SELECT id, operator_id, workstation_code, last_heartbeat_at FROM user_sessions WHERE is_active = 1",
    )
    .fetch_all(&state.db)
    .await?;

    for sess in active_sessions {
        let hb_str: String = sess.get("last_heartbeat_at");
        if let Ok(hb) = DateTime::parse_from_rfc3339(&hb_str) {
            let age = (now - hb.with_timezone(&Utc)).num_seconds();
            if age > hb_timeout_sec {
                state.ws_hub.broadcast(WsEvent::ConnectionLost {
                    operator_id: sess.get("operator_id"),
                    workstation_code: sess.get("workstation_code"),
                });
            }
        }
    }

    // 2. Check max shift duration on open OLM attendances
    let max_hours: i64 = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'max_shift_hours'",
    )
    .fetch_optional(&state.db)
    .await?
    .and_then(|v| v.parse().ok())
    .unwrap_or(state.config.olm.max_shift_hours);

    let open_atts = sqlx::query(
        "SELECT id, operator_id, clock_in_at FROM attendance_logs WHERE clock_out_at IS NULL",
    )
    .fetch_all(&state.db)
    .await?;
    for att in open_atts {
        let att_id: i64 = att.get("id");
        let op_id: i64 = att.get("operator_id");
        let ci_str: String = att.get("clock_in_at");
        if let Ok(ci) = DateTime::parse_from_rfc3339(&ci_str) {
            if now - ci.with_timezone(&Utc) > Duration::hours(max_hours) {
                let exists: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM olm_anomalies WHERE attendance_id = ? AND anomaly_type = 'MAX_SHIFT_EXCEEDED'",
                )
                .bind(att_id)
                .fetch_one(&state.db)
                .await?;
                if exists == 0 {
                    sqlx::query(
                        "INSERT INTO olm_anomalies (operator_id, attendance_id, anomaly_type, lost_seconds, resolved, created_at)
                         VALUES (?, ?, 'MAX_SHIFT_EXCEEDED', 0, 0, ?)",
                    )
                    .bind(op_id)
                    .bind(att_id)
                    .bind(now.to_rfc3339())
                    .execute(&state.db)
                    .await?;
                }
            }
        }
    }

    // 3. Probe active network printers (Online / Offline)
    let printers = sqlx::query("SELECT id, ip_address, port, online FROM printers WHERE active = 1")
        .fetch_all(&state.db)
        .await?;
    for p in printers {
        let pid: i64 = p.get("id");
        let ip: String = p.get("ip_address");
        let port: u16 = p.get::<i64, _>("port") as u16;
        let prev_online = p.get::<i64, _>("online") == 1;
        let now_online = probe_printer_tcp(&ip, port).await;
        sqlx::query("UPDATE printers SET online = ?, last_checked_at = ? WHERE id = ?")
            .bind(if now_online { 1 } else { 0 })
            .bind(now.to_rfc3339())
            .bind(pid)
            .execute(&state.db)
            .await?;
        if now_online != prev_online {
            state.ws_hub.broadcast(WsEvent::PrinterStatus {
                printer_id: pid,
                online: now_online,
            });
        }
    }

    // 4. Automatikus szünet-levonás (auto_deduct = 1) az aktuális helyi időben aktív szünetablak alatt
    let local_time = Local::now().time();
    let auto_breaks = sqlx::query(
        "SELECT hall_code, start_hhmm, end_hhmm FROM breaks WHERE active = 1 AND auto_deduct = 1",
    )
    .fetch_all(&state.db)
    .await?;

    let mut matched_all = false;
    let mut matched_halls: Vec<String> = Vec::new();
    for b in auto_breaks {
        let s: String = b.get("start_hhmm");
        let e: String = b.get("end_hhmm");
        if time_in_break_window(local_time, &s, &e) {
            let hc: Option<String> = b.get("hall_code");
            match hc.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()) {
                Some(h) => matched_halls.push(h),
                None => matched_all = true,
            }
        }
    }

    if matched_all {
        let _ = sqlx::query(
            "UPDATE active_jobs SET paused_seconds = paused_seconds + 30 WHERE status = 'RUNNING'",
        )
        .execute(&state.db)
        .await;
    } else if !matched_halls.is_empty() {
        for hc in matched_halls {
            let _ = sqlx::query(
                "UPDATE active_jobs SET paused_seconds = paused_seconds + 30
                 WHERE status = 'RUNNING' AND workstation_code IN (SELECT code FROM workstations WHERE hall_code = ?)",
            )
            .bind(hc)
            .execute(&state.db)
            .await;
        }
    }

    // 5. Automatikus SQLite biztonsági mentés (auto_backup_enabled)
    let auto_bkp = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'auto_backup_enabled'",
    )
    .fetch_optional(&state.db)
    .await?
    .map(|v| v == "true" || v == "1")
    .unwrap_or(true);

    if auto_bkp {
        let int_hours: i64 = sqlx::query_scalar::<_, String>(
            "SELECT value FROM system_settings WHERE key = 'auto_backup_interval_hours'",
        )
        .fetch_optional(&state.db)
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(6)
        .max(1);

        let last_bkp = sqlx::query_scalar::<_, String>(
            "SELECT value FROM system_settings WHERE key = 'last_backup_at'",
        )
        .fetch_optional(&state.db)
        .await?
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&Utc));

        let should_backup = match last_bkp {
            Some(prev) => (now - prev) >= Duration::hours(int_hours),
            None => true,
        };
        if should_backup {
            let _ = erp_backup_service::run_sqlite_backup_now(
                state,
                None,
                Some("WATCHDOG"),
                "local",
            )
            .await;
        }
    }

    // 6. Automatikus QAD/ERP Watch Folder szinkronizáció
    let erp_watch = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'erp_watch_enabled'",
    )
    .fetch_optional(&state.db)
    .await?
    .map(|v| v == "true" || v == "1")
    .unwrap_or(false);
    if erp_watch {
        let _ = erp_backup_service::run_erp_watch_cycle(state, "ERP_WATCHDOG").await;
    }

    // 7. SQLite WAL Checkpoint & Régi idempotencia kulcsok tisztítása (5 percenként / 10 tick)
    if tick_count % 10 == 0 {
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&state.db)
            .await;
        let cutoff = (now - Duration::days(7)).to_rfc3339();
        let _ = sqlx::query("DELETE FROM processed_client_events WHERE created_at < ?")
            .bind(cutoff)
            .execute(&state.db)
            .await;
    }

    Ok(())
}
