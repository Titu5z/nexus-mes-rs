use crate::audit::record_audit;
use crate::auth::{verify_secret, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use chrono::{DateTime, Local, Utc};
use nexus_core::models::{
    ApproveFaiRequest, CompetencyDto, CompleteMeoCallRequest, CreateMeoCallRequest,
    CreateQualityHoldRequest, FaiRecordDto, InventoryLotDto, LotTraceResultDto, LotTraceStepDto,
    MeoCallDto, MeoMeasurementDto, MeoSpecPointDto, PmScheduleDto, QualityHoldDto,
    RelatedHoldCandidateDto, ReleaseQualityHoldRequest, ScrapParetoItemDto, ToolingItemDto,
    UpsertCompetencyRequest, UpsertMeoSpecPointRequest, UpsertPmScheduleRequest, WsEvent,
};
use nexus_core::permissions::{PERM_ADMIN_FULL_SYSTEM, PERM_MEO_INSPECT, PERM_MEO_QUARANTINE};
use sqlx::Row;

// --- 1. MEO ELSŐ DARAB JÓVÁHAGYÁS (FAI) ---

pub async fn approve_fai(
    state: &AppState,
    user: &AuthUser,
    req: ApproveFaiRequest,
) -> AppResult<FaiRecordDto> {
    let op_row = sqlx::query(
        "SELECT o.gyr_id, o.workstation_code, o.machine_code, w.gyr_number, w.item_code, o.op_name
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
            if !matches!(role.as_str(), "ADMIN" | "SHIFT_LEAD" | "PLANNER" | "MEO") {
                return Err(AppError::Forbidden(
                    "MEO jóváhagyást MEO ellenőr, műszakvezető, technológus vagy admin adhat!".into(),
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
                 FROM operators WHERE active = 1 AND role_code IN ('ADMIN', 'SHIFT_LEAD', 'PLANNER', 'MEO')",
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
                AppError::Unauthorized("Érvénytelen MEO / műszakvezetői PIN kód!".into())
            })?
        }
    } else {
        let allowed = user.has_perm(PERM_MEO_INSPECT)
            || user.has_perm(PERM_ADMIN_FULL_SYSTEM)
            || matches!(user.role_code.as_str(), "ADMIN" | "SHIFT_LEAD" | "PLANNER" | "MEO");
        if !allowed {
            return Err(AppError::Forbidden(
                "Operátor önmagának nem hagyhatja jóvá a MEO vizsgálatot — adj meg MEO / műszakvezetői PIN-t vagy QR kódot!"
                    .into(),
            ));
        }
        (user.code.clone(), user.full_name.clone())
    };

    let gyr_id: String = op_row.get("gyr_id");
    let gyr_number: String = op_row.get("gyr_number");
    let item_code: String = op_row.get("item_code");
    let op_name: String = op_row.get("op_name");
    let machine_code: Option<String> = op_row.get("machine_code");
    let ws = if req.workstation_code.trim().is_empty() {
        op_row.get::<String, _>("workstation_code")
    } else {
        req.workstation_code.clone()
    };
    let inspection_kind = req
        .inspection_kind
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("FIRST_ARTICLE")
        .to_string();
    let sample_qty = req.sample_qty.unwrap_or(1.0).max(1.0);
    let defect_qty = req.defect_qty.unwrap_or(if req.passed { 0.0 } else { 1.0 }).max(0.0);

    let now = Utc::now();
    let mut created_ticket_id: Option<i64> = None;
    let mut created_hold_id: Option<i64> = None;

    if !req.passed && req.create_ticket {
        let desc = format!(
            "MEO minőségi hiba ({}): GYR {} / {} ({}) | Mért: {} | Hibás: {:.0}/{:.0} db | Megj.: {}",
            inspection_kind,
            gyr_number,
            op_name,
            item_code,
            req.measured_value,
            defect_qty,
            sample_qty,
            req.tolerance_note.as_deref().unwrap_or("-")
        );
        let desc_enc = state.vault.encrypt(&desc).map_err(AppError::Internal)?;
        let tk_res = sqlx::query(
            "INSERT INTO tickets (title, description_enc, category, priority, status, workstation_code, machine_code, operation_id, reporter_code, created_at)
             VALUES (?, ?, 'QUALITY', 'HIGH', 'OPEN', ?, ?, ?, ?, ?)",
        )
        .bind(format!("MEO Hiba: {item_code} (GYR {gyr_number})"))
        .bind(desc_enc)
        .bind(&ws)
        .bind(&machine_code)
        .bind(req.operation_id)
        .bind(&insp_code)
        .bind(now.to_rfc3339())
        .execute(&state.db)
        .await?;
        let tid = tk_res.last_insert_rowid();
        created_ticket_id = Some(tid);
        state.ws_hub.broadcast(WsEvent::TicketUpdated {
            ticket_id: tid,
            priority: "HIGH".into(),
            status: "OPEN".into(),
        });
    }

    if !req.passed && req.place_hold {
        let scope_t = req
            .hold_scope_type
            .as_deref()
            .unwrap_or("WORK_ORDER")
            .to_uppercase();
        let (scope_ref, label) = match scope_t.as_str() {
            "ITEM" => (item_code.clone(), format!("Termék: {item_code}")),
            "OPERATION" => (
                req.operation_id.to_string(),
                format!("Művelet #{op_name} (GYR {gyr_number})"),
            ),
            _ => (gyr_id.clone(), format!("GYR {gyr_number} ({item_code})")),
        };
        let related_targets = if req.cascade_related {
            find_related_hold_candidates(state, &scope_t, &scope_ref)
                .await?
                .into_iter()
                .filter(|c| !c.already_held)
                .map(|c| nexus_core::models::CreateHoldTargetDto {
                    scope_type: c.scope_type,
                    scope_ref: c.scope_ref,
                    display_label: Some(c.display_label),
                })
                .collect()
        } else {
            Vec::new()
        };
        let holds = insert_quality_hold_internal(
            state,
            &insp_code,
            &insp_name,
            user.operator_id,
            &user.source_ip,
            &scope_t,
            &scope_ref,
            Some(&label),
            &format!(
                "MEO bevizsgálás megtagadva ({}): {} | {}",
                inspection_kind,
                req.measured_value,
                req.tolerance_note.as_deref().unwrap_or("Minőségi eltérés")
            ),
            "HOLD",
            created_ticket_id,
            related_targets,
        )
        .await?;
        created_hold_id = holds.first().map(|h| h.id);
    }

    let res = sqlx::query(
        "INSERT INTO fai_records
         (operation_id, gyr_id, workstation_code, inspector_code, inspector_name, inspection_kind, sample_qty, defect_qty, measured_value, tolerance_note, passed, ticket_id, hold_id, approved_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(req.operation_id)
    .bind(&gyr_id)
    .bind(&ws)
    .bind(&insp_code)
    .bind(&insp_name)
    .bind(&inspection_kind)
    .bind(sample_qty)
    .bind(defect_qty)
    .bind(&req.measured_value)
    .bind(&req.tolerance_note)
    .bind(if req.passed { 1 } else { 0 })
    .bind(created_ticket_id)
    .bind(created_hold_id)
    .bind(now.to_rfc3339())
    .execute(&state.db)
    .await?;

    let id = res.last_insert_rowid();
    let mut saved_meas = Vec::new();
    for m in &req.measurements {
        let in_tol = m.measured_val >= m.min_val && m.measured_val <= m.max_val;
        let mres = sqlx::query(
            "INSERT INTO meo_measurements (fai_record_id, param_name, nominal_val, min_val, max_val, measured_val, unit, in_tolerance)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(&m.param_name)
        .bind(m.nominal_val)
        .bind(m.min_val)
        .bind(m.max_val)
        .bind(m.measured_val)
        .bind(&m.unit)
        .bind(if in_tol { 1 } else { 0 })
        .execute(&state.db)
        .await?;
        saved_meas.push(MeoMeasurementDto {
            id: mres.last_insert_rowid(),
            fai_record_id: id,
            param_name: m.param_name.clone(),
            nominal_val: m.nominal_val,
            min_val: m.min_val,
            max_val: m.max_val,
            measured_val: m.measured_val,
            unit: m.unit.clone(),
            in_tolerance: in_tol,
        });
    }

    record_audit(
        state,
        Some(user.operator_id),
        Some(&insp_code),
        &user.source_ip,
        "MEO_INSPECTION_RECORDED",
        "fai_records",
        &id.to_string(),
        None,
        Some(format!(
            r#"{{"operation_id":{},"kind":"{}","passed":{},"sample":{},"defect":{},"measurements":{}}}"#,
            req.operation_id, inspection_kind, req.passed, sample_qty, defect_qty, saved_meas.len()
        )),
    )
    .await?;

    let item_name: Option<String> = sqlx::query_scalar("SELECT name FROM items WHERE code = ?")
        .bind(&item_code)
        .fetch_optional(&state.db)
        .await?;

    // Ha van kapcsolt vagy a MEO-s által már felvett nyitott ellenőrzési kérés ehhez a művelethez / GYR-hez, zárjuk le jegyzőkönyvezve!
    let res_status = if created_hold_id.is_some() {
        "HOLD"
    } else if req.passed {
        "PASSED"
    } else {
        "FAILED"
    };
    let target_call_id: Option<i64> = if let Some(rid) = req.meo_request_id {
        Some(rid)
    } else {
        sqlx::query_scalar(
            "SELECT id FROM meo_inspection_requests
             WHERE status IN ('OPEN', 'CLAIMED')
               AND gyr_id = ?
               AND (operation_id = ? OR operation_id IS NULL)
               AND (claimed_by_code = ? OR status = 'CLAIMED')
             ORDER BY CASE WHEN operation_id = ? THEN 0 ELSE 1 END, id DESC
             LIMIT 1",
        )
        .bind(&gyr_id)
        .bind(req.operation_id)
        .bind(&insp_code)
        .bind(req.operation_id)
        .fetch_optional(&state.db)
        .await?
    };

    if let Some(call_id) = target_call_id {
        let note_summary = req
            .tolerance_note
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| req.measured_value.clone());
        let upd = sqlx::query(
            "UPDATE meo_inspection_requests
             SET status = 'COMPLETED',
                 claimed_by_operator_id = COALESCE(claimed_by_operator_id, ?),
                 claimed_by_code = COALESCE(claimed_by_code, ?),
                 claimed_by_name = COALESCE(claimed_by_name, ?),
                 claimed_at = COALESCE(claimed_at, ?),
                 fai_record_id = ?,
                 resolution_status = ?,
                 resolution_note = ?,
                 completed_at = ?
             WHERE id = ? AND status IN ('OPEN', 'CLAIMED')",
        )
        .bind(user.operator_id)
        .bind(&insp_code)
        .bind(&insp_name)
        .bind(now.to_rfc3339())
        .bind(id)
        .bind(res_status)
        .bind(&note_summary)
        .bind(now.to_rfc3339())
        .bind(call_id)
        .execute(&state.db)
        .await?;
        if upd.rows_affected() > 0 {
            let prio: String = sqlx::query_scalar("SELECT priority FROM meo_inspection_requests WHERE id = ?")
                .bind(call_id)
                .fetch_optional(&state.db)
                .await?
                .unwrap_or_else(|| "NORMAL".into());
            state.ws_hub.broadcast(WsEvent::MeoCallUpdated {
                request_id: call_id,
                action: "COMPLETED".into(),
                gyr_number: gyr_number.clone(),
                workstation_code: ws.clone(),
                priority: prio,
                actor_name: insp_name.clone(),
                status: "COMPLETED".into(),
            });
        }
    }

    Ok(FaiRecordDto {
        id,
        operation_id: req.operation_id,
        gyr_id,
        gyr_number: Some(gyr_number),
        op_name: Some(op_name),
        item_code: Some(item_code),
        item_name,
        workstation_code: ws,
        inspector_code: insp_code,
        inspector_name: insp_name,
        inspection_kind,
        sample_qty,
        defect_qty,
        measured_value: req.measured_value,
        tolerance_note: req.tolerance_note,
        passed: req.passed,
        ticket_id: created_ticket_id,
        hold_id: created_hold_id,
        measurements: saved_meas,
        approved_at: now,
    })
}

pub async fn list_fai(state: &AppState, operation_id: Option<i64>) -> AppResult<Vec<FaiRecordDto>> {
    let query = if operation_id.is_some() {
        "SELECT f.*, w.gyr_number, w.item_code, i.name as item_name, o.op_name
         FROM fai_records f
         LEFT JOIN operations o ON o.id = f.operation_id
         LEFT JOIN work_orders w ON w.gyr_id = f.gyr_id
         LEFT JOIN items i ON i.code = w.item_code
         WHERE f.operation_id = ?
         ORDER BY f.id DESC LIMIT 100"
    } else {
        "SELECT f.*, w.gyr_number, w.item_code, i.name as item_name, o.op_name
         FROM fai_records f
         LEFT JOIN operations o ON o.id = f.operation_id
         LEFT JOIN work_orders w ON w.gyr_id = f.gyr_id
         LEFT JOIN items i ON i.code = w.item_code
         ORDER BY f.id DESC LIMIT 150"
    };

    let rows = if let Some(oid) = operation_id {
        sqlx::query(query).bind(oid).fetch_all(&state.db).await?
    } else {
        sqlx::query(query).fetch_all(&state.db).await?
    };

    let meas_rows = sqlx::query("SELECT * FROM meo_measurements ORDER BY id ASC LIMIT 600")
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    let mut meas_map: std::collections::HashMap<i64, Vec<MeoMeasurementDto>> =
        std::collections::HashMap::new();
    for mr in meas_rows {
        let fid: i64 = mr.get("fai_record_id");
        meas_map.entry(fid).or_default().push(MeoMeasurementDto {
            id: mr.get("id"),
            fai_record_id: fid,
            param_name: mr.get("param_name"),
            nominal_val: mr.get("nominal_val"),
            min_val: mr.get("min_val"),
            max_val: mr.get("max_val"),
            measured_val: mr.get("measured_val"),
            unit: mr.get("unit"),
            in_tolerance: mr.get::<i64, _>("in_tolerance") == 1,
        });
    }

    Ok(rows
        .into_iter()
        .map(|r| {
            let fid: i64 = r.get("id");
            let dt_s: String = r.get("approved_at");
            let approved_at = DateTime::parse_from_rfc3339(&dt_s)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            FaiRecordDto {
                id: fid,
                operation_id: r.get("operation_id"),
                gyr_id: r.get("gyr_id"),
                gyr_number: r.get("gyr_number"),
                op_name: r.get("op_name"),
                item_code: r.get("item_code"),
                item_name: r.get("item_name"),
                workstation_code: r.get("workstation_code"),
                inspector_code: r.get("inspector_code"),
                inspector_name: r.get("inspector_name"),
                inspection_kind: r.try_get("inspection_kind").unwrap_or_else(|_| "FIRST_ARTICLE".into()),
                sample_qty: r.try_get("sample_qty").unwrap_or(1.0),
                defect_qty: r.try_get("defect_qty").unwrap_or(0.0),
                measured_value: r.get("measured_value"),
                tolerance_note: r.get("tolerance_note"),
                passed: r.get::<i64, _>("passed") == 1,
                ticket_id: r.try_get("ticket_id").ok().flatten(),
                hold_id: r.try_get("hold_id").ok().flatten(),
                measurements: meas_map.remove(&fid).unwrap_or_default(),
                approved_at,
            }
        })
        .collect())
}

// --- MEO TŰRÉSI PONT SPECIFIKÁCIÓK & SELEJT PARETO ---

pub async fn list_meo_specs(
    state: &AppState,
    item_code: Option<&str>,
    op_number: Option<i32>,
) -> AppResult<Vec<MeoSpecPointDto>> {
    let rows = match (item_code.filter(|s| !s.trim().is_empty()), op_number) {
        (Some(ic), Some(opn)) => {
            sqlx::query(
                "SELECT * FROM meo_spec_points WHERE item_code = ? AND (op_number IS NULL OR op_number = ?) ORDER BY id ASC",
            )
            .bind(ic.trim())
            .bind(opn)
            .fetch_all(&state.db)
            .await?
        }
        (Some(ic), None) => {
            sqlx::query("SELECT * FROM meo_spec_points WHERE item_code = ? ORDER BY op_number ASC, id ASC")
                .bind(ic.trim())
                .fetch_all(&state.db)
                .await?
        }
        _ => {
            sqlx::query("SELECT * FROM meo_spec_points ORDER BY item_code ASC, id ASC LIMIT 300")
                .fetch_all(&state.db)
                .await?
        }
    };
    Ok(rows
        .into_iter()
        .map(|r| MeoSpecPointDto {
            id: r.get("id"),
            item_code: r.get("item_code"),
            op_number: r.get("op_number"),
            param_name: r.get("param_name"),
            nominal_val: r.get("nominal_val"),
            min_val: r.get("min_val"),
            max_val: r.get("max_val"),
            unit: r.get("unit"),
        })
        .collect())
}

pub async fn upsert_meo_spec(
    state: &AppState,
    user: &AuthUser,
    req: UpsertMeoSpecPointRequest,
) -> AppResult<MeoSpecPointDto> {
    if !user.has_perm(PERM_MEO_INSPECT) && !user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        return Err(AppError::Forbidden("MEO specifikációhoz 'meo.inspect' jogosultság kell.".into()));
    }
    let res = sqlx::query(
        "INSERT INTO meo_spec_points (item_code, op_number, param_name, nominal_val, min_val, max_val, unit)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(req.item_code.trim())
    .bind(req.op_number)
    .bind(req.param_name.trim())
    .bind(req.nominal_val)
    .bind(req.min_val)
    .bind(req.max_val)
    .bind(req.unit.trim())
    .execute(&state.db)
    .await?;
    Ok(MeoSpecPointDto {
        id: res.last_insert_rowid(),
        item_code: req.item_code,
        op_number: req.op_number,
        param_name: req.param_name,
        nominal_val: req.nominal_val,
        min_val: req.min_val,
        max_val: req.max_val,
        unit: req.unit,
    })
}

pub async fn delete_meo_spec(state: &AppState, user: &AuthUser, id: i64) -> AppResult<()> {
    if !user.has_perm(PERM_MEO_INSPECT) && !user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        return Err(AppError::Forbidden("Nincs jogosultságod törölni.".into()));
    }
    sqlx::query("DELETE FROM meo_spec_points WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(())
}

pub async fn scrap_pareto(state: &AppState) -> AppResult<Vec<ScrapParetoItemDto>> {
    let rows = sqlx::query(
        "SELECT COALESCE(pr.scrap_reason_code, 'EGYEB') as rcode,
                COALESCE(sr.description, 'Meg nem jelölt / Egyéb selejt') as rdesc,
                CAST(SUM(pr.scrap_qty) AS REAL) as sqty,
                COUNT(*) as rcnt
         FROM production_reports pr
         LEFT JOIN scrap_reasons sr ON sr.code = pr.scrap_reason_code
         WHERE pr.scrap_qty > 0
         GROUP BY COALESCE(pr.scrap_reason_code, 'EGYEB'), COALESCE(sr.description, 'Meg nem jelölt / Egyéb selejt')
         ORDER BY sqty DESC",
    )
    .fetch_all(&state.db)
    .await?;
    let total: f64 = rows.iter().map(|r| r.get::<f64, _>("sqty")).sum();
    Ok(rows
        .into_iter()
        .map(|r| {
            let sq: f64 = r.get("sqty");
            ScrapParetoItemDto {
                reason_code: r.get("rcode"),
                reason_desc: r.get("rdesc"),
                scrap_qty: sq,
                report_count: r.get("rcnt"),
                share_percent: if total > 0.0 { (sq / total) * 100.0 } else { 0.0 },
            }
        })
        .collect())
}

// --- TMK ÜTEMEZETT MEGELŐZŐ KARBANTARTÁS (PM SCHEDULES) ---

pub async fn list_pm_schedules(state: &AppState) -> AppResult<Vec<PmScheduleDto>> {
    let rows = sqlx::query(
        "SELECT pm.*,
                COALESCE((SELECT CAST(SUM(current_cycles) AS INTEGER) FROM tooling_items t WHERE t.workstation_code = pm.workstation_code AND t.active = 1), 0) as ws_cycles
         FROM pm_schedules pm
         ORDER BY pm.id DESC",
    )
    .fetch_all(&state.db)
    .await?;
    let today = Local::now().format("%Y-%m-%d").to_string();
    Ok(rows
        .into_iter()
        .map(|r| {
            let itype: String = r.get("interval_type");
            let cur_cyc: i64 = r.get("ws_cycles");
            let next_cyc: i64 = r.get("next_due_cycles");
            let next_dt: Option<String> = r.get("next_due_date");
            let due_status = if itype == "CYCLES" {
                if cur_cyc >= next_cyc {
                    "OVERDUE"
                } else if cur_cyc + 50 >= next_cyc {
                    "DUE_SOON"
                } else {
                    "OK"
                }
            } else {
                match next_dt.as_deref() {
                    Some(d) if d <= today.as_str() => "OVERDUE",
                    Some(d) => {
                        let soon = (Local::now() + chrono::Duration::days(2))
                            .format("%Y-%m-%d")
                            .to_string();
                        if d <= soon.as_str() { "DUE_SOON" } else { "OK" }
                    }
                    None => "OK",
                }
            };
            PmScheduleDto {
                id: r.get("id"),
                machine_code: r.get("machine_code"),
                workstation_code: r.get("workstation_code"),
                title: r.get("title"),
                interval_type: itype,
                interval_value: r.get("interval_value"),
                current_cycles: cur_cyc,
                last_done_cycles: r.get("last_done_cycles"),
                next_due_cycles: next_cyc,
                last_done_at: r.get("last_done_at"),
                next_due_date: next_dt,
                due_status: due_status.into(),
                active: r.get::<i64, _>("active") == 1,
            }
        })
        .collect())
}

pub async fn upsert_pm_schedule(
    state: &AppState,
    user: &AuthUser,
    req: UpsertPmScheduleRequest,
) -> AppResult<PmScheduleDto> {
    if !matches!(user.role_code.as_str(), "ADMIN" | "SHIFT_LEAD" | "TMK")
        && !user.has_perm(PERM_ADMIN_FULL_SYSTEM)
    {
        return Err(AppError::Forbidden("TMK tervhez TMK / Műszakvezető / Admin jog szükséges.".into()));
    }
    let today = Local::now().format("%Y-%m-%d").to_string();
    let cur_cyc: i64 = sqlx::query_scalar(
        "SELECT COALESCE(CAST(SUM(current_cycles) AS INTEGER), 0) FROM tooling_items WHERE workstation_code = ? AND active = 1",
    )
    .bind(&req.workstation_code)
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);
    let next_cyc = cur_cyc + req.interval_value.max(1);
    let next_dt = (Local::now() + chrono::Duration::days(req.interval_value.max(1)))
        .format("%Y-%m-%d")
        .to_string();

    let res = sqlx::query(
        "INSERT INTO pm_schedules (machine_code, workstation_code, title, interval_type, interval_value, last_done_cycles, last_done_at, next_due_cycles, next_due_date, active)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 1)",
    )
    .bind(req.machine_code.trim())
    .bind(req.workstation_code.trim())
    .bind(req.title.trim())
    .bind(&req.interval_type)
    .bind(req.interval_value.max(1))
    .bind(cur_cyc)
    .bind(&today)
    .bind(next_cyc)
    .bind(&next_dt)
    .execute(&state.db)
    .await?;

    let id = res.last_insert_rowid();
    Ok(PmScheduleDto {
        id,
        machine_code: req.machine_code,
        workstation_code: req.workstation_code,
        title: req.title,
        interval_type: req.interval_type,
        interval_value: req.interval_value.max(1),
        current_cycles: cur_cyc,
        last_done_cycles: cur_cyc,
        next_due_cycles: next_cyc,
        last_done_at: Some(today),
        next_due_date: Some(next_dt),
        due_status: "OK".into(),
        active: true,
    })
}

pub async fn complete_pm_schedule(state: &AppState, user: &AuthUser, pm_id: i64) -> AppResult<()> {
    let row = sqlx::query("SELECT workstation_code, interval_type, interval_value, title FROM pm_schedules WHERE id = ?")
        .bind(pm_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("PM terv nem található".into()))?;
    let ws: String = row.get("workstation_code");
    let iv: i64 = row.get("interval_value");
    let title: String = row.get("title");
    let cur_cyc: i64 = sqlx::query_scalar(
        "SELECT COALESCE(CAST(SUM(current_cycles) AS INTEGER), 0) FROM tooling_items WHERE workstation_code = ? AND active = 1",
    )
    .bind(&ws)
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);
    let today = Local::now().format("%Y-%m-%d").to_string();
    let next_dt = (Local::now() + chrono::Duration::days(iv.max(1)))
        .format("%Y-%m-%d")
        .to_string();
    sqlx::query(
        "UPDATE pm_schedules SET last_done_at = ?, last_done_cycles = ?, next_due_date = ?, next_due_cycles = ? WHERE id = ?",
    )
    .bind(&today)
    .bind(cur_cyc)
    .bind(&next_dt)
    .bind(cur_cyc + iv.max(1))
    .bind(pm_id)
    .execute(&state.db)
    .await?;

    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "PM_COMPLETED",
        "pm_schedules",
        &pm_id.to_string(),
        None,
        Some(format!(r#"{{"title":"{title}"}}"#)),
    )
    .await?;
    Ok(())
}

pub async fn spawn_pm_ticket(state: &AppState, user: &AuthUser, pm_id: i64) -> AppResult<i64> {
    let row = sqlx::query("SELECT machine_code, workstation_code, title FROM pm_schedules WHERE id = ?")
        .bind(pm_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("PM terv nem található".into()))?;
    let mach: String = row.get("machine_code");
    let ws: String = row.get("workstation_code");
    let title: String = row.get("title");
    let desc_enc = state
        .vault
        .encrypt(&format!("Ütemezett TMK megelőző karbantartási feladat: {title} ({mach} @ {ws})"))
        .map_err(AppError::Internal)?;
    let res = sqlx::query(
        "INSERT INTO tickets (title, description_enc, category, priority, status, workstation_code, machine_code, reporter_code, created_at)
         VALUES (?, ?, 'MAINTENANCE', 'HIGH', 'OPEN', ?, ?, ?, ?)",
    )
    .bind(format!("TMK PM: {title}"))
    .bind(desc_enc)
    .bind(&ws)
    .bind(&mach)
    .bind(&user.code)
    .bind(Utc::now().to_rfc3339())
    .execute(&state.db)
    .await?;
    let tid = res.last_insert_rowid();
    state.ws_hub.broadcast(WsEvent::TicketUpdated {
        ticket_id: tid,
        priority: "HIGH".into(),
        status: "OPEN".into(),
    });
    Ok(tid)
}

// --- 1/B. MEO MINŐSÉGI ZÁROLÁSOK (KARANTÉN ÉS KAPCSOLÓDÓ TÉTELEK) ---

fn row_to_hold(r: &sqlx::sqlite::SqliteRow) -> QualityHoldDto {
    let ca_s: String = r.get("created_at");
    let created_at = DateTime::parse_from_rfc3339(&ca_s)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let ra_s: Option<String> = r.get("released_at");
    let released_at = ra_s.and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc)));
    QualityHoldDto {
        id: r.get("id"),
        scope_type: r.get("scope_type"),
        scope_ref: r.get("scope_ref"),
        display_label: r.get("display_label"),
        reason: r.get("reason"),
        severity: r.get("severity"),
        parent_hold_id: r.get("parent_hold_id"),
        related_ticket_id: r.get("related_ticket_id"),
        status: r.get("status"),
        created_by_code: r.get("created_by_code"),
        created_by_name: r.get("created_by_name"),
        created_at,
        released_by_code: r.get("released_by_code"),
        released_by_name: r.get("released_by_name"),
        release_note: r.get("release_note"),
        released_at,
    }
}

