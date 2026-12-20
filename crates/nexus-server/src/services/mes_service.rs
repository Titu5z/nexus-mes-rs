use crate::audit::record_audit;
use crate::error::{AppError, AppResult};
use crate::services::olm_service::{get_active_attendance, get_effective_olm_mode};
use crate::state::AppState;
use chrono::{DateTime, Local, NaiveTime, TimeZone, Utc};
use nexus_core::models::{
    ActiveJobDto, BomRequirementDto, BomSummaryDto, CoOperatorInfo, CreateShiftHandoverRequest,
    DetachOperatorRequest, InventoryLotDto, OlmMode, OperationQueueDto, ReportProductionRequest,
    ReportProductionResponse, SetupLogDto, ShiftHandoverDto, StartDowntimeRequest,
    TaktProposalDto, WorkstationCapacityDto, WsEvent,
};
use nexus_core::takt::evaluate_takt_learning;
use sqlx::Row;

async fn fetch_bom_summary(
    state: &AppState,
    gyr_id: &str,
    op_number: i32,
    open_qty: f64,
) -> AppResult<Vec<BomSummaryDto>> {
    let rows = sqlx::query(
        "SELECT b.component_item_code, i.name as comp_name, i.unit, b.qty_per_unit,
                i.allow_negative_stock,
                CAST(COALESCE((SELECT SUM(free_qty) FROM inventory_lots WHERE item_code = b.component_item_code), 0.0) AS REAL) as avail
         FROM bom_components b
         JOIN items i ON i.code = b.component_item_code
         WHERE b.gyr_id = ? AND b.op_number = ?",
    )
    .bind(gyr_id)
    .bind(op_number)
    .fetch_all(&state.db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let qpu: f64 = r.get("qty_per_unit");
            BomSummaryDto {
                component_item_code: r.get("component_item_code"),
                component_item_name: r.get("comp_name"),
                unit: r.get("unit"),
                qty_per_unit: qpu,
                required_for_open_qty: (qpu * open_qty * 100.0).round() / 100.0,
                available_stock: r.get("avail"),
                allow_negative_stock: r.get::<i64, _>("allow_negative_stock") == 1,
            }
        })
        .collect())
}

pub async fn list_operations_queue(
    state: &AppState,
    workstation_code: Option<&str>,
    hall_of_ws: Option<&str>,
    include_closed: bool,
) -> AppResult<Vec<OperationQueueDto>> {
    let mut query = String::from(
        "SELECT o.id, o.gyr_id, w.gyr_number, o.op_number, o.op_name, w.item_code, i.name as item_name,
                i.unit, o.workstation_code, o.machine_code, w.due_date, w.ordered_qty, o.open_qty,
                o.completed_qty, o.scrap_qty, o.status, w.radan_sent, o.is_key_op,
                o.std_time_sec_per_unit, o.planned_setup_sec, o.notes,
                COALESCE(o.priority_rank, 100) as priority_rank, COALESCE(o.is_urgent, 0) as is_urgent
         FROM operations o
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         JOIN items i ON i.code = w.item_code
         WHERE 1=1 ",
    );
    if !include_closed {
        query.push_str("AND o.status != 'C' AND o.open_qty > 0 ");
    }
    if workstation_code.is_some() {
        query.push_str("AND o.workstation_code = ? ");
    }
    if hall_of_ws.is_some() {
        query.push_str(
            "AND EXISTS (
                SELECT 1 FROM workstations ws_op
                JOIN workstations ws_cur ON ws_cur.code = ?
                WHERE ws_op.code = o.workstation_code
                  AND ((ws_op.hall_code IS NOT NULL AND ws_op.hall_code = ws_cur.hall_code) OR ws_op.code = ws_cur.code)
            ) ",
        );
    }
    query.push_str("ORDER BY COALESCE(o.is_urgent, 0) DESC, COALESCE(o.priority_rank, 100) ASC, w.due_date ASC, o.gyr_id ASC, o.op_number ASC LIMIT 500");

    let mut q = sqlx::query(&query);
    if let Some(ws) = workstation_code {
        q = q.bind(ws);
    }
    if let Some(hof) = hall_of_ws {
        q = q.bind(hof);
    }
    let rows = q.fetch_all(&state.db).await?;

    // Active operators per operation
    let active_rows = sqlx::query(
        "SELECT aj.operation_id, op.code as operator_code
         FROM active_jobs aj
         JOIN operators op ON op.id = aj.operator_id
         WHERE aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
    )
    .fetch_all(&state.db)
    .await?;

    let mut active_map: std::collections::HashMap<i64, Vec<String>> =
        std::collections::HashMap::new();
    for r in active_rows {
        let op_id: i64 = r.get("operation_id");
        let code: String = r.get("operator_code");
        active_map.entry(op_id).or_default().push(code);
    }

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let id: i64 = r.get("id");
        let gyr_id: String = r.get("gyr_id");
        let op_number: i32 = r.get("op_number");
        let open_qty: f64 = r.get("open_qty");
        let bom_summary = fetch_bom_summary(state, &gyr_id, op_number, open_qty).await?;
        let fai_cnt: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM fai_records WHERE operation_id = ? AND passed = 1",
        )
        .bind(id)
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);
        let quality_hold_reason = crate::services::quality_service::active_hold_reason_for_operation(state, id)
            .await
            .ok()
            .flatten();
        out.push(OperationQueueDto {
            id,
            gyr_id,
            gyr_number: r.get("gyr_number"),
            op_number,
            op_name: r.get("op_name"),
            item_code: r.get("item_code"),
            item_name: r.get("item_name"),
            unit: r.get("unit"),
            workstation_code: r.get("workstation_code"),
            machine_code: r.get("machine_code"),
            due_date: r.get("due_date"),
            ordered_qty: r.get("ordered_qty"),
            open_qty,
            completed_qty: r.get("completed_qty"),
            scrap_qty: r.get("scrap_qty"),
            status: r.get("status"),
            radan_sent: r.get::<i64, _>("radan_sent") == 1,
            is_key_op: r.get::<i64, _>("is_key_op") == 1,
            std_time_sec_per_unit: r.get("std_time_sec_per_unit"),
            planned_setup_sec: r.get("planned_setup_sec"),
            active_operators: active_map.remove(&id).unwrap_or_default(),
            bom_summary,
            notes: r.get("notes"),
            fai_passed: fai_cnt > 0,
            quality_hold_reason,
            priority_rank: r.try_get("priority_rank").unwrap_or(100),
            is_urgent: r.try_get::<i64, _>("is_urgent").unwrap_or(0) == 1,
        });
    }
    Ok(out)
}

