use crate::audit::record_audit;
use crate::error::AppResult;
use crate::services::mes_service;
use crate::state::AppState;
use chrono::{DateTime, Timelike, Utc};
use nexus_core::models::{
    ActiveJobDto, AnalyticsOverviewDto, DowntimeParetoItem, FlowMapSnapshotDto, HallDto,
    HallStatsItem, HeatmapCell, LiveProcessItemDto, MachineMaintenanceKpi, OperatorStatsItem,
    PlantDto, PlantReportHistoryDto, PlantSupervisionDto, PlantWorkerDetailDto,
    SaveFlowLayoutRequest, ScrapAnalyticsItem, SmedAnalyticsItem, WorkstationLiveStatusDto,
    WorkstationStatsItem, WsEvent,
};
use sqlx::Row;
use std::collections::{HashMap, HashSet};

pub async fn get_workstations_live_status(
    state: &AppState,
) -> AppResult<Vec<WorkstationLiveStatusDto>> {
    let ws_rows = sqlx::query(
        "SELECT code, name, plant_code, hall_code, flow_x, flow_y FROM workstations WHERE active = 1 ORDER BY flow_x, code",
    )
    .fetch_all(&state.db)
    .await?;

    let client_counts = state.ws_hub.clients_by_workstation().await;
    let mut out = Vec::with_capacity(ws_rows.len());

    for ws in ws_rows {
        let code: String = ws.get("code");
        let active_rows = sqlx::query(
            "SELECT aj.status, aj.started_at, opr.code as op_code, w.gyr_number, o.op_name
             FROM active_jobs aj
             JOIN operators opr ON opr.id = aj.operator_id
             JOIN operations o ON o.id = aj.operation_id
             JOIN work_orders w ON w.gyr_id = o.gyr_id
             WHERE aj.workstation_code = ? AND aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP')
             ORDER BY aj.id DESC",
        )
        .bind(&code)
        .fetch_all(&state.db)
        .await?;

        let open_tickets: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM tickets WHERE workstation_code = ? AND status NOT IN ('RESOLVED', 'CLOSED')",
        )
        .bind(&code)
        .fetch_one(&state.db)
        .await?;

        let critical_tickets: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM tickets WHERE workstation_code = ? AND priority = 'PRODUCTION_STOPPED' AND status NOT IN ('RESOLVED', 'CLOSED')",
        )
        .bind(&code)
        .fetch_one(&state.db)
        .await?;

        let open_dt: Option<String> = sqlx::query_scalar(
            "SELECT dr.code || ' - ' || dr.description
             FROM downtime_logs dl
             JOIN downtime_reasons dr ON dr.code = dl.reason_code
             WHERE dl.workstation_code = ? AND dl.ended_at IS NULL
             ORDER BY dl.id DESC LIMIT 1",
        )
        .bind(&code)
        .fetch_optional(&state.db)
        .await?;

        let active_operators: Vec<String> =
            active_rows.iter().map(|r| r.get::<String, _>("op_code")).collect();

        let state_str = if critical_tickets > 0 {
            "ERROR".to_string()
        } else if open_dt.is_some()
            || active_rows
                .iter()
                .any(|r| r.get::<String, _>("status") == "DOWNTIME")
        {
            "DOWNTIME".to_string()
        } else if active_rows
            .iter()
            .any(|r| r.get::<String, _>("status") == "SETUP")
        {
            "SETUP".to_string()
        } else if !active_rows.is_empty() {
            "RUNNING".to_string()
        } else {
            "IDLE".to_string()
        };

        let first = active_rows.first();
        let active_gyr = first.map(|r| r.get("gyr_number"));
        let active_op_name = first.map(|r| r.get("op_name"));
        let active_started_at = first.and_then(|r| {
            let s: String = r.get("started_at");
            DateTime::parse_from_rfc3339(&s)
                .ok()
                .map(|d| d.with_timezone(&Utc))
        });

        let rep = sqlx::query(
            "SELECT CAST(COALESCE(SUM(pr.good_qty), 0.0) AS REAL) as g,
                    CAST(COALESCE(SUM(pr.scrap_qty), 0.0) AS REAL) as s,
                    COALESCE(SUM(pr.net_duration_seconds), 0) as net,
                    CAST(COALESCE(SUM(pr.good_qty * o.std_time_sec_per_unit), 0.0) AS REAL) as earned
             FROM production_reports pr
             JOIN operations o ON o.id = pr.operation_id
             WHERE pr.workstation_code = ? AND pr.report_type IN ('NORMAL', 'DETACH_PARTIAL')",
        )
        .bind(&code)
        .fetch_one(&state.db)
        .await?;

        let g: f64 = rep.get("g");
        let s: f64 = rep.get("s");
        let net: i64 = rep.get("net");
        let earned: f64 = rep.get("earned");
        let dt_sec: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(duration_seconds), 0) FROM downtime_logs WHERE workstation_code = ?",
        )
        .bind(&code)
        .fetch_one(&state.db)
        .await?;

        let daily_oee = if net > 0 && (g + s) > 0.0 {
            let avail = (net as f64) / ((net + dt_sec).max(1) as f64);
            let perf = (earned / (net as f64)).min(1.3);
            let qual = g / (g + s);
            (avail * perf * qual * 100.0 * 10.0).round() / 10.0
        } else {
            0.0
        };

        out.push(WorkstationLiveStatusDto {
            workstation_code: code.clone(),
            workstation_name: ws.get("name"),
            plant_code: ws.get("plant_code"),
            hall_code: ws.get("hall_code"),
            flow_x: ws.get("flow_x"),
            flow_y: ws.get("flow_y"),
            state: state_str,
            active_operators,
            active_gyr,
            active_op_name,
            active_started_at,
            downtime_reason: open_dt,
            open_tickets_count: open_tickets,
            connected_clients: *client_counts.get(&code).unwrap_or(&0),
            daily_oee,
        });
    }

    Ok(out)
}