pub async fn active_hold_reason_for_operation(
    state: &AppState,
    operation_id: i64,
) -> AppResult<Option<String>> {
    let row = sqlx::query(
        "SELECT qh.scope_type, qh.scope_ref, qh.reason
         FROM quality_holds qh
         JOIN operations o ON o.id = ?
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         WHERE qh.status = 'ACTIVE'
           AND (
             (qh.scope_type = 'OPERATION' AND qh.scope_ref = CAST(o.id AS TEXT))
             OR (qh.scope_type = 'WORK_ORDER' AND (qh.scope_ref = o.gyr_id OR qh.scope_ref = w.gyr_number))
             OR (qh.scope_type = 'ITEM' AND qh.scope_ref = w.item_code)
             OR (
               qh.scope_type = 'ITEM' AND EXISTS (
                 SELECT 1 FROM bom_components b
                 WHERE b.gyr_id = o.gyr_id AND b.op_number = o.op_number AND b.component_item_code = qh.scope_ref
               )
             )
           )
         ORDER BY qh.id DESC LIMIT 1",
    )
    .bind(operation_id)
    .fetch_optional(&state.db)
    .await?;

    Ok(row.map(|r| {
        let st: String = r.get("scope_type");
        let sr: String = r.get("scope_ref");
        let rsn: String = r.get("reason");
        let st_hu = match st.as_str() {
            "ITEM" => "Termék",
            "WORK_ORDER" => "GYR",
            "OPERATION" => "Művelet",
            "LOT" => "LOT",
            _ => &st,
        };
        format!("[{st_hu} {sr}] {rsn}")
    }))
}