pub async fn list_active_jobs(
    state: &AppState,
    operator_id: Option<i64>,
) -> AppResult<Vec<ActiveJobDto>> {
    let base = "SELECT aj.id, aj.operation_id, aj.operator_id, opr.code as operator_code,
                       o.gyr_id, w.gyr_number, o.op_number, o.op_name, aj.workstation_code,
                       w.item_code, i.name as item_name, o.open_qty, o.completed_qty, o.scrap_qty,
                       aj.started_at, aj.paused_seconds, aj.status, o.planned_setup_sec
                FROM active_jobs aj
                JOIN operations o ON o.id = aj.operation_id
                JOIN work_orders w ON w.gyr_id = o.gyr_id
                JOIN items i ON i.code = w.item_code
                JOIN operators opr ON opr.id = aj.operator_id
                WHERE aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP') ";

    let rows = if let Some(op_id) = operator_id {
        let q = format!("{base} AND aj.operator_id = ? ORDER BY aj.id DESC");
        sqlx::query(&q).bind(op_id).fetch_all(&state.db).await?
    } else {
        let q = format!("{base} ORDER BY aj.id DESC");
        sqlx::query(&q).fetch_all(&state.db).await?
    };

    let mut result = Vec::with_capacity(rows.len());
    for r in rows {
        let aj_id: i64 = r.get("id");
        let op_id: i64 = r.get("operation_id");
        let oper_id: i64 = r.get("operator_id");
        let started_str: String = r.get("started_at");
        let started_at = DateTime::parse_from_rfc3339(&started_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        let active_dt: Option<String> = sqlx::query_scalar(
            "SELECT dr.code || ' - ' || dr.description
             FROM downtime_logs dl
             JOIN downtime_reasons dr ON dr.code = dl.reason_code
             WHERE dl.active_job_id = ? AND dl.ended_at IS NULL
             ORDER BY dl.id DESC LIMIT 1",
        )
        .bind(aj_id)
        .fetch_optional(&state.db)
        .await?;

        let setup_row = sqlx::query(
            "SELECT id, started_at FROM setup_logs
             WHERE operation_id = ? AND operator_id = ? AND ended_at IS NULL
             ORDER BY id DESC LIMIT 1",
        )
        .bind(op_id)
        .bind(oper_id)
        .fetch_optional(&state.db)
        .await?;

        let (active_setup_id, setup_started_at) = if let Some(sr) = setup_row {
            let sid: i64 = sr.get("id");
            let st_str: String = sr.get("started_at");
            let st_at = DateTime::parse_from_rfc3339(&st_str)
                .ok()
                .map(|d| d.with_timezone(&Utc));
            (Some(sid), st_at)
        } else {
            (None, None)
        };

        let co_rows = sqlx::query(
            "SELECT aj.id as aj_id, opr.id as opr_id, opr.code, opr.full_name_enc
             FROM active_jobs aj
             JOIN operators opr ON opr.id = aj.operator_id
             WHERE aj.operation_id = ? AND aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
        )
        .bind(op_id)
        .fetch_all(&state.db)
        .await?;
        let mut co_operators = Vec::with_capacity(co_rows.len());
        let mut crew = Vec::with_capacity(co_rows.len());
        for c in co_rows {
            let c_code: String = c.get("code");
            let c_name = state
                .vault
                .decrypt(&c.get::<String, _>("full_name_enc"))
                .unwrap_or_else(|_| c_code.clone());
            co_operators.push(c_code.clone());
            crew.push(CoOperatorInfo {
                active_job_id: c.get("aj_id"),
                operator_id: c.get("opr_id"),
                operator_code: c_code,
                operator_name: c_name,
            });
        }

        let gyr_id_val: String = r.get("gyr_id");
        let op_num_val: i32 = r.get("op_number");
        let open_qty_val: f64 = r.get("open_qty");
        let bom_summary = fetch_bom_summary(state, &gyr_id_val, op_num_val, open_qty_val).await?;

        result.push(ActiveJobDto {
            id: aj_id,
            operation_id: op_id,
            operator_id: oper_id,
            operator_code: r.get("operator_code"),
            gyr_id: gyr_id_val,
            gyr_number: r.get("gyr_number"),
            op_number: op_num_val,
            op_name: r.get("op_name"),
            workstation_code: r.get("workstation_code"),
            item_code: r.get("item_code"),
            item_name: r.get("item_name"),
            open_qty: open_qty_val,
            completed_qty: r.get("completed_qty"),
            scrap_qty: r.get("scrap_qty"),
            started_at,
            paused_seconds: r.get("paused_seconds"),
            status: r.get("status"),
            active_downtime_reason: active_dt,
            active_setup_id,
            setup_started_at,
            planned_setup_sec: r.get("planned_setup_sec"),
            co_operators,
            crew,
            bom_summary,
        });
    }
    Ok(result)
}

pub async fn start_job(
    state: &AppState,
    operator_id: i64,
    operator_code: &str,
    operation_id: i64,
    workstation_override: Option<&str>,
    co_operator_ids: Vec<i64>,
    source_ip: &str,
) -> AppResult<ActiveJobDto> {
    let op_row = sqlx::query(
        "SELECT o.id, o.gyr_id, o.workstation_code, o.open_qty, o.status, w.allow_parallel_jobs, w.hall_code
         FROM operations o
         JOIN workstations w ON w.code = o.workstation_code
         WHERE o.id = ?",
    )
    .bind(operation_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("A kiválasztott művelet nem található".into()))?;

    let gyr_id: String = op_row.get("gyr_id");
    let op_ws_code: String = op_row.get("workstation_code");
    let op_hall_code: Option<String> = op_row.get("hall_code");
    let ws_code: String = workstation_override
        .map(|s| s.to_string())
        .unwrap_or_else(|| op_ws_code.clone());
    if ws_code != op_ws_code {
        let cur_hall: Option<String> = sqlx::query_scalar(
            "SELECT hall_code FROM workstations WHERE code = ?",
        )
        .bind(&ws_code)
        .fetch_optional(&state.db)
        .await?
        .flatten();
        let same_hall = op_hall_code.is_some() && op_hall_code == cur_hall;
        if !same_hall {
            return Err(AppError::Forbidden(format!(
                "Ez a munkafolyamat másik üzemrészben ({op_ws_code}) végezhető! Állj át arra az üzemrészre / munkahelyre a felvételhez."
            )));
        }
    }
    let open_qty: f64 = op_row.get("open_qty");
    let status: String = op_row.get("status");
    let allow_parallel: bool = op_row.get::<i64, _>("allow_parallel_jobs") == 1;

    if status == "C" || open_qty <= 0.0 {
        return Err(AppError::Conflict("Ez a művelet már le van zárva (nyitott mennyiség 0).".into()));
    }
    if let Some(hold_reason) = crate::services::quality_service::active_hold_reason_for_operation(state, operation_id).await? {
        return Err(AppError::Forbidden(format!(
            "⛔ MEO MINŐSÉGI ZÁROLÁS AKTÍV: {hold_reason}. A munka nem vehető fel a MEO feloldásáig!"
        )));
    }

    // Tooling calibration & operator competency checks
    crate::services::quality_service::check_workstation_tooling(state, &ws_code).await?;
    crate::services::quality_service::check_operator_competency(
        state,
        operator_id,
        operator_code,
        &ws_code,
    )
    .await?;

    // OLM Mode check for primary operator
    let olm_mode = get_effective_olm_mode(state, Some(&ws_code)).await?;
    if olm_mode == OlmMode::StrictAutoKickout {
        if get_active_attendance(state, operator_id).await?.is_none() {
            return Err(AppError::Forbidden(
                "Szigorú OLM mód aktív! Munkába vétel előtt kötelező az OLM belépés.".into(),
            ));
        }
    }

    // Check if operator already has this exact operation active
    let already_mine: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM active_jobs
         WHERE operator_id = ? AND operation_id = ? AND status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
    )
    .bind(operator_id)
    .bind(operation_id)
    .fetch_one(&state.db)
    .await?;

    if already_mine > 0 {
        return Err(AppError::Conflict("Ez a művelet már munkában van nálad.".into()));
    }

    // Allow taking multiple operations WITHIN THE SAME GYR, or if workstation allows parallel jobs
    if !allow_parallel {
        let other_gyr_active: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM active_jobs aj
             JOIN operations o ON o.id = aj.operation_id
             WHERE aj.operator_id = ? AND aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP') AND o.gyr_id != ?",
        )
        .bind(operator_id)
        .bind(&gyr_id)
        .fetch_one(&state.db)
        .await?;
        if other_gyr_active > 0 {
            return Err(AppError::Conflict(
                "Ezen a munkahelyen másik GYR alatt már fut munkád (azonos GYR-en belül több folyamat is felvehető).".into(),
            ));
        }
    }

    // Validate co-operators (must be active & NOT currently in another active job!)
    let mut valid_co_ids = Vec::new();
    for co_id in co_operator_ids {
        if co_id == operator_id || valid_co_ids.contains(&co_id) {
            continue;
        }
        let busy: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM active_jobs WHERE operator_id = ? AND status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
        )
        .bind(co_id)
        .fetch_one(&state.db)
        .await?;
        if busy > 0 {
            let co_code: String = sqlx::query_scalar("SELECT code FROM operators WHERE id = ?")
                .bind(co_id)
                .fetch_optional(&state.db)
                .await?
                .unwrap_or_else(|| co_id.to_string());
            return Err(AppError::Conflict(format!(
                "A kiválasztott kollega ({co_code}) jelenleg már munkában van, ezért nem vehető fel!"
            )));
        }
        if olm_mode == OlmMode::StrictAutoKickout && get_active_attendance(state, co_id).await?.is_none() {
            let co_code: String = sqlx::query_scalar("SELECT code FROM operators WHERE id = ?")
                .bind(co_id)
                .fetch_optional(&state.db)
                .await?
                .unwrap_or_else(|| co_id.to_string());
            return Err(AppError::Forbidden(format!(
                "Szigorú OLM mód: a kollega ({co_code}) még nincs belépve az OLM-be!"
            )));
        }
        valid_co_ids.push(co_id);
    }

    let now = Utc::now();
    let res = sqlx::query(
        "INSERT INTO active_jobs (operation_id, operator_id, workstation_code, started_at, paused_seconds, status)
         VALUES (?, ?, ?, ?, 0, 'RUNNING')",
    )
    .bind(operation_id)
    .bind(operator_id)
    .bind(&ws_code)
    .bind(now.to_rfc3339())
    .execute(&state.db)
    .await?;

    let aj_id = res.last_insert_rowid();

    for co_id in &valid_co_ids {
        sqlx::query(
            "INSERT INTO active_jobs (operation_id, operator_id, workstation_code, started_at, paused_seconds, status)
             VALUES (?, ?, ?, ?, 0, 'RUNNING')",
        )
        .bind(operation_id)
        .bind(co_id)
        .bind(&ws_code)
        .bind(now.to_rfc3339())
        .execute(&state.db)
        .await?;
    }

    record_audit(
        state,
        Some(operator_id),
        Some(operator_code),
        source_ip,
        "MES_START_JOB",
        "active_jobs",
        &aj_id.to_string(),
        None,
        Some(format!(r#"{{"operation_id":{operation_id},"workstation":"{ws_code}","crew_added":{}}}"#, valid_co_ids.len())),
    )
    .await?;

    // Ha van az operátornak mai műszakvezetői feladata ehhez a művelethez, automatikusan Folyamatban státuszba léptetjük
    let today_str = chrono::Local::now().format("%Y-%m-%d").to_string();
    let _ = sqlx::query(
        "UPDATE daily_operator_tasks SET status = 'IN_PROGRESS', updated_at = ?
         WHERE work_date = ? AND operator_id = ? AND operation_id = ? AND status = 'PENDING'",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(&today_str)
    .bind(operator_id)
    .bind(operation_id)
    .execute(&state.db)
    .await;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "JOB_STARTED".into(),
    });

    list_active_jobs(state, Some(operator_id))
        .await?
        .into_iter()
        .find(|j| j.id == aj_id)
        .ok_or_else(|| AppError::Internal("Aktív munka nem található".into()))
}