pub async fn get_analytics_overview(
    state: &AppState,
    workstation_filter: Option<&str>,
    hall_filter: Option<&str>,
    operator_filter: Option<i64>,
) -> AppResult<AnalyticsOverviewDto> {
    // Resolve workstations matching hall_filter if specified
    let mut rep_sql = String::from(
        "SELECT CAST(COALESCE(SUM(pr.good_qty), 0.0) AS REAL) as g,
                CAST(COALESCE(SUM(pr.scrap_qty), 0.0) AS REAL) as s,
                COALESCE(SUM(pr.net_duration_seconds), 0) as net,
                CAST(COALESCE(SUM(pr.good_qty * o.std_time_sec_per_unit), 0.0) AS REAL) as earned
         FROM production_reports pr
         JOIN operations o ON o.id = pr.operation_id
         LEFT JOIN workstations w ON w.code = pr.workstation_code
         WHERE pr.report_type IN ('NORMAL', 'DETACH_PARTIAL') ",
    );
    if workstation_filter.is_some() {
        rep_sql.push_str("AND pr.workstation_code = ? ");
    }
    if hall_filter.is_some() {
        rep_sql.push_str("AND w.hall_code = ? ");
    }
    if operator_filter.is_some() {
        rep_sql.push_str("AND pr.operator_id = ? ");
    }

    let mut q_rep = sqlx::query(&rep_sql);
    if let Some(ws) = workstation_filter {
        q_rep = q_rep.bind(ws);
    }
    if let Some(h) = hall_filter {
        q_rep = q_rep.bind(h);
    }
    if let Some(op_id) = operator_filter {
        q_rep = q_rep.bind(op_id);
    }
    let rep_row = q_rep.fetch_one(&state.db).await?;

    let total_good_qty: f64 = rep_row.get("g");
    let total_scrap_qty: f64 = rep_row.get("s");
    let total_productive_sec: i64 = rep_row.get("net");
    let earned_sec: f64 = rep_row.get("earned");

    let mut dt_sql = String::from(
        "SELECT COALESCE(SUM(dl.duration_seconds), 0)
         FROM downtime_logs dl
         LEFT JOIN workstations w ON w.code = dl.workstation_code
         WHERE 1=1 ",
    );
    if workstation_filter.is_some() {
        dt_sql.push_str("AND dl.workstation_code = ? ");
    }
    if hall_filter.is_some() {
        dt_sql.push_str("AND w.hall_code = ? ");
    }
    if operator_filter.is_some() {
        dt_sql.push_str("AND dl.operator_id = ? ");
    }
    let mut q_dt = sqlx::query_scalar::<_, i64>(&dt_sql);
    if let Some(ws) = workstation_filter {
        q_dt = q_dt.bind(ws);
    }
    if let Some(h) = hall_filter {
        q_dt = q_dt.bind(h);
    }
    if let Some(op_id) = operator_filter {
        q_dt = q_dt.bind(op_id);
    }
    let total_downtime_sec = q_dt.fetch_one(&state.db).await?;

    let mut sm_sql = String::from(
        "SELECT COALESCE(SUM(sl.actual_sec), 0)
         FROM setup_logs sl
         LEFT JOIN workstations w ON w.code = sl.workstation_code
         WHERE 1=1 ",
    );
    if workstation_filter.is_some() {
        sm_sql.push_str("AND sl.workstation_code = ? ");
    }
    if hall_filter.is_some() {
        sm_sql.push_str("AND w.hall_code = ? ");
    }
    if operator_filter.is_some() {
        sm_sql.push_str("AND sl.operator_id = ? ");
    }
    let mut q_sm = sqlx::query_scalar::<_, i64>(&sm_sql);
    if let Some(ws) = workstation_filter {
        q_sm = q_sm.bind(ws);
    }
    if let Some(h) = hall_filter {
        q_sm = q_sm.bind(h);
    }
    if let Some(op_id) = operator_filter {
        q_sm = q_sm.bind(op_id);
    }
    let total_setup_sec = q_sm.fetch_one(&state.db).await?;

    let total_olm_present_sec: i64 = if let Some(op_id) = operator_filter {
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(total_seconds), 0) FROM attendance_logs WHERE clock_out_at IS NOT NULL AND operator_id = ?",
        )
        .bind(op_id)
        .fetch_one(&state.db)
        .await?
    } else {
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(total_seconds), 0) FROM attendance_logs WHERE clock_out_at IS NOT NULL",
        )
        .fetch_one(&state.db)
        .await?
    };

    let accounted = total_productive_sec + total_setup_sec + total_downtime_sec;
    let unaccounted_sec = (total_olm_present_sec - accounted).max(0);

    let total_run_and_loss = total_productive_sec + total_downtime_sec + total_setup_sec;
    let availability = if total_run_and_loss > 0 {
        (total_productive_sec as f64) / (total_run_and_loss as f64)
    } else {
        0.0
    };
    let performance = if total_productive_sec > 0 {
        (earned_sec / (total_productive_sec as f64)).min(1.5)
    } else {
        0.0
    };
    let quality = if (total_good_qty + total_scrap_qty) > 0.0 {
        total_good_qty / (total_good_qty + total_scrap_qty)
    } else {
        1.0
    };
    let oee = availability * performance * quality;

    let open_anomalies: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM olm_anomalies WHERE resolved = 0")
            .fetch_one(&state.db)
            .await?;

    let pending_takt_proposals: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM takt_proposals WHERE status = 'PENDING_APPROVAL'")
            .fetch_one(&state.db)
            .await?;

    // Downtime Pareto
    let dt_rows = sqlx::query(
        "SELECT dl.reason_code, dr.description, COALESCE(SUM(dl.duration_seconds), 0) as tot, COUNT(*) as cnt
         FROM downtime_logs dl
         JOIN downtime_reasons dr ON dr.code = dl.reason_code
         GROUP BY dl.reason_code, dr.description
         ORDER BY tot DESC LIMIT 10",
    )
    .fetch_all(&state.db)
    .await?;
    let downtime_pareto = dt_rows
        .into_iter()
        .map(|r| DowntimeParetoItem {
            reason_code: r.get("reason_code"),
            description: r.get("description"),
            total_seconds: r.get("tot"),
            count: r.get("cnt"),
        })
        .collect();

    // Scrap Breakdown
    let scr_rows = sqlx::query(
        "SELECT COALESCE(pr.scrap_reason_code, 'EGYEB') as code,
                COALESCE(sr.description, 'Nincs megadva') as desc_txt,
                CAST(COALESCE(SUM(pr.scrap_qty), 0.0) AS REAL) as tot, COUNT(*) as cnt
         FROM production_reports pr
         LEFT JOIN scrap_reasons sr ON sr.code = pr.scrap_reason_code
         WHERE pr.scrap_qty > 0
         GROUP BY code, desc_txt
         ORDER BY tot DESC",
    )
    .fetch_all(&state.db)
    .await?;
    let scrap_breakdown = scr_rows
        .into_iter()
        .map(|r| ScrapAnalyticsItem {
            reason_code: r.get("code"),
            description: r.get("desc_txt"),
            total_scrap_qty: r.get("tot"),
            count: r.get("cnt"),
        })
        .collect();

    // SMED Stats
    let smed_rows = sqlx::query(
        "SELECT workstation_code, COUNT(*) as cnt,
                CAST(COALESCE(AVG(planned_sec), 0.0) AS REAL) as avg_p,
                CAST(COALESCE(AVG(actual_sec), 0.0) AS REAL) as avg_a,
                COALESCE(SUM(actual_sec - CAST(planned_sec AS INTEGER)), 0) as loss
         FROM setup_logs
         WHERE ended_at IS NOT NULL
         GROUP BY workstation_code",
    )
    .fetch_all(&state.db)
    .await?;
    let smed_stats = smed_rows
        .into_iter()
        .map(|r| SmedAnalyticsItem {
            workstation_code: r.get("workstation_code"),
            setup_count: r.get("cnt"),
            avg_planned_sec: (r.get::<f64, _>("avg_p") * 10.0).round() / 10.0,
            avg_actual_sec: (r.get::<f64, _>("avg_a") * 10.0).round() / 10.0,
            total_loss_sec: r.get("loss"),
        })
        .collect();

    // Maintenance MTTR / MTBF from Tickets
    let tkt_rows = sqlx::query(
        "SELECT COALESCE(workstation_code, 'ALTALANOS') as ws,
                COUNT(*) as total_cnt,
                SUM(CASE WHEN mttr_seconds IS NOT NULL THEN 1 ELSE 0 END) as res_cnt,
                CAST(COALESCE(AVG(mttr_seconds), 0.0) AS REAL) as avg_mttr
         FROM tickets
         WHERE category = 'MAINTENANCE'
         GROUP BY ws",
    )
    .fetch_all(&state.db)
    .await?;

    let mut maintenance_kpis = Vec::with_capacity(tkt_rows.len());
    for r in tkt_rows {
        let ws: String = r.get("ws");
        let total_cnt: i64 = r.get("total_cnt");
        let res_cnt: i64 = r.get("res_cnt");
        let avg_mttr: f64 = r.get("avg_mttr");
        let ws_prod: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(net_duration_seconds), 0) FROM production_reports WHERE workstation_code = ?",
        )
        .bind(&ws)
        .fetch_one(&state.db)
        .await?;
        let mtbf = if total_cnt > 0 && ws_prod > 0 {
            (ws_prod as f64) / (total_cnt as f64)
        } else {
            0.0
        };
        maintenance_kpis.push(MachineMaintenanceKpi {
            workstation_code: ws,
            ticket_count: total_cnt,
            resolved_count: res_cnt,
            avg_mttr_seconds: avg_mttr.round(),
            avg_mtbf_seconds: mtbf.round(),
        });
    }

    // Hourly Heatmap
    let mut hour_map: HashMap<u32, (f64, f64)> = HashMap::new();
    let rep_times = sqlx::query(
        "SELECT reported_at, net_duration_seconds FROM production_reports WHERE report_type IN ('NORMAL', 'DETACH_PARTIAL')",
    )
    .fetch_all(&state.db)
    .await?;
    for r in rep_times {
        let ts: String = r.get("reported_at");
        let net: i64 = r.get("net_duration_seconds");
        if let Ok(dt) = DateTime::parse_from_rfc3339(&ts) {
            let h = dt.hour();
            hour_map.entry(h).or_default().0 += (net as f64) / 60.0;
        }
    }
    let dt_times = sqlx::query("SELECT started_at, duration_seconds FROM downtime_logs")
        .fetch_all(&state.db)
        .await?;
    for r in dt_times {
        let ts: String = r.get("started_at");
        let dur: i64 = r.get("duration_seconds");
        if let Ok(dt) = DateTime::parse_from_rfc3339(&ts) {
            let h = dt.hour();
            hour_map.entry(h).or_default().1 += (dur as f64) / 60.0;
        }
    }

    let mut hourly_heatmap = Vec::new();
    for h in 0..24u32 {
        let (prod_m, dt_m) = hour_map.get(&h).copied().unwrap_or((0.0, 0.0));
        let shift_code = if (6..14).contains(&h) {
            "DE"
        } else if (14..22).contains(&h) {
            "DU"
        } else {
            "EJ"
        };
        let eff = if prod_m + dt_m > 0.0 {
            (prod_m / (prod_m + dt_m)) * 100.0
        } else {
            0.0
        };
        hourly_heatmap.push(HeatmapCell {
            hour: h,
            shift_code: shift_code.to_string(),
            productive_minutes: (prod_m * 10.0).round() / 10.0,
            downtime_minutes: (dt_m * 10.0).round() / 10.0,
            efficiency_pct: (eff * 10.0).round() / 10.0,
        });
    }

    // === PER-OPERATOR (COLLEAGUE) INDIVIDUAL STATS ===
    let op_rows = sqlx::query(
        "SELECT id, code, full_name_enc, role_code FROM operators WHERE active = 1 ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;

    let mut operator_stats = Vec::with_capacity(op_rows.len());
    for opr in op_rows {
        let oid: i64 = opr.get("id");
        let ocode: String = opr.get("code");
        let full_name = state
            .vault
            .decrypt(&opr.get::<String, _>("full_name_enc"))
            .unwrap_or_else(|_| ocode.clone());
        let role_code: String = opr.get("role_code");

        let r_stat = sqlx::query(
            "SELECT COUNT(*) as cnt,
                    CAST(COALESCE(SUM(pr.good_qty), 0.0) AS REAL) as g,
                    CAST(COALESCE(SUM(pr.scrap_qty), 0.0) AS REAL) as s,
                    COALESCE(SUM(pr.net_duration_seconds), 0) as prod,
                    CAST(COALESCE(SUM(pr.good_qty * o.std_time_sec_per_unit), 0.0) AS REAL) as earned
             FROM production_reports pr
             JOIN operations o ON o.id = pr.operation_id
             WHERE pr.operator_id = ? AND pr.report_type IN ('NORMAL', 'DETACH_PARTIAL')",
        )
        .bind(oid)
        .fetch_one(&state.db)
        .await?;

        let cnt: i64 = r_stat.get("cnt");
        let g: f64 = r_stat.get("g");
        let s: f64 = r_stat.get("s");
        let prod: i64 = r_stat.get("prod");
        let earned: f64 = r_stat.get("earned");

        let setup_s: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(actual_sec), 0) FROM setup_logs WHERE operator_id = ?",
        )
        .bind(oid)
        .fetch_one(&state.db)
        .await?;

        let dt_s: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(duration_seconds), 0) FROM downtime_logs WHERE operator_id = ?",
        )
        .bind(oid)
        .fetch_one(&state.db)
        .await?;

        let olm_s: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(total_seconds), 0) FROM attendance_logs WHERE operator_id = ? AND clock_out_at IS NOT NULL",
        )
        .bind(oid)
        .fetch_one(&state.db)
        .await?;

        let anom_cnt: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM olm_anomalies WHERE operator_id = ?",
        )
        .bind(oid)
        .fetch_one(&state.db)
        .await?;

        let unacc = (olm_s - (prod + setup_s + dt_s)).max(0);
        let scrap_pct = if g + s > 0.0 {
            (s / (g + s) * 1000.0).round() / 10.0
        } else {
            0.0
        };
        let eff_pct = if prod > 0 {
            ((earned / prod as f64).min(1.5) * 1000.0).round() / 10.0
        } else {
            0.0
        };

        operator_stats.push(OperatorStatsItem {
            operator_id: oid,
            operator_code: ocode,
            full_name,
            role_code,
            reports_count: cnt,
            good_qty: g,
            scrap_qty: s,
            scrap_pct,
            productive_sec: prod,
            setup_sec: setup_s,
            downtime_sec: dt_s,
            olm_present_sec: olm_s,
            unaccounted_sec: unacc,
            efficiency_pct: eff_pct,
            anomalies_count: anom_cnt,
        });
    }

    // === PER-HALL (CSARNOK / RÉSZLEG) STATS ===
    let hall_rows = sqlx::query("SELECT code, name, plant_code FROM halls WHERE active = 1 ORDER BY code")
        .fetch_all(&state.db)
        .await?;
    let mut hall_stats = Vec::with_capacity(hall_rows.len());
    for hr in hall_rows {
        let hcode: String = hr.get("code");
        let hname: String = hr.get("name");
        let pcode: String = hr.get("plant_code");

        let r_stat = sqlx::query(
            "SELECT CAST(COALESCE(SUM(pr.good_qty), 0.0) AS REAL) as g,
                    CAST(COALESCE(SUM(pr.scrap_qty), 0.0) AS REAL) as s,
                    COALESCE(SUM(pr.net_duration_seconds), 0) as prod,
                    CAST(COALESCE(SUM(pr.good_qty * o.std_time_sec_per_unit), 0.0) AS REAL) as earned
             FROM production_reports pr
             JOIN operations o ON o.id = pr.operation_id
             JOIN workstations w ON w.code = pr.workstation_code
             WHERE w.hall_code = ? AND pr.report_type IN ('NORMAL', 'DETACH_PARTIAL')",
        )
        .bind(&hcode)
        .fetch_one(&state.db)
        .await?;

        let g: f64 = r_stat.get("g");
        let s: f64 = r_stat.get("s");
        let prod: i64 = r_stat.get("prod");
        let earned: f64 = r_stat.get("earned");

        let setup_s: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(sl.actual_sec), 0) FROM setup_logs sl JOIN workstations w ON w.code = sl.workstation_code WHERE w.hall_code = ?",
        )
        .bind(&hcode)
        .fetch_one(&state.db)
        .await?;
        let dt_s: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(dl.duration_seconds), 0) FROM downtime_logs dl JOIN workstations w ON w.code = dl.workstation_code WHERE w.hall_code = ?",
        )
        .bind(&hcode)
        .fetch_one(&state.db)
        .await?;
        let active_ops: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT aj.operator_id) FROM active_jobs aj JOIN workstations w ON w.code = aj.workstation_code WHERE w.hall_code = ? AND aj.status IN ('RUNNING','DOWNTIME','SETUP')",
        )
        .bind(&hcode)
        .fetch_one(&state.db)
        .await?;
        let open_tkt: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM tickets t JOIN workstations w ON w.code = t.workstation_code WHERE w.hall_code = ? AND t.status NOT IN ('RESOLVED','CLOSED')",
        )
        .bind(&hcode)
        .fetch_one(&state.db)
        .await?;

        let denom = prod + setup_s + dt_s;
        let oee_h = if prod > 0 && denom > 0 && (g + s) > 0.0 {
            let av = prod as f64 / denom as f64;
            let pf = (earned / prod as f64).min(1.5);
            let ql = g / (g + s);
            (av * pf * ql * 1000.0).round() / 10.0
        } else {
            0.0
        };

        hall_stats.push(HallStatsItem {
            hall_code: hcode,
            hall_name: hname,
            plant_code: pcode,
            good_qty: g,
            scrap_qty: s,
            productive_sec: prod,
            setup_sec: setup_s,
            downtime_sec: dt_s,
            oee_pct: oee_h,
            active_operators_count: active_ops,
            open_tickets_count: open_tkt,
        });
    }

    // === PER-WORKSTATION (MUNKATERÜLET) STATS ===
    let ws_rows = sqlx::query(
        "SELECT code, name, hall_code FROM workstations WHERE active = 1 ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;
    let mut workstation_stats = Vec::with_capacity(ws_rows.len());
    for wr in ws_rows {
        let wcode: String = wr.get("code");
        let wname: String = wr.get("name");
        let hcode: Option<String> = wr.get("hall_code");

        let r_stat = sqlx::query(
            "SELECT CAST(COALESCE(SUM(pr.good_qty), 0.0) AS REAL) as g,
                    CAST(COALESCE(SUM(pr.scrap_qty), 0.0) AS REAL) as s,
                    COALESCE(SUM(pr.net_duration_seconds), 0) as prod,
                    CAST(COALESCE(SUM(pr.good_qty * o.std_time_sec_per_unit), 0.0) AS REAL) as earned
             FROM production_reports pr
             JOIN operations o ON o.id = pr.operation_id
             WHERE pr.workstation_code = ? AND pr.report_type IN ('NORMAL', 'DETACH_PARTIAL')",
        )
        .bind(&wcode)
        .fetch_one(&state.db)
        .await?;

        let g: f64 = r_stat.get("g");
        let s: f64 = r_stat.get("s");
        let prod: i64 = r_stat.get("prod");
        let earned: f64 = r_stat.get("earned");

        let setup_s: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(actual_sec), 0) FROM setup_logs WHERE workstation_code = ?",
        )
        .bind(&wcode)
        .fetch_one(&state.db)
        .await?;
        let dt_s: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(duration_seconds), 0) FROM downtime_logs WHERE workstation_code = ?",
        )
        .bind(&wcode)
        .fetch_one(&state.db)
        .await?;
        let open_tkt: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM tickets WHERE workstation_code = ? AND status NOT IN ('RESOLVED','CLOSED')",
        )
        .bind(&wcode)
        .fetch_one(&state.db)
        .await?;

        let denom = prod + setup_s + dt_s;
        let oee_w = if prod > 0 && denom > 0 && (g + s) > 0.0 {
            let av = prod as f64 / denom as f64;
            let pf = (earned / prod as f64).min(1.5);
            let ql = g / (g + s);
            (av * pf * ql * 1000.0).round() / 10.0
        } else {
            0.0
        };

        workstation_stats.push(WorkstationStatsItem {
            workstation_code: wcode,
            workstation_name: wname,
            hall_code: hcode,
            good_qty: g,
            scrap_qty: s,
            productive_sec: prod,
            setup_sec: setup_s,
            downtime_sec: dt_s,
            oee_pct: oee_w,
            open_tickets_count: open_tkt,
        });
    }

    Ok(AnalyticsOverviewDto {
        availability_pct: (availability * 1000.0).round() / 10.0,
        performance_pct: (performance * 1000.0).round() / 10.0,
        quality_pct: (quality * 1000.0).round() / 10.0,
        oee_pct: (oee * 1000.0).round() / 10.0,
        total_good_qty,
        total_scrap_qty,
        total_productive_sec,
        total_setup_sec,
        total_downtime_sec,
        total_olm_present_sec,
        unaccounted_sec,
        open_anomalies,
        pending_takt_proposals,
        downtime_pareto,
        scrap_breakdown,
        smed_stats,
        maintenance_kpis,
        hourly_heatmap,
        operator_stats,
        hall_stats,
        workstation_stats,
    })
}