pub async fn list_quality_holds(
    state: &AppState,
    status_filter: Option<&str>,
) -> AppResult<Vec<QualityHoldDto>> {
    let rows = if let Some(st) = status_filter.filter(|s| !s.is_empty() && *s != "ALL") {
        sqlx::query("SELECT * FROM quality_holds WHERE status = ? ORDER BY id DESC LIMIT 200")
            .bind(st)
            .fetch_all(&state.db)
            .await?
    } else {
        sqlx::query("SELECT * FROM quality_holds ORDER BY CASE WHEN status = 'ACTIVE' THEN 0 ELSE 1 END, id DESC LIMIT 250")
            .fetch_all(&state.db)
            .await?
    };
    Ok(rows.iter().map(row_to_hold).collect())
}

async fn is_target_actively_held(state: &AppState, scope_type: &str, scope_ref: &str) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM quality_holds WHERE status = 'ACTIVE' AND scope_type = ? AND scope_ref = ?",
    )
    .bind(scope_type)
    .bind(scope_ref)
    .fetch_one(&state.db)
    .await
    .unwrap_or(0)
        > 0
}

pub async fn find_related_hold_candidates(
    state: &AppState,
    scope_type: &str,
    scope_ref: &str,
) -> AppResult<Vec<RelatedHoldCandidateDto>> {
    let st = scope_type.trim().to_uppercase();
    let sr = scope_ref.trim();
    if sr.is_empty() {
        return Ok(Vec::new());
    }

    let mut raw: Vec<(String, String, String, String)> = Vec::new();
    match st.as_str() {
        "WORK_ORDER" => {
            if let Some(wo) = sqlx::query(
                "SELECT w.gyr_id, w.gyr_number, w.item_code, i.name as item_name
                 FROM work_orders w JOIN items i ON i.code = w.item_code
                 WHERE w.gyr_id = ? OR w.gyr_number = ? LIMIT 1",
            )
            .bind(sr)
            .bind(sr)
            .fetch_optional(&state.db)
            .await?
            {
                let item_c: String = wo.get("item_code");
                let item_n: String = wo.get("item_name");
                let gyr_id: String = wo.get("gyr_id");
                raw.push((
                    "ITEM".into(),
                    item_c.clone(),
                    format!("{item_c} — {item_n}"),
                    "Késztermék (ehhez a gyártáshoz)".into(),
                ));
                let bom_rows = sqlx::query(
                    "SELECT DISTINCT b.component_item_code, i.name
                     FROM bom_components b JOIN items i ON i.code = b.component_item_code
                     WHERE b.gyr_id = ?",
                )
                .bind(&gyr_id)
                .fetch_all(&state.db)
                .await?;
                for br in bom_rows {
                    let cc: String = br.get("component_item_code");
                    let cn: String = br.get("name");
                    raw.push((
                        "ITEM".into(),
                        cc.clone(),
                        format!("{cc} — {cn}"),
                        "Beépülő alkatrész (BOM)".into(),
                    ));
                }
                let sib_rows = sqlx::query(
                    "SELECT gyr_id, gyr_number FROM work_orders WHERE item_code = ? AND gyr_id != ?",
                )
                .bind(&item_c)
                .bind(&gyr_id)
                .fetch_all(&state.db)
                .await?;
                for sbr in sib_rows {
                    let sgid: String = sbr.get("gyr_id");
                    let sgnum: String = sbr.get("gyr_number");
                    raw.push((
                        "WORK_ORDER".into(),
                        sgid,
                        format!("GYR {sgnum} ({item_c})"),
                        "Másik nyitott/testvér gyártás ugyanehhez a cikkhez".into(),
                    ));
                }
            }
        }
        "ITEM" => {
            let wo_rows = sqlx::query(
                "SELECT gyr_id, gyr_number FROM work_orders WHERE item_code = ? ORDER BY gyr_id DESC LIMIT 20",
            )
            .bind(sr)
            .fetch_all(&state.db)
            .await?;
            for r in wo_rows {
                let gid: String = r.get("gyr_id");
                let gnum: String = r.get("gyr_number");
                raw.push((
                    "WORK_ORDER".into(),
                    gid,
                    format!("GYR {gnum} ({sr})"),
                    "Ehhez a termékhez tartozó gyártás".into(),
                ));
            }
            // Hol épül be ez a cikk (szülő késztermékek & azok gyártásai)?
            let parent_rows = sqlx::query(
                "SELECT DISTINCT w.gyr_id, w.gyr_number, w.item_code, i.name
                 FROM bom_components b
                 JOIN work_orders w ON w.gyr_id = b.gyr_id
                 JOIN items i ON i.code = w.item_code
                 WHERE b.component_item_code = ?",
            )
            .bind(sr)
            .fetch_all(&state.db)
            .await?;
            for pr in parent_rows {
                let pic: String = pr.get("item_code");
                let pin: String = pr.get("name");
                let pgid: String = pr.get("gyr_id");
                let pgnum: String = pr.get("gyr_number");
                raw.push((
                    "ITEM".into(),
                    pic.clone(),
                    format!("{pic} — {pin}"),
                    format!("Beépíti a zárolt {sr} alkatrészt"),
                ));
                raw.push((
                    "WORK_ORDER".into(),
                    pgid,
                    format!("GYR {pgnum} ({pic})"),
                    format!("Beépítő gyártás ({sr} alapanyag)"),
                ));
            }
            let lots = sqlx::query(
                "SELECT lot_ref, warehouse_code, free_qty FROM inventory_lots WHERE item_code = ?",
            )
            .bind(sr)
            .fetch_all(&state.db)
            .await?;
            for l in lots {
                let lr: String = l.get("lot_ref");
                let wh: String = l.get("warehouse_code");
                let qty: f64 = l.get("free_qty");
                raw.push((
                    "LOT".into(),
                    lr.clone(),
                    format!("LOT {lr} @ {wh} ({qty:.1})"),
                    "Raktári készletsarzs".into(),
                ));
            }
        }
        "OPERATION" => {
            if let Ok(oid) = sr.parse::<i64>() {
                if let Some(r) = sqlx::query(
                    "SELECT o.gyr_id, w.gyr_number, w.item_code, i.name
                     FROM operations o JOIN work_orders w ON w.gyr_id = o.gyr_id JOIN items i ON i.code = w.item_code
                     WHERE o.id = ?",
                )
                .bind(oid)
                .fetch_optional(&state.db)
                .await?
                {
                    let gid: String = r.get("gyr_id");
                    let gnum: String = r.get("gyr_number");
                    let ic: String = r.get("item_code");
                    let iname: String = r.get("name");
                    raw.push((
                        "WORK_ORDER".into(),
                        gid,
                        format!("GYR {gnum} ({ic})"),
                        "Szülő gyártási rendelés".into(),
                    ));
                    raw.push((
                        "ITEM".into(),
                        ic.clone(),
                        format!("{ic} — {iname}"),
                        "Érintett termék".into(),
                    ));
                }
            }
        }
        "LOT" => {
            let lots = sqlx::query(
                "SELECT DISTINCT l.item_code, i.name FROM inventory_lots l JOIN items i ON i.code = l.item_code WHERE l.lot_ref = ?",
            )
            .bind(sr)
            .fetch_all(&state.db)
            .await?;
            for l in lots {
                let ic: String = l.get("item_code");
                let iname: String = l.get("name");
                raw.push((
                    "ITEM".into(),
                    ic.clone(),
                    format!("{ic} — {iname}"),
                    "Sarzshoz tartozó termék".into(),
                ));
            }
        }
        _ => {}
    }

    let mut seen = std::collections::HashSet::new();
    seen.insert((st, sr.to_string()));
    let mut out = Vec::new();
    for (cst, csr, lbl, rsn) in raw {
        if seen.insert((cst.clone(), csr.clone())) {
            let held = is_target_actively_held(state, &cst, &csr).await;
            out.push(RelatedHoldCandidateDto {
                scope_type: cst,
                scope_ref: csr,
                display_label: lbl,
                relation_reason: rsn,
                already_held: held,
            });
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
async fn insert_quality_hold_internal(
    state: &AppState,
    actor_code: &str,
    actor_name: &str,
    actor_id: i64,
    source_ip: &str,
    scope_type: &str,
    scope_ref: &str,
    display_label: Option<&str>,
    reason: &str,
    severity: &str,
    related_ticket_id: Option<i64>,
    related_targets: Vec<nexus_core::models::CreateHoldTargetDto>,
) -> AppResult<Vec<QualityHoldDto>> {
    let now = Utc::now().to_rfc3339();
    let st = scope_type.trim().to_uppercase();
    let sr = scope_ref.trim();
    if sr.is_empty() || reason.trim().is_empty() {
        return Err(AppError::BadRequest("A zárolt cél és a zárolás oka kötelező!".into()));
    }
    let lbl = display_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{st}: {sr}"));

    let res = sqlx::query(
        "INSERT INTO quality_holds
         (scope_type, scope_ref, display_label, reason, severity, parent_hold_id, related_ticket_id, status, created_by_code, created_by_name, created_at)
         VALUES (?, ?, ?, ?, ?, NULL, ?, 'ACTIVE', ?, ?, ?)",
    )
    .bind(&st)
    .bind(sr)
    .bind(&lbl)
    .bind(reason.trim())
    .bind(severity)
    .bind(related_ticket_id)
    .bind(actor_code)
    .bind(actor_name)
    .bind(&now)
    .execute(&state.db)
    .await?;
    let root_id = res.last_insert_rowid();

    let mut created_ids = vec![root_id];
    for rt in related_targets {
        let rst = rt.scope_type.trim().to_uppercase();
        let rsr = rt.scope_ref.trim().to_string();
        if rsr.is_empty() || (rst == st && rsr == sr) || is_target_actively_held(state, &rst, &rsr).await {
            continue;
        }
        let rlbl = rt
            .display_label
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{rst}: {rsr}"));
        let cres = sqlx::query(
            "INSERT INTO quality_holds
             (scope_type, scope_ref, display_label, reason, severity, parent_hold_id, related_ticket_id, status, created_by_code, created_by_name, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'ACTIVE', ?, ?, ?)",
        )
        .bind(&rst)
        .bind(&rsr)
        .bind(&rlbl)
        .bind(format!("Kapcsolt zárolás (#{root_id} alapján): {}", reason.trim()))
        .bind(severity)
        .bind(root_id)
        .bind(related_ticket_id)
        .bind(actor_code)
        .bind(actor_name)
        .bind(&now)
        .execute(&state.db)
        .await?;
        created_ids.push(cres.last_insert_rowid());
    }

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "MEO_HOLD_CREATED",
        "quality_holds",
        &root_id.to_string(),
        None,
        Some(format!(
            r#"{{"scope":"{}","ref":"{}","total_holds":{}}}"#,
            st,
            sr,
            created_ids.len()
        )),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "ALL".into(),
        action: "MEO_HOLD_UPDATED".into(),
    });

    let mut out = Vec::new();
    for hid in created_ids {
        if let Some(row) = sqlx::query("SELECT * FROM quality_holds WHERE id = ?")
            .bind(hid)
            .fetch_optional(&state.db)
            .await?
        {
            out.push(row_to_hold(&row));
        }
    }
    Ok(out)
}

pub async fn create_quality_hold(
    state: &AppState,
    user: &AuthUser,
    req: CreateQualityHoldRequest,
) -> AppResult<Vec<QualityHoldDto>> {
    if !user.has_perm(PERM_MEO_QUARANTINE) && !user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        return Err(AppError::Forbidden(
            "Nincs jogosultságod MEO minőségi zárolás elrendelésére!".into(),
        ));
    }

    let now = Utc::now().to_rfc3339();
    let mut ticket_id = None;
    if req.create_ticket {
        let desc = format!(
            "MEO Zárolás ({} / {}): {}",
            req.scope_type, req.scope_ref, req.reason
        );
        let desc_enc = state.vault.encrypt(&desc).map_err(AppError::Internal)?;
        let res = sqlx::query(
            "INSERT INTO tickets (title, description_enc, category, priority, status, reporter_code, created_at)
             VALUES (?, ?, 'QUALITY', 'CRITICAL', 'OPEN', ?, ?)",
        )
        .bind(format!("⛔ MEO Zárolás: {}", req.scope_ref))
        .bind(desc_enc)
        .bind(&user.code)
        .bind(&now)
        .execute(&state.db)
        .await?;
        let tid = res.last_insert_rowid();
        ticket_id = Some(tid);
        state.ws_hub.broadcast(WsEvent::TicketUpdated {
            ticket_id: tid,
            priority: "CRITICAL".into(),
            status: "OPEN".into(),
        });
    }

    insert_quality_hold_internal(
        state,
        &user.code,
        &user.full_name,
        user.operator_id,
        &user.source_ip,
        &req.scope_type,
        &req.scope_ref,
        req.display_label.as_deref(),
        &req.reason,
        req.severity.as_deref().unwrap_or("HOLD"),
        ticket_id,
        req.related_targets,
    )
    .await
}