pub async fn attach_crew_to_operation(
    state: &AppState,
    operation_id: i64,
    operator_ids: Vec<i64>,
    actor_id: i64,
    actor_code: &str,
    source_ip: &str,
) -> AppResult<usize> {
    let op_row = sqlx::query("SELECT workstation_code, status, open_qty FROM operations WHERE id = ?")
        .bind(operation_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Művelet nem található".into()))?;
    let ws_code: String = op_row.get("workstation_code");
    if op_row.get::<String, _>("status") == "C" || op_row.get::<f64, _>("open_qty") <= 0.0 {
        return Err(AppError::Conflict("Lezárt műveletre nem vehető fel kollega.".into()));
    }
    if let Some(hold_reason) = crate::services::quality_service::active_hold_reason_for_operation(state, operation_id).await? {
        return Err(AppError::Forbidden(format!(
            "⛔ MEO MINŐSÉGI ZÁROLÁS AKTÍV: {hold_reason}. Csapat sem vehető fel rá a feloldásig!"
        )));
    }

    let olm_mode = get_effective_olm_mode(state, Some(&ws_code)).await?;
    let now = Utc::now().to_rfc3339();
    let mut added = 0usize;

    for oid in operator_ids {
        let busy: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM active_jobs WHERE operator_id = ? AND status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
        )
        .bind(oid)
        .fetch_one(&state.db)
        .await?;
        if busy > 0 {
            return Err(AppError::Conflict(format!("A kiválasztott kollega (#{oid}) már munkában van!")));
        }
        if olm_mode == OlmMode::StrictAutoKickout && get_active_attendance(state, oid).await?.is_none() {
            return Err(AppError::Forbidden(format!("A kollega (#{oid}) még nincs belépve az OLM-be!")));
        }
        sqlx::query(
            "INSERT INTO active_jobs (operation_id, operator_id, workstation_code, started_at, paused_seconds, status)
             VALUES (?, ?, ?, ?, 0, 'RUNNING')",
        )
        .bind(operation_id)
        .bind(oid)
        .bind(&ws_code)
        .bind(&now)
        .execute(&state.db)
        .await?;
        added += 1;
    }

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "MES_ATTACH_CREW",
        "operations",
        &operation_id.to_string(),
        None,
        Some(format!(r#"{{"added":{added}}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "CREW_ATTACHED".into(),
    });
    Ok(added)
}

pub async fn detach_operator_from_job(
    state: &AppState,
    req: DetachOperatorRequest,
    actor_id: i64,
    actor_code: &str,
    can_override: bool,
    source_ip: &str,
) -> AppResult<ReportProductionResponse> {
    if req.good_qty < 0.0 || req.scrap_qty < 0.0 {
        return Err(AppError::BadRequest("Az elkészült vagy selejt mennyiség nem lehet negatív.".into()));
    }

    let now = Utc::now();
    let job_row = sqlx::query(
        "SELECT aj.id, aj.operation_id, aj.operator_id, aj.workstation_code, aj.started_at, aj.paused_seconds,
                o.open_qty, o.op_number, o.op_name, o.std_time_sec_per_unit, w.item_code, opr.code as target_op_code
         FROM active_jobs aj
         JOIN operations o ON o.id = aj.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         JOIN operators opr ON opr.id = aj.operator_id
         WHERE aj.id = ? AND aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
    )
    .bind(req.active_job_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("A leválasztandó aktív munka nem található.".into()))?;

    let target_op_id_user: i64 = job_row.get("operator_id");
    let target_op_code: String = job_row.get("target_op_code");
    let op_id: i64 = job_row.get("operation_id");

    // Allow if self, co-worker on same operation, or override permission
    let is_coworker: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM active_jobs WHERE operation_id = ? AND operator_id = ? AND status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
    )
    .bind(op_id)
    .bind(actor_id)
    .fetch_one(&state.db)
    .await?;

    if target_op_id_user != actor_id && is_coworker == 0 && !can_override {
        return Err(AppError::Forbidden("Nincs jogosultságod a kollega leválasztására.".into()));
    }

    let ws_code: String = job_row.get("workstation_code");
    let started_str: String = job_row.get("started_at");
    let mut paused_sec: i64 = job_row.get("paused_seconds");
    let open_qty: f64 = job_row.get("open_qty");
    let started_at = DateTime::parse_from_rfc3339(&started_str)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(now);

    let break_deducted =
        calculate_auto_deducted_break_seconds(state, &ws_code, started_at, now).await?;

    let mut tx = state.db.begin().await?;

    let open_dts = sqlx::query(
        "SELECT id, started_at FROM downtime_logs WHERE active_job_id = ? AND ended_at IS NULL",
    )
    .bind(req.active_job_id)
    .fetch_all(&mut *tx)
    .await?;
    for dt in open_dts {
        let dt_id: i64 = dt.get("id");
        let s_str: String = dt.get("started_at");
        let s_at = DateTime::parse_from_rfc3339(&s_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now);
        let dur = (now - s_at).num_seconds().max(0);
        paused_sec += dur;
        sqlx::query("UPDATE downtime_logs SET ended_at = ?, duration_seconds = ?, auto_closed = 1 WHERE id = ?")
            .bind(now.to_rfc3339()).bind(dur).bind(dt_id).execute(&mut *tx).await?;
    }

    let gross_seconds = (now - started_at).num_seconds().max(0);
    let net_duration = (gross_seconds - paused_sec - break_deducted).max(1);
    let unit_takt = if req.good_qty > 0.0 {
        Some((net_duration as f64 / req.good_qty * 100.0).round() / 100.0)
    } else {
        None
    };

    let new_open = (open_qty - req.good_qty).max(0.0);
    let new_status = if new_open <= 0.0 { "C" } else { "R" };
    sqlx::query(
        "UPDATE operations SET open_qty = ?, completed_qty = completed_qty + ?, scrap_qty = scrap_qty + ?, status = ? WHERE id = ?",
    )
    .bind(new_open)
    .bind(req.good_qty)
    .bind(req.scrap_qty)
    .bind(new_status)
    .bind(op_id)
    .execute(&mut *tx)
    .await?;

    let note_txt = req.notes.unwrap_or_else(|| format!("Kollega leválasztva ({target_op_code})"));
    let rep_res = sqlx::query(
        "INSERT INTO production_reports
         (operation_id, operator_id, workstation_code, good_qty, scrap_qty, scrap_reason_code,
          gross_seconds, break_deducted_seconds, downtime_deducted_seconds, setup_deducted_seconds,
          net_duration_seconds, unit_takt_seconds, report_type, notes, reported_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, 0, ?, ?, 'DETACH_PARTIAL', ?, ?)",
    )
    .bind(op_id)
    .bind(target_op_id_user)
    .bind(&ws_code)
    .bind(req.good_qty)
    .bind(req.scrap_qty)
    .bind(&req.scrap_reason_code)
    .bind(gross_seconds)
    .bind(break_deducted)
    .bind(net_duration)
    .bind(unit_takt)
    .bind(note_txt)
    .bind(now.to_rfc3339())
    .execute(&mut *tx)
    .await?;
    let report_id = rep_res.last_insert_rowid();

    sqlx::query("UPDATE active_jobs SET status = 'DETACHED_REPORTED', ended_at = ? WHERE id = ?")
        .bind(now.to_rfc3339())
        .bind(req.active_job_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "MES_DETACH_OPERATOR",
        "active_jobs",
        &req.active_job_id.to_string(),
        None,
        Some(format!(r#"{{"detached":"{target_op_code}","good":{},"scrap":{}}}"#, req.good_qty, req.scrap_qty)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "CREW_DETACHED".into(),
    });

    Ok(ReportProductionResponse {
        report_id,
        net_duration_seconds: net_duration,
        break_deducted_seconds: break_deducted,
        downtime_deducted_seconds: 0,
        setup_deducted_seconds: 0,
        unit_takt_seconds: unit_takt,
        new_open_qty: new_open,
        generated_takt_proposal: None,
    })
}