pub async fn get_flow_map_snapshot(state: &AppState) -> AppResult<FlowMapSnapshotDto> {
    let center_x: i32 = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'flow_center_x'",
    )
    .fetch_optional(&state.db)
    .await?
    .and_then(|v| v.parse().ok())
    .unwrap_or(490);

    let center_y: i32 = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'flow_center_y'",
    )
    .fetch_optional(&state.db)
    .await?
    .and_then(|v| v.parse().ok())
    .unwrap_or(240);

    let plant_rows = sqlx::query(
        "SELECT code, name, flow_x, flow_y, active FROM plants WHERE active = 1 ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;
    let plants: Vec<PlantDto> = plant_rows
        .into_iter()
        .map(|r| PlantDto {
            code: r.get("code"),
            name: r.get("name"),
            flow_x: r.get("flow_x"),
            flow_y: r.get("flow_y"),
            active: r.get::<i64, _>("active") == 1,
        })
        .collect();

    let hall_rows = sqlx::query(
        "SELECT code, name, plant_code, olm_mode_override, flow_x, flow_y, active
         FROM halls WHERE active = 1 ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;
    let halls: Vec<HallDto> = hall_rows
        .into_iter()
        .map(|r| HallDto {
            code: r.get("code"),
            name: r.get("name"),
            plant_code: r.get("plant_code"),
            olm_mode_override: r.get("olm_mode_override"),
            flow_x: r.get("flow_x"),
            flow_y: r.get("flow_y"),
            active: r.get::<i64, _>("active") == 1,
        })
        .collect();

    let workstations = get_workstations_live_status(state).await?;

    let aj_rows = sqlx::query(
        "SELECT aj.operation_id, aj.workstation_code, aj.status, aj.started_at,
                w.gyr_number, w.item_code, i.name as item_name,
                o.op_number, o.op_name,
                CAST(o.completed_qty AS REAL) as completed_qty,
                CAST(o.scrap_qty AS REAL) as scrap_qty,
                CAST(o.open_qty AS REAL) as open_qty,
                ws.name as ws_name, ws.plant_code, ws.hall_code, h.name as hall_name,
                opr.code as op_code, opr.full_name_enc
         FROM active_jobs aj
         JOIN operations o ON o.id = aj.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         JOIN items i ON i.code = w.item_code
         JOIN workstations ws ON ws.code = aj.workstation_code
         LEFT JOIN halls h ON h.code = ws.hall_code
         JOIN operators opr ON opr.id = aj.operator_id
         WHERE aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP')
         ORDER BY aj.started_at ASC",
    )
    .fetch_all(&state.db)
    .await?;

    let mut live_processes: Vec<LiveProcessItemDto> = Vec::new();
    let mut index_by_key: HashMap<(i64, String), usize> = HashMap::new();

    for r in aj_rows {
        let op_id: i64 = r.get("operation_id");
        let ws_code: String = r.get("workstation_code");
        let key = (op_id, ws_code.clone());
        let op_code: String = r.get("op_code");
        let enc_name: String = r.get("full_name_enc");
        let full_name = state
            .vault
            .decrypt(&enc_name)
            .unwrap_or_else(|_| op_code.clone());
        let worker_label = format!("{op_code} ({full_name})");
        let aj_status: String = r.get("status");
        let started_str: String = r.get("started_at");
        let started_at = DateTime::parse_from_rfc3339(&started_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        if let Some(&idx) = index_by_key.get(&key) {
            let entry = &mut live_processes[idx];
            if !entry.workers.contains(&worker_label) {
                entry.workers.push(worker_label);
                entry.workers_count = entry.workers.len();
            }
            if started_at < entry.started_at {
                entry.started_at = started_at;
            }
            if aj_status == "DOWNTIME" || (aj_status == "SETUP" && entry.status == "RUNNING") {
                entry.status = aj_status;
            }
        } else {
            let open_dt: Option<String> = sqlx::query_scalar(
                "SELECT dr.code || ' - ' || dr.description
                 FROM downtime_logs dl
                 JOIN downtime_reasons dr ON dr.code = dl.reason_code
                 WHERE dl.workstation_code = ? AND dl.ended_at IS NULL
                 ORDER BY dl.id DESC LIMIT 1",
            )
            .bind(&ws_code)
            .fetch_optional(&state.db)
            .await?;

            let idx = live_processes.len();
            index_by_key.insert(key, idx);
            live_processes.push(LiveProcessItemDto {
                operation_id: op_id,
                gyr_number: r.get("gyr_number"),
                item_code: r.get("item_code"),
                item_name: r.get("item_name"),
                op_number: r.get("op_number"),
                op_name: r.get("op_name"),
                workstation_code: ws_code,
                workstation_name: r.get("ws_name"),
                plant_code: r.get("plant_code"),
                hall_code: r.get("hall_code"),
                hall_name: r.get("hall_name"),
                status: if open_dt.is_some() {
                    "DOWNTIME".to_string()
                } else {
                    aj_status
                },
                workers: vec![worker_label],
                workers_count: 1,
                started_at,
                downtime_reason: open_dt,
                good_qty: r.get("completed_qty"),
                scrap_qty: r.get("scrap_qty"),
                open_qty: r.get("open_qty"),
            });
        }
    }

    let lan_urls = crate::network::lan_http_urls(state.config.server.port);

    Ok(FlowMapSnapshotDto {
        center_x,
        center_y,
        plants,
        halls,
        workstations,
        live_processes,
        lan_urls,
    })
}

pub async fn save_flow_layout(
    state: &AppState,
    actor_id: i64,
    actor_code: &str,
    source_ip: &str,
    req: SaveFlowLayoutRequest,
) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    for n in &req.nodes {
        match n.kind.to_uppercase().as_str() {
            "CENTER" => {
                for (k, v) in [
                    ("flow_center_x", n.flow_x.to_string()),
                    ("flow_center_y", n.flow_y.to_string()),
                ] {
                    sqlx::query(
                        "INSERT INTO system_settings (key, value) VALUES (?, ?)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    )
                    .bind(k)
                    .bind(v)
                    .execute(&mut *tx)
                    .await?;
                }
            }
            "PLANT" => {
                sqlx::query("UPDATE plants SET flow_x = ?, flow_y = ? WHERE code = ?")
                    .bind(n.flow_x)
                    .bind(n.flow_y)
                    .bind(&n.code)
                    .execute(&mut *tx)
                    .await?;
            }
            "HALL" => {
                sqlx::query("UPDATE halls SET flow_x = ?, flow_y = ? WHERE code = ?")
                    .bind(n.flow_x)
                    .bind(n.flow_y)
                    .bind(&n.code)
                    .execute(&mut *tx)
                    .await?;
            }
            "WORKSTATION" => {
                sqlx::query("UPDATE workstations SET flow_x = ?, flow_y = ? WHERE code = ?")
                    .bind(n.flow_x)
                    .bind(n.flow_y)
                    .bind(&n.code)
                    .execute(&mut *tx)
                    .await?;
            }
            _ => {}
        }
    }
    tx.commit().await?;

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "FLOW_LAYOUT_SAVED",
        "flow_layout",
        "global",
        None,
        Some(format!(r#"{{"nodes_saved":{}}}"#, req.nodes.len())),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "FLOW-MAP".into(),
        action: "LAYOUT_UPDATED".into(),
    });
    Ok(())
}

pub async fn get_plant_supervision(
    state: &AppState,
    plant_code: Option<&str>,
) -> AppResult<PlantSupervisionDto> {
    let plant_name: Option<String> = if let Some(pc) = plant_code {
        sqlx::query_scalar("SELECT name FROM plants WHERE code = ?")
            .bind(pc)
            .fetch_optional(&state.db)
            .await?
    } else {
        None
    };

    let ws_in_plant: HashSet<String> = if let Some(pc) = plant_code {
        sqlx::query_scalar::<_, String>("SELECT code FROM workstations WHERE plant_code = ?")
            .bind(pc)
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .collect()
    } else {
        HashSet::new()
    };

    let op_rows = sqlx::query(
        "SELECT id, code, full_name_enc, role_code, default_plant_code, active
         FROM operators
         ORDER BY code",
    )
    .fetch_all(&state.db)
    .await?;

    let all_active_jobs = mes_service::list_active_jobs(state, None).await?;

    let mut workers = Vec::new();
    let mut tracked_op_ids: HashSet<i64> = HashSet::new();
    let mut home_plant_op_ids: HashSet<i64> = HashSet::new();

    for r in op_rows {
        let op_id: i64 = r.get("id");
        let code: String = r.get("code");
        let role_code: String = r.get("role_code");
        let def_plant: Option<String> = r.get("default_plant_code");
        let active: bool = r.get::<i64, _>("active") == 1;
        let full_name = state
            .vault
            .decrypt(&r.get::<String, _>("full_name_enc"))
            .unwrap_or_else(|_| code.clone());

        let sess_ws: Option<String> = sqlx::query_scalar(
            "SELECT workstation_code FROM user_sessions WHERE operator_id = ? AND is_active = 1 ORDER BY id DESC LIMIT 1",
        )
        .bind(op_id)
        .fetch_optional(&state.db)
        .await?;

        let my_active: Vec<&ActiveJobDto> = all_active_jobs
            .iter()
            .filter(|j| j.operator_id == op_id)
            .collect();

        let current_ws = my_active
            .first()
            .map(|j| j.workstation_code.clone())
            .or(sess_ws);

        let belongs_to_plant = if let Some(pc) = plant_code {
            let in_default = def_plant.as_deref() == Some(pc);
            if in_default {
                home_plant_op_ids.insert(op_id);
            }
            let working_here = my_active
                .iter()
                .any(|j| ws_in_plant.contains(&j.workstation_code));
            let sess_here = current_ws
                .as_ref()
                .map(|w| ws_in_plant.contains(w))
                .unwrap_or(false);
            let reported_here: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM production_reports pr
                 JOIN workstations ws ON ws.code = pr.workstation_code
                 WHERE pr.operator_id = ? AND ws.plant_code = ?",
            )
            .bind(op_id)
            .bind(pc)
            .fetch_one(&state.db)
            .await?;
            in_default || working_here || sess_here || reported_here > 0
        } else {
            true
        };

        if !belongs_to_plant {
            continue;
        }
        tracked_op_ids.insert(op_id);

        let current_hall: Option<String> = if let Some(ref w) = current_ws {
            sqlx::query_scalar("SELECT hall_code FROM workstations WHERE code = ?")
                .bind(w)
                .fetch_optional(&state.db)
                .await?
                .flatten()
        } else {
            None
        };

        let att_str: Option<String> = sqlx::query_scalar(
            "SELECT clock_in_at FROM attendance_logs WHERE operator_id = ? AND clock_out_at IS NULL ORDER BY id DESC LIMIT 1",
        )
        .bind(op_id)
        .fetch_optional(&state.db)
        .await?;
        let olm_clocked_in = att_str.is_some();
        let olm_clock_in_at = att_str.and_then(|s| {
            DateTime::parse_from_rfc3339(&s)
                .ok()
                .map(|d| d.with_timezone(&Utc))
        });

        let active_jobs_summary: Vec<String> = my_active
            .iter()
            .map(|j| {
                format!(
                    "{} ({} - {}) [{}] @ {}",
                    j.gyr_number, j.op_number, j.op_name, j.status, j.workstation_code
                )
            })
            .collect();

        let rep_row = sqlx::query(
            "SELECT COUNT(*) as cnt,
                    CAST(COALESCE(SUM(good_qty), 0.0) AS REAL) as g,
                    CAST(COALESCE(SUM(scrap_qty), 0.0) AS REAL) as s,
                    COALESCE(SUM(net_duration_seconds), 0) as net
             FROM production_reports
             WHERE operator_id = ?",
        )
        .bind(op_id)
        .fetch_one(&state.db)
        .await?;

        let dt_sec: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(duration_seconds), 0) FROM downtime_logs WHERE operator_id = ?",
        )
        .bind(op_id)
        .fetch_one(&state.db)
        .await?;

        let anomalies_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM olm_anomalies WHERE operator_id = ?",
        )
        .bind(op_id)
        .fetch_one(&state.db)
        .await?;

        workers.push(PlantWorkerDetailDto {
            operator_id: op_id,
            code,
            full_name,
            role_code,
            default_plant_code: def_plant,
            active,
            olm_clocked_in,
            olm_clock_in_at,
            current_workstation: current_ws,
            current_hall,
            active_jobs_summary,
            reports_count: rep_row.get("cnt"),
            good_qty: rep_row.get("g"),
            scrap_qty: rep_row.get("s"),
            productive_sec: rep_row.get("net"),
            downtime_sec: dt_sec,
            anomalies_count,
        });
    }

    let active_jobs: Vec<ActiveJobDto> = all_active_jobs
        .into_iter()
        .filter(|j| {
            if plant_code.is_none() {
                true
            } else {
                ws_in_plant.contains(&j.workstation_code) || home_plant_op_ids.contains(&j.operator_id)
            }
        })
        .collect();

    let rep_rows = sqlx::query(
        "SELECT pr.id, pr.reported_at, pr.operator_id, opr.code as operator_code, opr.full_name_enc,
                w.gyr_number, w.item_code, i.name as item_name,
                o.op_number, o.op_name, pr.workstation_code, ws.plant_code, ws.hall_code,
                CAST(pr.good_qty AS REAL) as good_qty,
                CAST(pr.scrap_qty AS REAL) as scrap_qty,
                pr.net_duration_seconds, pr.report_type, pr.notes
         FROM production_reports pr
         JOIN operations o ON o.id = pr.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         JOIN items i ON i.code = w.item_code
         JOIN operators opr ON opr.id = pr.operator_id
         LEFT JOIN workstations ws ON ws.code = pr.workstation_code
         ORDER BY pr.id DESC
         LIMIT 250",
    )
    .fetch_all(&state.db)
    .await?;

    let mut reported_jobs = Vec::new();
    for r in rep_rows {
        let pr_op_id: i64 = r.get("operator_id");
        let pr_plant: Option<String> = r.get("plant_code");
        if let Some(pc) = plant_code {
            if pr_plant.as_deref() != Some(pc) && !home_plant_op_ids.contains(&pr_op_id) {
                continue;
            }
        }
        let op_code: String = r.get("operator_code");
        let op_name = state
            .vault
            .decrypt(&r.get::<String, _>("full_name_enc"))
            .unwrap_or_else(|_| op_code.clone());
        let rep_str: String = r.get("reported_at");
        let reported_at = DateTime::parse_from_rfc3339(&rep_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        reported_jobs.push(PlantReportHistoryDto {
            id: r.get("id"),
            reported_at,
            gyr_number: r.get("gyr_number"),
            item_code: r.get("item_code"),
            item_name: r.get("item_name"),
            op_number: r.get("op_number"),
            op_name: r.get("op_name"),
            workstation_code: r.get("workstation_code"),
            hall_code: r.get("hall_code"),
            operator_code: op_code,
            operator_name: op_name,
            good_qty: r.get("good_qty"),
            scrap_qty: r.get("scrap_qty"),
            net_duration_seconds: r.get("net_duration_seconds"),
            report_type: r.get("report_type"),
            notes: r.get("notes"),
        });
    }

    Ok(PlantSupervisionDto {
        plant_code: plant_code.map(str::to_string),
        plant_name,
        workers,
        active_jobs,
        reported_jobs,
    })
}