pub async fn release_quality_hold(
    state: &AppState,
    user: &AuthUser,
    hold_id: i64,
    req: ReleaseQualityHoldRequest,
) -> AppResult<()> {
    if !user.has_perm(PERM_MEO_QUARANTINE) && !user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        return Err(AppError::Forbidden(
            "Nincs jogosultságod MEO zárolás feloldására!".into(),
        ));
    }
    let now = Utc::now().to_rfc3339();
    let note = req
        .release_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("MEO felülvizsgálat után feloldva");

    let res = sqlx::query(
        "UPDATE quality_holds
         SET status = 'RELEASED', released_by_code = ?, released_by_name = ?, release_note = ?, released_at = ?
         WHERE id = ? AND status = 'ACTIVE'",
    )
    .bind(&user.code)
    .bind(&user.full_name)
    .bind(note)
    .bind(&now)
    .bind(hold_id)
    .execute(&state.db)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Aktív zárolás nem található.".into()));
    }

    if req.release_children {
        sqlx::query(
            "UPDATE quality_holds
             SET status = 'RELEASED', released_by_code = ?, released_by_name = ?, release_note = ?, released_at = ?
             WHERE parent_hold_id = ? AND status = 'ACTIVE'",
        )
        .bind(&user.code)
        .bind(&user.full_name)
        .bind(format!("Fő zárolás (#{hold_id}) feloldásával együtt oldva: {note}"))
        .bind(&now)
        .bind(hold_id)
        .execute(&state.db)
        .await?;
    }

    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "MEO_HOLD_RELEASED",
        "quality_holds",
        &hold_id.to_string(),
        None,
        Some(format!(r#"{{"note":"{note}"}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "ALL".into(),
        action: "MEO_HOLD_UPDATED".into(),
    });
    Ok(())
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