pub async fn remove_active_job(
    state: &AppState,
    active_job_id: i64,
    actor_id: i64,
    actor_code: &str,
    can_override: bool,
    source_ip: &str,
) -> AppResult<()> {
    let row = sqlx::query("SELECT operator_id, workstation_code, status FROM active_jobs WHERE id = ?")
        .bind(active_job_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Aktív munka nem található".into()))?;

    let owner_id: i64 = row.get("operator_id");
    let ws_code: String = row.get("workstation_code");
    if owner_id != actor_id && !can_override {
        return Err(AppError::Forbidden("Más dolgozó munkáját nem törölheted.".into()));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE active_jobs SET status = 'CANCELLED', ended_at = ? WHERE id = ?")
        .bind(&now)
        .bind(active_job_id)
        .execute(&state.db)
        .await?;

    sqlx::query("UPDATE downtime_logs SET ended_at = ?, auto_closed = 1 WHERE active_job_id = ? AND ended_at IS NULL")
        .bind(&now)
        .bind(active_job_id)
        .execute(&state.db)
        .await?;

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "MES_REMOVE_JOB",
        "active_jobs",
        &active_job_id.to_string(),
        None,
        None,
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "JOB_REMOVED".into(),
    });
    Ok(())
}

pub async fn start_setup(
    state: &AppState,
    active_job_id: i64,
    operator_id: i64,
    operator_code: &str,
    notes: Option<&str>,
    source_ip: &str,
) -> AppResult<i64> {
    let job = sqlx::query(
        "SELECT aj.operation_id, aj.operator_id, aj.workstation_code, aj.status, o.planned_setup_sec
         FROM active_jobs aj
         JOIN operations o ON o.id = aj.operation_id
         WHERE aj.id = ?",
    )
    .bind(active_job_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Aktív munka nem található".into()))?;

    if job.get::<i64, _>("operator_id") != operator_id {
        return Err(AppError::Forbidden("Nem a te aktív munkád".into()));
    }
    let status: String = job.get("status");
    if status == "SETUP" {
        return Err(AppError::Conflict("Az átszerelés már folyamatban van.".into()));
    }
    let op_id: i64 = job.get("operation_id");
    let ws_code: String = job.get("workstation_code");
    let planned_sec: f64 = job.get("planned_setup_sec");
    let now = Utc::now();

    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE active_jobs SET status = 'SETUP' WHERE id = ?")
        .bind(active_job_id)
        .execute(&mut *tx)
        .await?;

    let res = sqlx::query(
        "INSERT INTO setup_logs (operation_id, operator_id, workstation_code, planned_sec, started_at, notes)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(op_id)
    .bind(operator_id)
    .bind(&ws_code)
    .bind(planned_sec)
    .bind(now.to_rfc3339())
    .bind(notes)
    .execute(&mut *tx)
    .await?;

    let setup_id = res.last_insert_rowid();
    tx.commit().await?;

    record_audit(
        state,
        Some(operator_id),
        Some(operator_code),
        source_ip,
        "SMED_SETUP_START",
        "setup_logs",
        &setup_id.to_string(),
        None,
        Some(format!(r#"{{"active_job_id":{active_job_id}}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "SETUP_STARTED".into(),
    });
    Ok(setup_id)
}

pub async fn finish_setup(
    state: &AppState,
    active_job_id: i64,
    operator_id: i64,
    operator_code: &str,
    source_ip: &str,
) -> AppResult<i64> {
    let job = sqlx::query("SELECT operation_id, operator_id, workstation_code, paused_seconds FROM active_jobs WHERE id = ?")
        .bind(active_job_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Aktív munka nem található".into()))?;

    if job.get::<i64, _>("operator_id") != operator_id {
        return Err(AppError::Forbidden("Nem a te aktív munkád".into()));
    }
    let op_id: i64 = job.get("operation_id");
    let ws_code: String = job.get("workstation_code");
    let paused_sec: i64 = job.get("paused_seconds");

    let setup = sqlx::query(
        "SELECT id, started_at, planned_sec FROM setup_logs
         WHERE operation_id = ? AND operator_id = ? AND ended_at IS NULL
         ORDER BY id DESC LIMIT 1",
    )
    .bind(op_id)
    .bind(operator_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::BadRequest("Nincs folyamatban lévő gépátszerelés.".into()))?;

    let setup_id: i64 = setup.get("id");
    let started_str: String = setup.get("started_at");
    let started_at = DateTime::parse_from_rfc3339(&started_str)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let now = Utc::now();
    let actual_sec = (now - started_at).num_seconds().max(0);

    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE setup_logs SET ended_at = ?, actual_sec = ? WHERE id = ?")
        .bind(now.to_rfc3339())
        .bind(actual_sec)
        .bind(setup_id)
        .execute(&mut *tx)
        .await?;

    // Separate SMED time from production piece timer by adding setup duration to paused_seconds
    sqlx::query("UPDATE active_jobs SET status = 'RUNNING', paused_seconds = ? WHERE id = ?")
        .bind(paused_sec + actual_sec)
        .bind(active_job_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    // Check if SMED takt learning detects persistent setup deviation
    maybe_create_smed_proposal(state, op_id).await.ok();

    record_audit(
        state,
        Some(operator_id),
        Some(operator_code),
        source_ip,
        "SMED_SETUP_FINISH",
        "setup_logs",
        &setup_id.to_string(),
        None,
        Some(format!(r#"{{"actual_sec":{actual_sec}}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "SETUP_FINISHED".into(),
    });
    Ok(actual_sec)
}

pub async fn start_downtime(
    state: &AppState,
    operator_id: i64,
    operator_code: &str,
    req: StartDowntimeRequest,
    source_ip: &str,
) -> AppResult<i64> {
    let reason_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM downtime_reasons WHERE code = ? AND active = 1")
            .bind(&req.reason_code)
            .fetch_one(&state.db)
            .await?;
    if reason_exists == 0 {
        return Err(AppError::BadRequest("Érvénytelen vagy inaktív állásidő ok-kód".into()));
    }

    let now = Utc::now();
    let mut op_id: Option<i64> = None;

    let mut tx = state.db.begin().await?;
    if let Some(aj_id) = req.active_job_id {
        let job = sqlx::query("SELECT operation_id, operator_id FROM active_jobs WHERE id = ?")
            .bind(aj_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("Aktív munka nem található".into()))?;
        if job.get::<i64, _>("operator_id") != operator_id {
            return Err(AppError::Forbidden("Más dolgozó munkájára nem indíthatsz állásidőt.".into()));
        }
        op_id = Some(job.get("operation_id"));
        sqlx::query("UPDATE active_jobs SET status = 'DOWNTIME' WHERE id = ?")
            .bind(aj_id)
            .execute(&mut *tx)
            .await?;
    }

    let res = sqlx::query(
        "INSERT INTO downtime_logs (operator_id, workstation_code, operation_id, active_job_id, reason_code, started_at, notes)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(operator_id)
    .bind(&req.workstation_code)
    .bind(op_id)
    .bind(req.active_job_id)
    .bind(&req.reason_code)
    .bind(now.to_rfc3339())
    .bind(&req.notes)
    .execute(&mut *tx)
    .await?;

    let dt_id = res.last_insert_rowid();
    tx.commit().await?;

    record_audit(
        state,
        Some(operator_id),
        Some(operator_code),
        source_ip,
        "DOWNTIME_START",
        "downtime_logs",
        &dt_id.to_string(),
        None,
        Some(format!(r#"{{"reason":"{}","ws":"{}"}}"#, req.reason_code, req.workstation_code)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: req.workstation_code,
        action: "DOWNTIME_STARTED".into(),
    });
    Ok(dt_id)
}

pub async fn stop_downtime(
    state: &AppState,
    downtime_id: Option<i64>,
    active_job_id: Option<i64>,
    operator_id: i64,
    operator_code: &str,
    source_ip: &str,
) -> AppResult<i64> {
    let row = if let Some(dt_id) = downtime_id {
        sqlx::query("SELECT id, operator_id, workstation_code, active_job_id, started_at FROM downtime_logs WHERE id = ? AND ended_at IS NULL")
            .bind(dt_id)
            .fetch_optional(&state.db)
            .await?
    } else if let Some(aj_id) = active_job_id {
        sqlx::query("SELECT id, operator_id, workstation_code, active_job_id, started_at FROM downtime_logs WHERE active_job_id = ? AND ended_at IS NULL ORDER BY id DESC LIMIT 1")
            .bind(aj_id)
            .fetch_optional(&state.db)
            .await?
    } else {
        sqlx::query("SELECT id, operator_id, workstation_code, active_job_id, started_at FROM downtime_logs WHERE operator_id = ? AND ended_at IS NULL ORDER BY id DESC LIMIT 1")
            .bind(operator_id)
            .fetch_optional(&state.db)
            .await?
    };

    let row = row.ok_or_else(|| AppError::NotFound("Nincs lezárandó nyitott állásidő.".into()))?;
    let dt_id: i64 = row.get("id");
    let owner_id: i64 = row.get("operator_id");
    let ws_code: String = row.get("workstation_code");
    let aj_opt: Option<i64> = row.get("active_job_id");
    let started_str: String = row.get("started_at");
    if owner_id != operator_id {
        return Err(AppError::Forbidden("Más dolgozó állásidejét nem zárhatod le.".into()));
    }

    let started_at = DateTime::parse_from_rfc3339(&started_str)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let now = Utc::now();
    let dur = (now - started_at).num_seconds().max(0);

    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE downtime_logs SET ended_at = ?, duration_seconds = ? WHERE id = ?")
        .bind(now.to_rfc3339())
        .bind(dur)
        .bind(dt_id)
        .execute(&mut *tx)
        .await?;

    if let Some(aj_id) = aj_opt {
        sqlx::query(
            "UPDATE active_jobs SET status = 'RUNNING', paused_seconds = paused_seconds + ? WHERE id = ?",
        )
        .bind(dur)
        .bind(aj_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    record_audit(
        state,
        Some(operator_id),
        Some(operator_code),
        source_ip,
        "DOWNTIME_STOP",
        "downtime_logs",
        &dt_id.to_string(),
        None,
        Some(format!(r#"{{"duration_seconds":{dur}}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "DOWNTIME_STOPPED".into(),
    });
    Ok(dur)
}

pub async fn get_operation_bom(
    state: &AppState,
    operation_id: i64,
) -> AppResult<Vec<BomRequirementDto>> {
    let op_row = sqlx::query("SELECT gyr_id, op_number FROM operations WHERE id = ?")
        .bind(operation_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Művelet nem található".into()))?;
    let gyr_id: String = op_row.get("gyr_id");
    let op_num: i32 = op_row.get("op_number");

    let comps = sqlx::query(
        "SELECT b.component_item_code, i.name as comp_name, i.unit, b.qty_per_unit, i.allow_negative_stock
         FROM bom_components b
         JOIN items i ON i.code = b.component_item_code
         WHERE b.gyr_id = ? AND b.op_number = ?",
    )
    .bind(&gyr_id)
    .bind(op_num)
    .fetch_all(&state.db)
    .await?;

    let mut out = Vec::with_capacity(comps.len());
    for c in comps {
        let comp_code: String = c.get("component_item_code");
        let allow_neg: bool = c.get::<i64, _>("allow_negative_stock") == 1;
        let lots = if allow_neg {
            sqlx::query(
                "SELECT id, item_code, warehouse_code, lot_ref, free_qty
                 FROM inventory_lots
                 WHERE item_code = ?
                 ORDER BY free_qty DESC, warehouse_code ASC, lot_ref ASC",
            )
            .bind(&comp_code)
            .fetch_all(&state.db)
            .await?
        } else {
            sqlx::query(
                "SELECT id, item_code, warehouse_code, lot_ref, free_qty
                 FROM inventory_lots
                 WHERE item_code = ? AND free_qty > 0
                 ORDER BY warehouse_code ASC, lot_ref ASC",
            )
            .bind(&comp_code)
            .fetch_all(&state.db)
            .await?
        };

        let available_lots: Vec<InventoryLotDto> = lots
            .into_iter()
            .map(|l| InventoryLotDto {
                id: l.get("id"),
                item_code: l.get("item_code"),
                item_name: Some(c.get("comp_name")),
                warehouse_code: l.get("warehouse_code"),
                lot_ref: l.get("lot_ref"),
                free_qty: l.get("free_qty"),
            })
            .collect();

        let total_free_stock: f64 = sqlx::query_scalar(
            "SELECT CAST(COALESCE(SUM(free_qty), 0.0) AS REAL) FROM inventory_lots WHERE item_code = ?",
        )
        .bind(&comp_code)
        .fetch_one(&state.db)
        .await?;

        out.push(BomRequirementDto {
            component_item_code: comp_code,
            component_item_name: c.get("comp_name"),
            unit: c.get("unit"),
            qty_per_unit: c.get("qty_per_unit"),
            allow_negative_stock: allow_neg,
            total_free_stock,
            available_lots,
        });
    }
    Ok(out)
}

/// Computes overlap seconds between `[start_utc, end_utc]` and configured `auto_deduct=1` breaks.
pub async fn calculate_auto_deducted_break_seconds(
    state: &AppState,
    workstation_code: &str,
    start_utc: DateTime<Utc>,
    end_utc: DateTime<Utc>,
) -> AppResult<i64> {
    if end_utc <= start_utc {
        return Ok(0);
    }

    let hall_code: Option<String> =
        sqlx::query_scalar("SELECT hall_code FROM workstations WHERE code = ?")
            .bind(workstation_code)
            .fetch_optional(&state.db)
            .await?
            .flatten();

    let break_rows = sqlx::query(
        "SELECT start_hhmm, end_hhmm FROM breaks
         WHERE active = 1 AND auto_deduct = 1 AND (hall_code IS NULL OR hall_code = ?)",
    )
    .bind(hall_code.as_deref().unwrap_or(""))
    .fetch_all(&state.db)
    .await?;

    let local_start = start_utc.with_timezone(&Local);
    let local_end = end_utc.with_timezone(&Local);
    let mut total_overlap = 0i64;

    let mut day = local_start.date_naive();
    let end_day = local_end.date_naive();

    while day <= end_day {
        for br in &break_rows {
            let s_str: String = br.get("start_hhmm");
            let e_str: String = br.get("end_hhmm");
            if let (Ok(st), Ok(et)) = (
                NaiveTime::parse_from_str(&s_str, "%H:%M"),
                NaiveTime::parse_from_str(&e_str, "%H:%M"),
            ) {
                let br_start_naive = day.and_time(st);
                let br_end_naive = if et <= st {
                    (day + chrono::Duration::days(1)).and_time(et)
                } else {
                    day.and_time(et)
                };

                if let (Some(bs), Some(be)) = (
                    Local.from_local_datetime(&br_start_naive).single(),
                    Local.from_local_datetime(&br_end_naive).single(),
                ) {
                    let overlap_start = local_start.max(bs);
                    let overlap_end = local_end.min(be);
                    if overlap_end > overlap_start {
                        total_overlap += (overlap_end - overlap_start).num_seconds();
                    }
                }
            }
        }
        day += chrono::Duration::days(1);
    }

    Ok(total_overlap.max(0))
}

pub async fn report_production(
    state: &AppState,
    operator_id: i64,
    operator_code: &str,
    req: ReportProductionRequest,
    source_ip: &str,
) -> AppResult<ReportProductionResponse> {
    if req.good_qty < 0.0 || req.scrap_qty < 0.0 || (req.good_qty + req.scrap_qty) <= 0.0 {
        return Err(AppError::BadRequest(
            "Az elkészült vagy selejt mennyiségnek pozitívnak kell lennie.".into(),
        ));
    }

    let now = Utc::now();
    let job_row = sqlx::query(
        "SELECT aj.id, aj.operation_id, aj.operator_id, aj.workstation_code, aj.started_at, aj.paused_seconds,
                o.gyr_id, o.op_number, o.op_name, o.is_key_op, o.open_qty, o.completed_qty, o.scrap_qty, o.std_time_sec_per_unit,
                w.item_code
         FROM active_jobs aj
         JOIN operations o ON o.id = aj.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         WHERE aj.id = ? AND aj.status IN ('RUNNING', 'DOWNTIME', 'SETUP')",
    )
    .bind(req.active_job_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Aktív munka nem található vagy már lezárva.".into()))?;

    if job_row.get::<i64, _>("operator_id") != operator_id {
        return Err(AppError::Forbidden("Más dolgozó munkáját nem jelentheted le.".into()));
    }
    if req.good_qty > 0.0 {
        let op_id_hold: i64 = job_row.get("operation_id");
        if let Some(hold_reason) = crate::services::quality_service::active_hold_reason_for_operation(state, op_id_hold).await? {
            return Err(AppError::Forbidden(format!(
                "⛔ MEO MINŐSÉGI ZÁROLÁS AKTÍV: {hold_reason}. Jó darab nem jelenthető le a MEO feloldásáig (selejt rögzíthető)!"
            )));
        }
    }

    // Optional strict MEO FAI enforcement for key operations
    let is_key_op = job_row.get::<i64, _>("is_key_op") == 1;
    if is_key_op && req.good_qty > 0.0 {
        let enforce_fai = sqlx::query_scalar::<_, String>(
            "SELECT value FROM system_settings WHERE key = 'fai_enforce_key_ops'",
        )
        .fetch_optional(&state.db)
        .await?
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
        if enforce_fai {
            let op_id_check: i64 = job_row.get("operation_id");
            let passed_cnt: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM fai_records WHERE operation_id = ? AND passed = 1",
            )
            .bind(op_id_check)
            .fetch_one(&state.db)
            .await?;
            if passed_cnt == 0 {
                return Err(AppError::Conflict(
                    "Kulcsművelet! MEO Első Darab jóváhagyás (FAI) kötelező a lejelentés előtt.".into(),
                ));
            }
        }
    }

    let ws_for_tools: String = job_row.get("workstation_code");
    let cycles_inc = (req.good_qty + req.scrap_qty).round() as i64;
    if cycles_inc > 0 {
        let _ = sqlx::query(
            "UPDATE tooling_items SET current_cycles = current_cycles + ? WHERE workstation_code = ? AND active = 1",
        )
        .bind(cycles_inc)
        .bind(&ws_for_tools)
        .execute(&state.db)
        .await;
    }

    let op_id: i64 = job_row.get("operation_id");
    let ws_code: String = job_row.get("workstation_code");
    let started_str: String = job_row.get("started_at");
    let mut paused_sec: i64 = job_row.get("paused_seconds");
    let open_qty: f64 = job_row.get("open_qty");
    let gyr_id_str: String = job_row.get("gyr_id");
    let gyr_number_str: String = sqlx::query_scalar("SELECT gyr_number FROM work_orders WHERE gyr_id = ?")
        .bind(&gyr_id_str)
        .fetch_optional(&state.db)
        .await?
        .unwrap_or_else(|| gyr_id_str.clone());
    let item_code: String = job_row.get("item_code");
    let op_number: i32 = job_row.get("op_number");
    let op_name: String = job_row.get("op_name");
    let std_time: f64 = job_row.get("std_time_sec_per_unit");

    let started_at = DateTime::parse_from_rfc3339(&started_str)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(now);

    // Compute auto-deducted breaks before starting transaction
    let break_deducted =
        calculate_auto_deducted_break_seconds(state, &ws_code, started_at, now).await?;

    let mut tx = state.db.begin().await?;

    // Close any open downtime bound to this job
    let open_dts = sqlx::query(
        "SELECT id, started_at FROM downtime_logs WHERE active_job_id = ? AND ended_at IS NULL",
    )
    .bind(req.active_job_id)
    .fetch_all(&mut *tx)
    .await?;
    for dt in open_dts {
        let dt_id: i64 = dt.get("id");
        let s_str: String = dt.get("started_at");
        let s_at = DateTime::parse_from_rfc3339(&s_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now);
        let dur = (now - s_at).num_seconds().max(0);
        paused_sec += dur;
        sqlx::query("UPDATE downtime_logs SET ended_at = ?, duration_seconds = ?, auto_closed = 1 WHERE id = ?")
            .bind(now.to_rfc3339())
            .bind(dur)
            .bind(dt_id)
            .execute(&mut *tx)
            .await?;
    }

    // Close any open SMED setup bound to this operation & operator
    let open_setups = sqlx::query(
        "SELECT id, started_at FROM setup_logs WHERE operation_id = ? AND operator_id = ? AND ended_at IS NULL",
    )
    .bind(op_id)
    .bind(operator_id)
    .fetch_all(&mut *tx)
    .await?;
    for st in open_setups {
        let st_id: i64 = st.get("id");
        let s_str: String = st.get("started_at");
        let s_at = DateTime::parse_from_rfc3339(&s_str)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now);
        let dur = (now - s_at).num_seconds().max(0);
        paused_sec += dur;
        sqlx::query("UPDATE setup_logs SET ended_at = ?, actual_sec = ? WHERE id = ?")
            .bind(now.to_rfc3339())
            .bind(dur)
            .bind(st_id)
            .execute(&mut *tx)
            .await?;
    }

    // Sum downtime & setup deducted for reporting transparency
    let dt_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(duration_seconds), 0) FROM downtime_logs WHERE active_job_id = ?",
    )
    .bind(req.active_job_id)
    .fetch_one(&mut *tx)
    .await?;

    let setup_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(actual_sec), 0) FROM setup_logs
         WHERE operation_id = ? AND operator_id = ? AND started_at >= ?",
    )
    .bind(op_id)
    .bind(operator_id)
    .bind(&started_str)
    .fetch_one(&mut *tx)
    .await?;

    let gross_seconds = (now - started_at).num_seconds().max(0);
    let net_duration = (gross_seconds - paused_sec - break_deducted).max(1);
    let unit_takt = if req.good_qty > 0.0 {
        Some((net_duration as f64 / req.good_qty * 100.0).round() / 100.0)
    } else {
        None
    };

    // Consume BOM LOTs (respecting per-item allow_negative_stock)
    for cons in &req.consumptions {
        let total_cons = cons.qty + cons.scrap_qty;
        if total_cons <= 0.0 {
            continue;
        }
        let lot_row = sqlx::query(
            "SELECT l.item_code, l.warehouse_code, l.lot_ref, l.free_qty, i.allow_negative_stock
             FROM inventory_lots l
             JOIN items i ON i.code = l.item_code
             WHERE l.id = ?",
        )
        .bind(cons.lot_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("LOT #{} nem található", cons.lot_id)))?;
        let free: f64 = lot_row.get("free_qty");
        let allow_neg: bool = lot_row.get::<i64, _>("allow_negative_stock") == 1;
        if free < total_cons && !allow_neg {
            return Err(AppError::Conflict(format!(
                "A(z) {} tétel raktárkészlete nem mehet negatívba (LOT {} elérhető: {free}, kért: {total_cons})! Kérd az Admin/Műszakvezető engedélyét vagy raktárbevételezést.",
                lot_row.get::<String, _>("item_code"),
                lot_row.get::<String, _>("lot_ref")
            )));
        }
        sqlx::query("UPDATE inventory_lots SET free_qty = free_qty - ? WHERE id = ?")
            .bind(total_cons)
            .bind(cons.lot_id)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            "INSERT INTO inventory_movements (item_code, from_warehouse, to_warehouse, lot_ref, qty, movement_type, reference_id, actor_code, created_at)
             VALUES (?, ?, NULL, ?, ?, 'BOM_BACKFLUSH', ?, ?, ?)",
        )
        .bind(lot_row.get::<String, _>("item_code"))
        .bind(lot_row.get::<String, _>("warehouse_code"))
        .bind(lot_row.get::<String, _>("lot_ref"))
        .bind(-total_cons)
        .bind(format!("OP:{op_id}"))
        .bind(operator_code)
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
    }

    // Optional production receipt into target warehouse (feeds downstream BOM components)
    if let Some(target_wh) = req.receive_to_warehouse.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if req.good_qty > 0.0 {
            sqlx::query(
                "INSERT INTO inventory_lots (item_code, warehouse_code, lot_ref, free_qty)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT(item_code, warehouse_code, lot_ref) DO UPDATE SET free_qty = free_qty + excluded.free_qty",
            )
            .bind(&item_code)
            .bind(target_wh)
            .bind(&gyr_number_str)
            .bind(req.good_qty)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                "INSERT INTO inventory_movements (item_code, from_warehouse, to_warehouse, lot_ref, qty, movement_type, reference_id, actor_code, created_at)
                 VALUES (?, NULL, ?, ?, ?, 'PRODUCTION_RECEIPT', ?, ?, ?)",
            )
            .bind(&item_code)
            .bind(target_wh)
            .bind(&gyr_number_str)
            .bind(req.good_qty)
            .bind(format!("OP:{op_id}"))
            .bind(operator_code)
            .bind(now.to_rfc3339())
            .execute(&mut *tx)
            .await?;
        }
    }

    // Update Operation quantities
    let new_open = (open_qty - req.good_qty).max(0.0);
    let new_status = if new_open <= 0.0 { "C" } else { "R" };
    sqlx::query(
        "UPDATE operations
         SET open_qty = ?, completed_qty = completed_qty + ?, scrap_qty = scrap_qty + ?, status = ?
         WHERE id = ?",
    )
    .bind(new_open)
    .bind(req.good_qty)
    .bind(req.scrap_qty)
    .bind(new_status)
    .bind(op_id)
    .execute(&mut *tx)
    .await?;

    // Insert Production Report
    let rep_res = sqlx::query(
        "INSERT INTO production_reports
         (operation_id, operator_id, workstation_code, good_qty, scrap_qty, scrap_reason_code,
          gross_seconds, break_deducted_seconds, downtime_deducted_seconds, setup_deducted_seconds,
          net_duration_seconds, unit_takt_seconds, report_type, notes, reported_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'NORMAL', ?, ?)",
    )
    .bind(op_id)
    .bind(operator_id)
    .bind(&ws_code)
    .bind(req.good_qty)
    .bind(req.scrap_qty)
    .bind(&req.scrap_reason_code)
    .bind(gross_seconds)
    .bind(break_deducted)
    .bind(dt_sum)
    .bind(setup_sum)
    .bind(net_duration)
    .bind(unit_takt)
    .bind(&req.notes)
    .bind(now.to_rfc3339())
    .execute(&mut *tx)
    .await?;
    let report_id = rep_res.last_insert_rowid();

    // Close or reset active_job timer for continued partial production
    if req.close_job || new_open <= 0.0 {
        sqlx::query("UPDATE active_jobs SET status = 'REPORTED', ended_at = ? WHERE id = ?")
            .bind(now.to_rfc3339())
            .bind(req.active_job_id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(
            "UPDATE active_jobs SET started_at = ?, paused_seconds = 0, status = 'RUNNING' WHERE id = ?",
        )
        .bind(now.to_rfc3339())
        .bind(req.active_job_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    if req.close_job || new_open <= 0.0 {
        let today_str = chrono::Local::now().format("%Y-%m-%d").to_string();
        let _ = sqlx::query(
            "UPDATE daily_operator_tasks SET status = 'DONE', updated_at = ?
             WHERE work_date = ? AND operator_id = ? AND operation_id = ? AND status IN ('PENDING', 'IN_PROGRESS')",
        )
        .bind(now.to_rfc3339())
        .bind(&today_str)
        .bind(operator_id)
        .bind(op_id)
        .execute(&state.db)
        .await;
    }

    record_audit(
        state,
        Some(operator_id),
        Some(operator_code),
        source_ip,
        "MES_REPORT",
        "production_reports",
        &report_id.to_string(),
        None,
        Some(format!(
            r#"{{"op_id":{op_id},"good":{},"scrap":{},"net_sec":{net_duration}}}"#,
            req.good_qty, req.scrap_qty
        )),
    )
    .await?;

    // Trigger Self-Learning Takt-Time evaluation
    let generated_takt_proposal =
        maybe_create_unit_takt_proposal(state, &item_code, op_number, &op_name, std_time).await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "JOB_REPORTED".into(),
    });

    Ok(ReportProductionResponse {
        report_id,
        net_duration_seconds: net_duration,
        break_deducted_seconds: break_deducted,
        downtime_deducted_seconds: dt_sum,
        setup_deducted_seconds: setup_sum,
        unit_takt_seconds: unit_takt,
        new_open_qty: new_open,
        generated_takt_proposal,
    })
}

async fn maybe_create_unit_takt_proposal(
    state: &AppState,
    item_code: &str,
    op_number: i32,
    op_name: &str,
    configured_sec: f64,
) -> AppResult<Option<TaktProposalDto>> {
    let min_samples: usize = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'takt_min_samples'",
    )
    .fetch_optional(&state.db)
    .await?
    .and_then(|v| v.parse().ok())
    .unwrap_or(state.config.takt_learning.min_samples);

    let threshold_pct: f64 = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'takt_threshold_percent'",
    )
    .fetch_optional(&state.db)
    .await?
    .and_then(|v| v.parse().ok())
    .unwrap_or(state.config.takt_learning.deviation_threshold_percent);

    let key = format!("{item_code}:{op_number}");

    // Avoid duplicate PENDING_APPROVAL for same key
    let pending_exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM takt_proposals
         WHERE operation_template_key = ? AND proposal_kind = 'UNIT_TAKT' AND status = 'PENDING_APPROVAL'",
    )
    .bind(&key)
    .fetch_one(&state.db)
    .await?;
    if pending_exists > 0 {
        return Ok(None);
    }

    let sample_rows = sqlx::query(
        "SELECT pr.unit_takt_seconds
         FROM production_reports pr
         JOIN operations o ON o.id = pr.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         WHERE w.item_code = ? AND o.op_number = ? AND pr.report_type = 'NORMAL' AND pr.unit_takt_seconds IS NOT NULL
         ORDER BY pr.id DESC LIMIT 50",
    )
    .bind(item_code)
    .bind(op_number)
    .fetch_all(&state.db)
    .await?;

    let samples: Vec<f64> = sample_rows
        .into_iter()
        .filter_map(|r| r.get::<Option<f64>, _>("unit_takt_seconds"))
        .collect();

    if let Some(prop) = evaluate_takt_learning(
        key.clone(),
        "UNIT_TAKT",
        configured_sec,
        samples,
        min_samples,
        threshold_pct,
    ) {
        let now = Utc::now();
        let res = sqlx::query(
            "INSERT INTO takt_proposals
             (operation_template_key, item_code, op_number, op_name, proposal_kind, configured_sec, learned_sec, deviation_percent, sample_count, status, created_at)
             VALUES (?, ?, ?, ?, 'UNIT_TAKT', ?, ?, ?, ?, 'PENDING_APPROVAL', ?)",
        )
        .bind(&key)
        .bind(item_code)
        .bind(op_number)
        .bind(op_name)
        .bind(prop.configured_sec_per_unit)
        .bind(prop.learned_sec_per_unit)
        .bind(prop.deviation_percent)
        .bind(prop.sample_count as i64)
        .bind(now.to_rfc3339())
        .execute(&state.db)
        .await?;

        let pid = res.last_insert_rowid();
        state.ws_hub.broadcast(WsEvent::TaktProposalCreated {
            proposal_id: pid,
            key: key.clone(),
            deviation_pct: prop.deviation_percent,
        });

        return Ok(Some(TaktProposalDto {
            id: pid,
            operation_template_key: key,
            item_code: item_code.to_string(),
            op_number,
            op_name: op_name.to_string(),
            proposal_kind: "UNIT_TAKT".to_string(),
            configured_sec: prop.configured_sec_per_unit,
            learned_sec: prop.learned_sec_per_unit,
            deviation_percent: prop.deviation_percent,
            sample_count: prop.sample_count as i64,
            status: "PENDING_APPROVAL".to_string(),
            decided_by: None,
            decision_note: None,
            created_at: now,
            decided_at: None,
        }));
    }

    Ok(None)
}

async fn maybe_create_smed_proposal(state: &AppState, operation_id: i64) -> AppResult<()> {
    let op = sqlx::query(
        "SELECT o.op_number, o.op_name, o.planned_setup_sec, w.item_code
         FROM operations o JOIN work_orders w ON w.gyr_id = o.gyr_id WHERE o.id = ?",
    )
    .bind(operation_id)
    .fetch_optional(&state.db)
    .await?;
    let Some(op) = op else { return Ok(()) };

    let planned: f64 = op.get("planned_setup_sec");
    if planned <= 0.0 {
        return Ok(());
    }
    let item_code: String = op.get("item_code");
    let op_number: i32 = op.get("op_number");
    let op_name: String = op.get("op_name");
    let key = format!("{item_code}:{op_number}");

    let pending_exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM takt_proposals
         WHERE operation_template_key = ? AND proposal_kind = 'SMED_SETUP' AND status = 'PENDING_APPROVAL'",
    )
    .bind(&key)
    .fetch_one(&state.db)
    .await?;
    if pending_exists > 0 {
        return Ok(());
    }

    let rows = sqlx::query(
        "SELECT sl.actual_sec FROM setup_logs sl
         JOIN operations o ON o.id = sl.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         WHERE w.item_code = ? AND o.op_number = ? AND sl.ended_at IS NOT NULL
         ORDER BY sl.id DESC LIMIT 30",
    )
    .bind(&item_code)
    .bind(op_number)
    .fetch_all(&state.db)
    .await?;

    let samples: Vec<f64> = rows
        .into_iter()
        .map(|r| r.get::<i64, _>("actual_sec") as f64)
        .collect();

    if let Some(prop) = evaluate_takt_learning(key.clone(), "SMED_SETUP", planned, samples, 5, 15.0) {
        let now = Utc::now().to_rfc3339();
        let res = sqlx::query(
            "INSERT INTO takt_proposals
             (operation_template_key, item_code, op_number, op_name, proposal_kind, configured_sec, learned_sec, deviation_percent, sample_count, status, created_at)
             VALUES (?, ?, ?, ?, 'SMED_SETUP', ?, ?, ?, ?, 'PENDING_APPROVAL', ?)",
        )
        .bind(&key)
        .bind(&item_code)
        .bind(op_number)
        .bind(&op_name)
        .bind(prop.configured_sec_per_unit)
        .bind(prop.learned_sec_per_unit)
        .bind(prop.deviation_percent)
        .bind(prop.sample_count as i64)
        .bind(now)
        .execute(&state.db)
        .await?;
        let pid = res.last_insert_rowid();
        state.ws_hub.broadcast(WsEvent::TaktProposalCreated {
            proposal_id: pid,
            key,
            deviation_pct: prop.deviation_percent,
        });
    }
    Ok(())
}

