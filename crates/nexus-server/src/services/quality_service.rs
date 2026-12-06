use crate::audit::record_audit;
use crate::auth::{verify_secret, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use chrono::{DateTime, Local, Utc};
use nexus_core::models::{
    ApproveFaiRequest, CompetencyDto, FaiRecordDto, InventoryLotDto, LotTraceResultDto,
    LotTraceStepDto, ToolingItemDto, UpsertCompetencyRequest,
};
use sqlx::Row;

// --- 1. MEO ELSŐ DARAB JÓVÁHAGYÁS (FAI) ---

pub async fn approve_fai(
    state: &AppState,
    user: &AuthUser,
    req: ApproveFaiRequest,
) -> AppResult<FaiRecordDto> {
    let op_row = sqlx::query(
        "SELECT o.gyr_id, o.workstation_code, w.gyr_number, o.op_name
         FROM operations o
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         WHERE o.id = ?",
    )
    .bind(req.operation_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Ismeretlen művelet a MEO ellenőrzéshez.".into()))?;

    // Resolve inspector: either approver_pin_or_qr (if provided by lead/MEO on operator terminal) or current user
    let (insp_code, insp_name) = if let Some(secret) = req
        .approver_pin_or_qr
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(rest) = secret.strip_prefix("MESQR:") {
            let mut parts = rest.splitn(2, ':');
            let code = parts.next().unwrap_or("");
            let tok = parts.next().unwrap_or("");
            let r = sqlx::query(
                "SELECT code, full_name_enc, role_code FROM operators WHERE code = ? AND qr_token = ? AND active = 1",
            )
            .bind(code)
            .bind(tok)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Érvénytelen MEO jóváhagyó QR kód!".into()))?;
            let role: String = r.get("role_code");
            if role == "OPERATOR" {
                return Err(AppError::Forbidden(
                    "MEO első darab jóváhagyást műszakvezető, admin vagy MEO adhat!".into(),
                ));
            }
            let c: String = r.get("code");
            let n = state
                .vault
                .decrypt(&r.get::<String, _>("full_name_enc"))
                .unwrap_or_else(|_| c.clone());
            (c, n)
        } else {
            let leads = sqlx::query(
                "SELECT code, full_name_enc, pin_hash, password_hash, role_code
                 FROM operators WHERE active = 1 AND role_code IN ('ADMIN', 'SHIFT_LEAD', 'PLANNER')",
            )
            .fetch_all(&state.db)
            .await?;
            let mut found = None;
            for r in leads {
                let ph: String = r.get("password_hash");
                let pinh: Option<String> = r.get("pin_hash");
                if verify_secret(secret, &ph)
                    || pinh.as_deref().map(|h| verify_secret(secret, h)).unwrap_or(false)
                {
                    let c: String = r.get("code");
                    let n = state
                        .vault
                        .decrypt(&r.get::<String, _>("full_name_enc"))
                        .unwrap_or_else(|_| c.clone());
                    found = Some((c, n));
                    break;
                }
            }
            found.ok_or_else(|| {
                AppError::Unauthorized("Érvénytelen műszakvezetői / MEO PIN kód!".into())
            })?
        }
    } else {
        if user.role_code == "OPERATOR" {
            return Err(AppError::Forbidden(
                "Operátor önmagának nem hagyhatja jóvá a MEO első darabot — adj meg műszakvezetői/MEO PIN-t vagy QR kódot!"
                    .into(),
            ));
        }
        (user.code.clone(), user.full_name.clone())
    };

    let gyr_id: String = op_row.get("gyr_id");
    let gyr_number: String = op_row.get("gyr_number");
    let op_name: String = op_row.get("op_name");
    let ws = if req.workstation_code.trim().is_empty() {
        op_row.get::<String, _>("workstation_code")
    } else {
        req.workstation_code.clone()
    };

    let now = Utc::now();
    let res = sqlx::query(
        "INSERT INTO fai_records
         (operation_id, gyr_id, workstation_code, inspector_code, inspector_name, measured_value, tolerance_note, passed, approved_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(req.operation_id)
    .bind(&gyr_id)
    .bind(&ws)
    .bind(&insp_code)
    .bind(&insp_name)
    .bind(&req.measured_value)
    .bind(&req.tolerance_note)
    .bind(if req.passed { 1 } else { 0 })
    .bind(now.to_rfc3339())
    .execute(&state.db)
    .await?;

    let id = res.last_insert_rowid();
    record_audit(
        state,
        Some(user.operator_id),
        Some(&insp_code),
        &user.source_ip,
        "MEO_FAI_RECORDED",
        "fai_records",
        &id.to_string(),
        None,
        Some(format!(r#"{{"operation_id":{},"passed":{}}}"#, req.operation_id, req.passed)),
    )
    .await?;

    Ok(FaiRecordDto {
        id,
        operation_id: req.operation_id,
        gyr_id,
        gyr_number: Some(gyr_number),
        op_name: Some(op_name),
        workstation_code: ws,
        inspector_code: insp_code,
        inspector_name: insp_name,
        measured_value: req.measured_value,
        tolerance_note: req.tolerance_note,
        passed: req.passed,
        approved_at: now,
    })
}

pub async fn list_fai(state: &AppState, operation_id: Option<i64>) -> AppResult<Vec<FaiRecordDto>> {
    let query = if operation_id.is_some() {
        "SELECT f.*, w.gyr_number, o.op_name
         FROM fai_records f
         LEFT JOIN operations o ON o.id = f.operation_id
         LEFT JOIN work_orders w ON w.gyr_id = f.gyr_id
         WHERE f.operation_id = ?
         ORDER BY f.id DESC LIMIT 100"
    } else {
        "SELECT f.*, w.gyr_number, o.op_name
         FROM fai_records f
         LEFT JOIN operations o ON o.id = f.operation_id
         LEFT JOIN work_orders w ON w.gyr_id = f.gyr_id
         ORDER BY f.id DESC LIMIT 150"
    };

    let rows = if let Some(oid) = operation_id {
        sqlx::query(query).bind(oid).fetch_all(&state.db).await?
    } else {
        sqlx::query(query).fetch_all(&state.db).await?
    };

    Ok(rows
        .into_iter()
        .map(|r| {
            let dt_s: String = r.get("approved_at");
            let approved_at = DateTime::parse_from_rfc3339(&dt_s)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            FaiRecordDto {
                id: r.get("id"),
                operation_id: r.get("operation_id"),
                gyr_id: r.get("gyr_id"),
                gyr_number: r.get("gyr_number"),
                op_name: r.get("op_name"),
                workstation_code: r.get("workstation_code"),
                inspector_code: r.get("inspector_code"),
                inspector_name: r.get("inspector_name"),
                measured_value: r.get("measured_value"),
                tolerance_note: r.get("tolerance_note"),
                passed: r.get::<i64, _>("passed") == 1,
                approved_at,
            }
        })
        .collect())
}

// --- 2. TELJES SARZS / LOT TRACEABILITY ---

pub async fn trace_lot_or_gyr(state: &AppState, query_str: &str) -> AppResult<LotTraceResultDto> {
    let q = query_str.trim();
    let like_q = format!("%{q}%");

    let stock_rows = sqlx::query(
        "SELECT l.id, l.item_code, i.name as item_name, l.warehouse_code, l.lot_ref, CAST(l.free_qty AS REAL) as free_qty
         FROM inventory_lots l
         JOIN items i ON i.code = l.item_code
         WHERE l.lot_ref LIKE ? OR l.item_code LIKE ?
         ORDER BY l.item_code, l.warehouse_code LIMIT 50",
    )
    .bind(&like_q)
    .bind(&like_q)
    .fetch_all(&state.db)
    .await?;

    let current_stock: Vec<InventoryLotDto> = stock_rows
        .into_iter()
        .map(|r| InventoryLotDto {
            id: r.get("id"),
            item_code: r.get("item_code"),
            item_name: r.get("item_name"),
            warehouse_code: r.get("warehouse_code"),
            lot_ref: r.get("lot_ref"),
            free_qty: r.get("free_qty"),
        })
        .collect();

    let mut steps = Vec::new();

    // Inventory movements (bevételezés, áttárolás, fogyasztás)
    let movs = sqlx::query(
        "SELECT movement_type, item_code, from_warehouse, to_warehouse, lot_ref,
                CAST(qty AS REAL) as qty, reference_id, actor_code, created_at
         FROM inventory_movements
         WHERE lot_ref LIKE ? OR item_code LIKE ? OR COALESCE(reference_id, '') LIKE ?
         ORDER BY id DESC LIMIT 100",
    )
    .bind(&like_q)
    .bind(&like_q)
    .bind(&like_q)
    .fetch_all(&state.db)
    .await?;

    for m in movs {
        steps.push(LotTraceStepDto {
            stage: format!("KÉSZLET: {}", m.get::<String, _>("movement_type")),
            reference: format!(
                "LOT {} ({})",
                m.get::<String, _>("lot_ref"),
                m.get::<Option<String>, _>("reference_id").unwrap_or_default()
            ),
            item_code: m.get("item_code"),
            qty: m.get("qty"),
            actor: m.get("actor_code"),
            workstation_or_wh: format!(
                "{} -> {}",
                m.get::<Option<String>, _>("from_warehouse").unwrap_or_else(|| "-".into()),
                m.get::<Option<String>, _>("to_warehouse").unwrap_or_else(|| "-".into())
            ),
            timestamp: m.get("created_at"),
        });
    }

    // Production reports linked by GYR / item code
    let reps = sqlx::query(
        "SELECT w.gyr_number, w.item_code as fg_item, o.op_name,
                CAST(pr.good_qty AS REAL) as good_qty, CAST(pr.scrap_qty AS REAL) as scrap_qty,
                pr.workstation_code, opr.code as actor_code, pr.reported_at
         FROM production_reports pr
         JOIN operations o ON o.id = pr.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         JOIN operators opr ON opr.id = pr.operator_id
         WHERE w.gyr_number LIKE ? OR w.gyr_id LIKE ? OR w.item_code LIKE ?
         ORDER BY pr.id DESC LIMIT 100",
    )
    .bind(&like_q)
    .bind(&like_q)
    .bind(&like_q)
    .fetch_all(&state.db)
    .await?;

    for r in reps {
        let good: f64 = r.get("good_qty");
        let scrap: f64 = r.get("scrap_qty");
        steps.push(LotTraceStepDto {
            stage: "GYÁRTÁSI LEJELENTÉS".into(),
            reference: format!(
                "GYR {} — {} (Selejt: {:.1})",
                r.get::<String, _>("gyr_number"),
                r.get::<String, _>("op_name"),
                scrap
            ),
            item_code: r.get("fg_item"),
            qty: good,
            actor: r.get("actor_code"),
            workstation_or_wh: r.get("workstation_code"),
            timestamp: r.get("reported_at"),
        });
    }

    Ok(LotTraceResultDto {
        query: query_str.to_string(),
        current_stock,
        forward_and_backward_steps: steps,
    })
}

// --- 3. SZERSZÁM- ÉS MÉRŐESZKÖZ KALIBRÁCIÓ ---

pub async fn list_tooling(state: &AppState) -> AppResult<Vec<ToolingItemDto>> {
    let rows = sqlx::query(
        "SELECT id, tool_code, name, workstation_code, calibration_due, max_cycles, current_cycles, status, active
         FROM tooling_items ORDER BY tool_code",
    )
    .fetch_all(&state.db)
    .await?;

    let today = Local::now().format("%Y-%m-%d").to_string();
    Ok(rows
        .into_iter()
        .map(|r| {
            let due: Option<String> = r.get("calibration_due");
            let max_c: i64 = r.get("max_cycles");
            let cur_c: i64 = r.get("current_cycles");
            let mut st: String = r.get("status");
            if let Some(ref d) = due {
                if !d.trim().is_empty() && d < &today {
                    st = "EXPIRED".into();
                }
            }
            if max_c > 0 && cur_c >= max_c {
                st = "CYCLE_LIMIT".into();
            }
            ToolingItemDto {
                id: r.get("id"),
                tool_code: r.get("tool_code"),
                name: r.get("name"),
                workstation_code: r.get("workstation_code"),
                calibration_due: due,
                max_cycles: max_c,
                current_cycles: cur_c,
                status: st,
                active: r.get::<i64, _>("active") == 1,
            }
        })
        .collect())
}

pub async fn check_workstation_tooling(state: &AppState, ws_code: &str) -> AppResult<()> {
    let today = Local::now().format("%Y-%m-%d").to_string();
    let rows = sqlx::query(
        "SELECT tool_code, name, calibration_due, max_cycles, current_cycles
         FROM tooling_items WHERE workstation_code = ? AND active = 1",
    )
    .bind(ws_code)
    .fetch_all(&state.db)
    .await?;

    for r in rows {
        let tc: String = r.get("tool_code");
        let name: String = r.get("name");
        let due: Option<String> = r.get("calibration_due");
        let max_c: i64 = r.get("max_cycles");
        let cur_c: i64 = r.get("current_cycles");
        if let Some(d) = due {
            if !d.trim().is_empty() && d < today {
                return Err(AppError::Conflict(format!(
                    "Lejárt kalibrációjú eszköz a gépen ({tc} - {name}, lejárat: {d})! Munka indítása tiltva."
                )));
            }
        }
        if max_c > 0 && cur_c >= max_c {
            return Err(AppError::Conflict(format!(
                "Szerszám/mérő cikluslimit elérve ({tc} - {name}: {cur_c}/{max_c})! Karbantartás/csere szükséges."
            )));
        }
    }
    Ok(())
}

// --- 4. MUNKAKÖRI KOMPETENCIA MÁTRIX ---

pub async fn list_competencies(state: &AppState) -> AppResult<Vec<CompetencyDto>> {
    let rows = sqlx::query(
        "SELECT c.id, c.operator_id, o.code as op_code, o.full_name_enc,
                c.workstation_code, c.level_name, c.certified_until, c.notes
         FROM operator_competencies c
         JOIN operators o ON o.id = c.operator_id
         ORDER BY o.code, c.workstation_code",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let op_code: String = r.get("op_code");
            let name = state
                .vault
                .decrypt(&r.get::<String, _>("full_name_enc"))
                .unwrap_or_else(|_| op_code.clone());
            CompetencyDto {
                id: r.get("id"),
                operator_id: r.get("operator_id"),
                operator_code: op_code,
                operator_name: name,
                workstation_code: r.get("workstation_code"),
                level_name: r.get("level_name"),
                certified_until: r.get("certified_until"),
                notes: r.get("notes"),
            }
        })
        .collect())
}

pub async fn check_operator_competency(
    state: &AppState,
    operator_id: i64,
    operator_code: &str,
    ws_code: &str,
) -> AppResult<()> {
    let req_comp: i64 = sqlx::query_scalar(
        "SELECT require_competency FROM workstations WHERE code = ?",
    )
    .bind(ws_code)
    .fetch_optional(&state.db)
    .await?
    .unwrap_or(0);

    if req_comp != 1 {
        return Ok(());
    }

    let today = Local::now().format("%Y-%m-%d").to_string();
    let row = sqlx::query(
        "SELECT certified_until FROM operator_competencies WHERE operator_id = ? AND workstation_code = ?",
    )
    .bind(operator_id)
    .bind(ws_code)
    .fetch_optional(&state.db)
    .await?;

    let Some(r) = row else {
        return Err(AppError::Forbidden(format!(
            "Hiányzó gépkezelői jogosítvány/kompetencia ({operator_code} -> {ws_code})!"
        )));
    };
    let cert_until: Option<String> = r.get("certified_until");
    if let Some(d) = cert_until {
        if !d.trim().is_empty() && d < today {
            return Err(AppError::Forbidden(format!(
                "Lejárt gépkezelői oktatás ({operator_code} @ {ws_code}, lejárt: {d})!"
            )));
        }
    }
    Ok(())
}

pub async fn upsert_competency(
    state: &AppState,
    actor_id: i64,
    actor_code: &str,
    source_ip: &str,
    req: UpsertCompetencyRequest,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO operator_competencies (operator_id, workstation_code, level_name, certified_until, notes)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(operator_id, workstation_code) DO UPDATE SET
           level_name = excluded.level_name,
           certified_until = excluded.certified_until,
           notes = excluded.notes",
    )
    .bind(req.operator_id)
    .bind(&req.workstation_code)
    .bind(&req.level_name)
    .bind(&req.certified_until)
    .bind(&req.notes)
    .execute(&state.db)
    .await?;

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "COMPETENCY_UPSERT",
        "operator_competencies",
        &format!("{}:{}", req.operator_id, req.workstation_code),
        None,
        serde_json::to_string(&req).ok(),
    )
    .await?;
    Ok(())
}