// --- MEO ELLENŐRZÉSI KÉRÉS / BEHÍVÁS (WORKFLOW: OPEN -> CLAIMED -> COMPLETED) ---

fn row_to_meo_call(r: sqlx::sqlite::SqliteRow) -> MeoCallDto {
    let parse_dt = |s: &str| {
        DateTime::parse_from_rfc3339(s)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now())
    };
    let parse_opt_dt = |s: Option<String>| {
        s.and_then(|v| DateTime::parse_from_rfc3339(&v).ok())
            .map(|d| d.with_timezone(&Utc))
    };
    MeoCallDto {
        id: r.get("id"),
        scope_type: r.get("scope_type"),
        gyr_id: r.get("gyr_id"),
        gyr_number: r.get("gyr_number"),
        operation_id: r.get("operation_id"),
        op_number: r.get("op_number"),
        op_name: r.get("op_name"),
        item_code: r.get("item_code"),
        item_name: r.get("item_name"),
        workstation_code: r.get("workstation_code"),
        terminal_name: r.get("terminal_name"),
        priority: r.get("priority"),
        reason: r.get("reason"),
        requested_by_operator_id: r.get("requested_by_operator_id"),
        requested_by_code: r.get("requested_by_code"),
        requested_by_name: r.get("requested_by_name"),
        requested_at: parse_dt(&r.get::<String, _>("requested_at")),
        status: r.get("status"),
        claimed_by_operator_id: r.get("claimed_by_operator_id"),
        claimed_by_code: r.get("claimed_by_code"),
        claimed_by_name: r.get("claimed_by_name"),
        claimed_at: parse_opt_dt(r.get("claimed_at")),
        fai_record_id: r.get("fai_record_id"),
        resolution_status: r.get("resolution_status"),
        resolution_note: r.get("resolution_note"),
        completed_at: parse_opt_dt(r.get("completed_at")),
    }
}