pub async fn list_setup_logs(state: &AppState) -> AppResult<Vec<SetupLogDto>> {
    let rows = sqlx::query(
        "SELECT sl.id, sl.operation_id, sl.operator_id, opr.code as operator_code, sl.workstation_code,
                w.gyr_number, o.op_name, sl.planned_sec, sl.actual_sec, sl.started_at, sl.ended_at, sl.notes
         FROM setup_logs sl
         JOIN operators opr ON opr.id = sl.operator_id
         JOIN operations o ON o.id = sl.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         ORDER BY sl.id DESC LIMIT 100",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let s_str: String = r.get("started_at");
            let e_str: Option<String> = r.get("ended_at");
            SetupLogDto {
                id: r.get("id"),
                operation_id: r.get("operation_id"),
                operator_id: r.get("operator_id"),
                operator_code: r.get("operator_code"),
                workstation_code: r.get("workstation_code"),
                gyr_number: r.get("gyr_number"),
                op_name: r.get("op_name"),
                planned_sec: r.get("planned_sec"),
                actual_sec: r.get("actual_sec"),
                started_at: DateTime::parse_from_rfc3339(&s_str)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                ended_at: e_str.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                notes: r.get("notes"),
            }
        })
        .collect())
}

// --- MŰVELETI PRIORITÁS & ÜZEMTERHELTSÉG (KAPACITÁSTERV) ---