pub async fn list_meo_calls(
    state: &AppState,
    status: Option<&str>,
    gyr_id: Option<&str>,
) -> AppResult<Vec<MeoCallDto>> {
    let mut sql = String::from(
        "SELECT id, scope_type, gyr_id, gyr_number, operation_id, op_number, op_name, item_code, item_name,
                workstation_code, terminal_name, priority, reason,
                requested_by_operator_id, requested_by_code, requested_by_name, requested_at,
                status, claimed_by_operator_id, claimed_by_code, claimed_by_name, claimed_at,
                fai_record_id, resolution_status, resolution_note, completed_at
         FROM meo_inspection_requests WHERE 1=1",
    );
    let mut conds = Vec::new();
    if let Some(s) = status.map(str::trim).filter(|s| !s.is_empty() && *s != "ALL") {
        if s == "ACTIVE" {
            conds.push(" AND status IN ('OPEN', 'CLAIMED')".to_string());
        } else {
            conds.push(format!(" AND status = '{}'", s.replace('\'', "''")));
        }
    }
    if let Some(g) = gyr_id.map(str::trim).filter(|s| !s.is_empty()) {
        conds.push(format!(" AND gyr_id = '{}'", g.replace('\'', "''")));
    }
    for c in conds {
        sql.push_str(&c);
    }
    sql.push_str(
        " ORDER BY
            CASE status WHEN 'OPEN' THEN 0 WHEN 'CLAIMED' THEN 1 WHEN 'COMPLETED' THEN 2 ELSE 3 END,
            CASE priority WHEN 'CRITICAL' THEN 0 WHEN 'URGENT' THEN 1 ELSE 2 END,
            id DESC
          LIMIT 250",
    );
    let rows = sqlx::query(&sql).fetch_all(&state.db).await?;
    Ok(rows.into_iter().map(row_to_meo_call).collect())
}

pub async fn create_meo_call(
    state: &AppState,
    user: &AuthUser,
    req: CreateMeoCallRequest,
) -> AppResult<MeoCallDto> {
    let reason = req.reason.trim();
    if reason.is_empty() {
        return Err(AppError::BadRequest(
            "Add meg az ellenőrzési kérés okát / megjegyzését!".into(),
        ));
    }
    let scope_type = match req.scope_type.trim().to_uppercase().as_str() {
        "WORK_ORDER" => "WORK_ORDER",
        _ => "OPERATION",
    };
    let priority = match req.priority.trim().to_uppercase().as_str() {
        "CRITICAL" => "CRITICAL",
        "URGENT" => "URGENT",
        _ => "NORMAL",
    };

    let (gyr_id, gyr_number, op_id, op_number, op_name, item_code, item_name, default_ws) =
        if let Some(oid) = req.operation_id {
            let r = sqlx::query(
                "SELECT o.id, o.gyr_id, w.gyr_number, o.op_number, o.op_name, w.item_code, COALESCE(i.name, w.item_code) AS item_name, o.workstation_code
                 FROM operations o
                 JOIN work_orders w ON w.gyr_id = o.gyr_id
                 LEFT JOIN items i ON i.code = w.item_code
                 WHERE o.id = ?",
            )
            .bind(oid)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Ismeretlen művelet a MEO kéréshez!".into()))?;
            (
                r.get::<String, _>("gyr_id"),
                r.get::<String, _>("gyr_number"),
                Some(r.get::<i64, _>("id")),
                Some(r.get::<i32, _>("op_number")),
                Some(r.get::<String, _>("op_name")),
                r.get::<String, _>("item_code"),
                r.get::<String, _>("item_name"),
                r.get::<String, _>("workstation_code"),
            )
        } else {
            let gid = req.gyr_id.trim();
            if gid.is_empty() {
                return Err(AppError::BadRequest(
                    "Válassz gyártási rendelést (GYR) vagy műveletet!".into(),
                ));
            }
            let r = sqlx::query(
                "SELECT w.gyr_id, w.gyr_number, w.item_code, COALESCE(i.name, w.item_code) AS item_name
                 FROM work_orders w
                 LEFT JOIN items i ON i.code = w.item_code
                 WHERE w.gyr_id = ? OR w.gyr_number = ?
                 LIMIT 1",
            )
            .bind(gid)
            .bind(gid)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Ismeretlen gyártási rendelés: {gid}")))?;
            let found_gid: String = r.get("gyr_id");
            let ws_fallback: Option<String> = sqlx::query_scalar(
                "SELECT workstation_code FROM operations WHERE gyr_id = ? ORDER BY op_number LIMIT 1",
            )
            .bind(&found_gid)
            .fetch_optional(&state.db)
            .await?;
            (
                found_gid,
                r.get::<String, _>("gyr_number"),
                None,
                None,
                None,
                r.get::<String, _>("item_code"),
                r.get::<String, _>("item_name"),
                ws_fallback.unwrap_or_else(|| "IRODA".into()),
            )
        };

    let ws = req
        .workstation_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_ws)
        .to_string();
    let terminal_name = req
        .terminal_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&ws)
        .to_string();
    let now = Utc::now().to_rfc3339();

    let res = sqlx::query(
        "INSERT INTO meo_inspection_requests
         (scope_type, gyr_id, gyr_number, operation_id, op_number, op_name, item_code, item_name,
          workstation_code, terminal_name, priority, reason,
          requested_by_operator_id, requested_by_code, requested_by_name, requested_at, status)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'OPEN')",
    )
    .bind(scope_type)
    .bind(&gyr_id)
    .bind(&gyr_number)
    .bind(op_id)
    .bind(op_number)
    .bind(&op_name)
    .bind(&item_code)
    .bind(&item_name)
    .bind(&ws)
    .bind(&terminal_name)
    .bind(priority)
    .bind(reason)
    .bind(user.operator_id)
    .bind(&user.code)
    .bind(&user.full_name)
    .bind(&now)
    .execute(&state.db)
    .await?;

    let id = res.last_insert_rowid();
    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "MEO_CALL_CREATED",
        "meo_inspection_requests",
        &id.to_string(),
        None,
        Some(format!(
            r#"{{"gyr":"{}","op_id":{:?},"priority":"{}","reason":{}}}"#,
            gyr_number,
            op_id,
            priority,
            serde_json::to_string(reason).unwrap_or_default()
        )),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MeoCallUpdated {
        request_id: id,
        action: "CREATED".into(),
        gyr_number: gyr_number.clone(),
        workstation_code: ws.clone(),
        priority: priority.into(),
        actor_name: user.full_name.clone(),
        status: "OPEN".into(),
    });

    get_meo_call_by_id(state, id).await
}