pub async fn set_operation_priority(
    state: &AppState,
    operation_id: i64,
    priority_rank: i32,
    is_urgent: bool,
    actor_id: i64,
    actor_code: &str,
    source_ip: &str,
) -> AppResult<()> {
    let ws_code: String = sqlx::query_scalar("SELECT workstation_code FROM operations WHERE id = ?")
        .bind(operation_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Művelet nem található".into()))?;

    sqlx::query("UPDATE operations SET priority_rank = ?, is_urgent = ? WHERE id = ?")
        .bind(priority_rank.clamp(1, 999))
        .bind(if is_urgent { 1 } else { 0 })
        .bind(operation_id)
        .execute(&state.db)
        .await?;

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "OP_PRIORITY_SET",
        "operations",
        &operation_id.to_string(),
        None,
        Some(format!(r#"{{"priority_rank":{priority_rank},"is_urgent":{is_urgent}}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: ws_code,
        action: "PRIORITY_UPDATED".into(),
    });
    Ok(())
}

pub async fn workstation_capacity(state: &AppState) -> AppResult<Vec<WorkstationCapacityDto>> {
    let rows = sqlx::query(
        "SELECT ws.code, ws.name, ws.plant_code,
                COUNT(o.id) as open_cnt,
                CAST(COALESCE(SUM(CASE WHEN COALESCE(o.is_urgent, 0) = 1 THEN 1 ELSE 0 END), 0) AS INTEGER) as urgent_cnt,
                CAST(COALESCE(SUM(o.open_qty * o.std_time_sec_per_unit) / 3600.0, 0.0) AS REAL) as work_h,
                CAST(COALESCE(SUM(o.planned_setup_sec) / 3600.0, 0.0) AS REAL) as setup_h
         FROM workstations ws
         LEFT JOIN operations o ON o.workstation_code = ws.code AND o.status != 'C' AND o.open_qty > 0
         WHERE ws.active = 1
         GROUP BY ws.code, ws.name, ws.plant_code
         ORDER BY work_h + setup_h DESC, ws.code ASC",
    )
    .fetch_all(&state.db)
    .await?;

    let weekly_cap = 40.0_f64;
    Ok(rows
        .into_iter()
        .map(|r| {
            let wh: f64 = r.get("work_h");
            let sh: f64 = r.get("setup_h");
            let total = wh + sh;
            WorkstationCapacityDto {
                workstation_code: r.get("code"),
                workstation_name: r.get("name"),
                plant_code: r.get("plant_code"),
                open_ops_count: r.get("open_cnt"),
                urgent_ops_count: r.get("urgent_cnt"),
                open_work_hours: (wh * 100.0).round() / 100.0,
                setup_hours: (sh * 100.0).round() / 100.0,
                total_load_hours: (total * 100.0).round() / 100.0,
                weekly_capacity_hours: weekly_cap,
                utilization_percent: ((total / weekly_cap) * 1000.0).round() / 10.0,
            }
        })
        .collect())
}

// --- DIGITÁLIS MŰSZAKÁTADÁSI NAPLÓ (SHIFT HANDOVER) ---

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct HandoverSummaryJson {
    open_ops: i64,
    partial_ops: i64,
    active_holds: i64,
    open_tickets: i64,
    pending_downtimes: i64,
    good_qty: f64,
    scrap_qty: f64,
    text: String,
}

fn row_to_handover(r: &sqlx::sqlite::SqliteRow) -> ShiftHandoverDto {
    let sj_str: String = r.get("summary_json");
    let sj: HandoverSummaryJson = serde_json::from_str(&sj_str).unwrap_or_default();
    let ho_s: String = r.get("handed_over_at");
    let ac_s: Option<String> = r.get("accepted_at");
    ShiftHandoverDto {
        id: r.get("id"),
        shift_code: r.get("shift_code"),
        plant_code: r.get("plant_code"),
        from_operator_code: r.get("from_operator_code"),
        from_operator_name: r.get("from_operator_name"),
        open_ops_count: sj.open_ops,
        partial_ops_count: sj.partial_ops,
        active_holds_count: sj.active_holds,
        open_tickets_count: sj.open_tickets,
        pending_downtimes_count: sj.pending_downtimes,
        good_qty_last_shift: sj.good_qty,
        scrap_qty_last_shift: sj.scrap_qty,
        summary_text: sj.text,
        notes: r.get("notes"),
        status: r.get("status"),
        handed_over_at: DateTime::parse_from_rfc3339(&ho_s)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now()),
        accepted_by_code: r.get("accepted_by_code"),
        accepted_by_name: r.get("accepted_by_name"),
        accepted_at: ac_s.and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc))),
    }
}