async fn get_meo_call_by_id(state: &AppState, id: i64) -> AppResult<MeoCallDto> {
    let row = sqlx::query(
        "SELECT id, scope_type, gyr_id, gyr_number, operation_id, op_number, op_name, item_code, item_name,
                workstation_code, terminal_name, priority, reason,
                requested_by_operator_id, requested_by_code, requested_by_name, requested_at,
                status, claimed_by_operator_id, claimed_by_code, claimed_by_name, claimed_at,
                fai_record_id, resolution_status, resolution_note, completed_at
         FROM meo_inspection_requests WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("MEO ellenőrzési kérés nem található.".into()))?;
    Ok(row_to_meo_call(row))
}

pub async fn claim_meo_call(
    state: &AppState,
    user: &AuthUser,
    id: i64,
) -> AppResult<MeoCallDto> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_MEO_INSPECT, PERM_MEO_QUARANTINE])?;
    let cur = get_meo_call_by_id(state, id).await?;
    if cur.status == "CLAIMED" {
        if cur.claimed_by_code.as_deref() == Some(user.code.as_str()) {
            return Ok(cur);
        }
        return Err(AppError::Conflict(format!(
            "Ezt a kérést már felvette: {} ({})",
            cur.claimed_by_name.as_deref().unwrap_or("MEO"),
            cur.claimed_by_code.as_deref().unwrap_or("-")
        )));
    }
    if cur.status != "OPEN" {
        return Err(AppError::BadRequest(
            "Csak nyitott MEO ellenőrzési kérés vehető fel!".into(),
        ));
    }

    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE meo_inspection_requests
         SET status = 'CLAIMED',
             claimed_by_operator_id = ?,
             claimed_by_code = ?,
             claimed_by_name = ?,
             claimed_at = ?
         WHERE id = ? AND status = 'OPEN'",
    )
    .bind(user.operator_id)
    .bind(&user.code)
    .bind(&user.full_name)
    .bind(&now)
    .bind(id)
    .execute(&state.db)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::Conflict(
            "Egy másik MEO ellenőr az imént már felvette ezt a kérést!".into(),
        ));
    }

    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "MEO_CALL_CLAIMED",
        "meo_inspection_requests",
        &id.to_string(),
        None,
        None,
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MeoCallUpdated {
        request_id: id,
        action: "CLAIMED".into(),
        gyr_number: cur.gyr_number,
        workstation_code: cur.workstation_code,
        priority: cur.priority,
        actor_name: user.full_name.clone(),
        status: "CLAIMED".into(),
    });

    get_meo_call_by_id(state, id).await
}

pub async fn release_meo_call(
    state: &AppState,
    user: &AuthUser,
    id: i64,
) -> AppResult<MeoCallDto> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_MEO_INSPECT, PERM_MEO_QUARANTINE])?;
    let cur = get_meo_call_by_id(state, id).await?;
    if cur.status != "CLAIMED" {
        return Err(AppError::BadRequest(
            "Csak felvett MEO kérés adható vissza a közös várólistára!".into(),
        ));
    }
    if cur.claimed_by_operator_id != Some(user.operator_id) && !user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        return Err(AppError::Forbidden(
            "Másik MEO ellenőr által felvett kérést csak ő vagy Admin adhat vissza!".into(),
        ));
    }

    sqlx::query(
        "UPDATE meo_inspection_requests
         SET status = 'OPEN', claimed_by_operator_id = NULL, claimed_by_code = NULL, claimed_by_name = NULL, claimed_at = NULL
         WHERE id = ?",
    )
    .bind(id)
    .execute(&state.db)
    .await?;

    state.ws_hub.broadcast(WsEvent::MeoCallUpdated {
        request_id: id,
        action: "RELEASED".into(),
        gyr_number: cur.gyr_number,
        workstation_code: cur.workstation_code,
        priority: cur.priority,
        actor_name: user.full_name.clone(),
        status: "OPEN".into(),
    });

    get_meo_call_by_id(state, id).await
}

pub async fn complete_meo_call(
    state: &AppState,
    user: &AuthUser,
    id: i64,
    req: CompleteMeoCallRequest,
) -> AppResult<MeoCallDto> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_MEO_INSPECT, PERM_MEO_QUARANTINE])?;
    let cur = get_meo_call_by_id(state, id).await?;
    if cur.status != "OPEN" && cur.status != "CLAIMED" {
        return Err(AppError::BadRequest("Ez a MEO kérés már lezárult!".into()));
    }
    let now = Utc::now().to_rfc3339();
    let res_status = match req.resolution_status.trim().to_uppercase().as_str() {
        "HOLD" => "HOLD",
        "FAILED" => "FAILED",
        _ => "PASSED",
    };
    sqlx::query(
        "UPDATE meo_inspection_requests
         SET status = 'COMPLETED',
             claimed_by_operator_id = COALESCE(claimed_by_operator_id, ?),
             claimed_by_code = COALESCE(claimed_by_code, ?),
             claimed_by_name = COALESCE(claimed_by_name, ?),
             claimed_at = COALESCE(claimed_at, ?),
             fai_record_id = COALESCE(?, fai_record_id),
             resolution_status = ?,
             resolution_note = ?,
             completed_at = ?
         WHERE id = ?",
    )
    .bind(user.operator_id)
    .bind(&user.code)
    .bind(&user.full_name)
    .bind(&now)
    .bind(req.fai_record_id)
    .bind(res_status)
    .bind(req.resolution_note.trim())
    .bind(&now)
    .bind(id)
    .execute(&state.db)
    .await?;

    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "MEO_CALL_COMPLETED",
        "meo_inspection_requests",
        &id.to_string(),
        None,
        Some(format!(r#"{{"resolution":"{}"}}"#, res_status)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::MeoCallUpdated {
        request_id: id,
        action: "COMPLETED".into(),
        gyr_number: cur.gyr_number,
        workstation_code: cur.workstation_code,
        priority: cur.priority,
        actor_name: user.full_name.clone(),
        status: "COMPLETED".into(),
    });

    get_meo_call_by_id(state, id).await
}

pub async fn cancel_meo_call(
    state: &AppState,
    user: &AuthUser,
    id: i64,
) -> AppResult<MeoCallDto> {
    let cur = get_meo_call_by_id(state, id).await?;
    if cur.status != "OPEN" && cur.status != "CLAIMED" {
        return Err(AppError::BadRequest("Már lezárt kérés nem vonható vissza!".into()));
    }
    let can = cur.requested_by_operator_id == user.operator_id
        || user.has_perm(PERM_ADMIN_FULL_SYSTEM)
        || user.has_perm(PERM_MEO_INSPECT);
    if !can {
        return Err(AppError::Forbidden(
            "Csak a kérő dolgozó, MEO ellenőr vagy Admin vonhatja vissza a kérést!".into(),
        ));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE meo_inspection_requests SET status = 'CANCELLED', completed_at = ? WHERE id = ?")
        .bind(&now)
        .bind(id)
        .execute(&state.db)
        .await?;

    state.ws_hub.broadcast(WsEvent::MeoCallUpdated {
        request_id: id,
        action: "CANCELLED".into(),
        gyr_number: cur.gyr_number,
        workstation_code: cur.workstation_code,
        priority: cur.priority,
        actor_name: user.full_name.clone(),
        status: "CANCELLED".into(),
    });

    get_meo_call_by_id(state, id).await
}