pub async fn list_shift_handovers(state: &AppState) -> AppResult<Vec<ShiftHandoverDto>> {
    let rows = sqlx::query("SELECT * FROM shift_handovers ORDER BY id DESC LIMIT 40")
        .fetch_all(&state.db)
        .await?;
    Ok(rows.iter().map(row_to_handover).collect())
}

pub async fn create_shift_handover(
    state: &AppState,
    actor_id: i64,
    actor_code: &str,
    actor_name: &str,
    source_ip: &str,
    req: CreateShiftHandoverRequest,
) -> AppResult<ShiftHandoverDto> {
    let open_ops: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operations WHERE status != 'C' AND open_qty > 0")
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);
    let partial_ops: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM operations WHERE status != 'C' AND open_qty > 0 AND completed_qty > 0",
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);
    let active_holds: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM quality_holds WHERE status = 'ACTIVE'")
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);
    let open_tickets: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tickets WHERE status != 'CLOSED'")
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);
    let pending_dt: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM downtime_logs WHERE approval_status = 'PENDING'",
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);

    let since = (Utc::now() - chrono::Duration::hours(8)).to_rfc3339();
    let rep_row = sqlx::query(
        "SELECT CAST(COALESCE(SUM(good_qty), 0.0) AS REAL) as gq,
                CAST(COALESCE(SUM(scrap_qty), 0.0) AS REAL) as sq
         FROM production_reports WHERE reported_at >= ?",
    )
    .bind(&since)
    .fetch_one(&state.db)
    .await?;
    let good_qty: f64 = rep_row.get("gq");
    let scrap_qty: f64 = rep_row.get("sq");

    let text = format!(
        "Nyitott műveletek: {open_ops} (ebből félkész/folyamatban: {partial_ops}) | MEO zárolások: {active_holds} | Nyitott hibajegyek: {open_tickets} | Függő állásidő jóváhagyás: {pending_dt} | Elmúlt 8h: {good_qty:.0} jó / {scrap_qty:.0} selejt db"
    );
    let sj = HandoverSummaryJson {
        open_ops,
        partial_ops,
        active_holds,
        open_tickets,
        pending_downtimes: pending_dt,
        good_qty,
        scrap_qty,
        text,
    };
    let sj_json = serde_json::to_string(&sj).unwrap_or_else(|_| "{}".into());
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "INSERT INTO shift_handovers (shift_code, plant_code, from_operator_code, from_operator_name, summary_json, notes, status, handed_over_at)
         VALUES (?, ?, ?, ?, ?, ?, 'PENDING_ACCEPT', ?)",
    )
    .bind(req.shift_code.trim())
    .bind(&req.plant_code)
    .bind(actor_code)
    .bind(actor_name)
    .bind(&sj_json)
    .bind(req.notes.trim())
    .bind(&now)
    .execute(&state.db)
    .await?;
    let id = res.last_insert_rowid();

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "SHIFT_HANDOVER_CREATED",
        "shift_handovers",
        &id.to_string(),
        None,
        Some(sj_json),
    )
    .await?;

    let row = sqlx::query("SELECT * FROM shift_handovers WHERE id = ?")
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    Ok(row_to_handover(&row))
}

pub async fn accept_shift_handover(
    state: &AppState,
    id: i64,
    actor_id: i64,
    actor_code: &str,
    actor_name: &str,
    source_ip: &str,
) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE shift_handovers
         SET status = 'ACCEPTED', accepted_by_code = ?, accepted_by_name = ?, accepted_at = ?
         WHERE id = ? AND status = 'PENDING_ACCEPT'",
    )
    .bind(actor_code)
    .bind(actor_name)
    .bind(&now)
    .bind(id)
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Átadás nem található vagy már elfogadva.".into()));
    }
    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "SHIFT_HANDOVER_ACCEPTED",
        "shift_handovers",
        &id.to_string(),
        None,
        None,
    )
    .await?;
    Ok(())
}
