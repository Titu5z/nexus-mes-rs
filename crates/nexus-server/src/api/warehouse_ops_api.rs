use crate::audit::record_audit;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    response::Html,
    Json,
};
use chrono::{Local, Utc};
use nexus_core::models::{
    BarcodeLookupDto, CloseStocktakeRequest, CreateDailyTaskRequest, CreateStocktakeRequest,
    DailyOperatorTaskDto, DailyTasksOverviewDto, InventoryLotDto, ItemDto, ScanStocktakeRequest,
    StocktakeDetailDto, StocktakeItemDto, StocktakeSessionDto, UpdateDailyTaskRequest, WsEvent,
};
use nexus_core::permissions::{
    PERM_ADMIN_FULL_SYSTEM, PERM_INV_STOCK_MOVE, PERM_INV_STOCKTAKE,
    PERM_SHIFT_ASSIGN_DAILY_TASKS, PERM_STATS_VIEW_PLANT,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

// =========================================================================
// 1. OPCIONÁLIS NAPI MŰSZAKVEZETŐI FELADATTERV
// =========================================================================

async fn is_daily_tasks_enabled(pool: &SqlitePool) -> bool {
    sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'daily_task_plan_enabled'",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .map(|v| v != "false" && v != "0")
    .unwrap_or(true)
}

async fn resolve_plant_scope(state: &AppState, user: &AuthUser) -> AppResult<Option<String>> {
    if user.has_perm(PERM_ADMIN_FULL_SYSTEM) {
        return Ok(None);
    }
    if user.role_code == "SHIFT_LEAD" {
        let p: Option<String> = sqlx::query_scalar(
            "SELECT default_plant_code FROM operators WHERE id = ?",
        )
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
pub struct DailyTasksQuery {
    pub date: Option<String>,
    pub plant_code: Option<String>,
    pub operator_id: Option<i64>,
    pub mine: Option<bool>,
}

async fn fetch_daily_task_by_id(
    state: &AppState,
    id: i64,
) -> AppResult<Option<DailyOperatorTaskDto>> {
    let row = sqlx::query(
        "SELECT d.id, d.work_date, d.plant_code, d.operator_id,
                optr.code AS operator_code, optr.full_name_enc AS operator_name_enc,
                d.operation_id, o.gyr_id, wo.gyr_number, wo.item_code, i.name AS item_name,
                o.op_number, o.op_name, o.workstation_code,
                CAST(o.open_qty AS REAL) AS open_qty,
                CAST(o.completed_qty AS REAL) AS completed_qty,
                d.title, d.target_qty, d.notes, d.seq_order, d.status,
                d.assigned_by_code, d.assigned_by_name, d.created_at, d.updated_at
         FROM daily_operator_tasks d
         JOIN operators optr ON optr.id = d.operator_id
         LEFT JOIN operations o ON o.id = d.operation_id
         LEFT JOIN work_orders wo ON wo.gyr_id = o.gyr_id
         LEFT JOIN items i ON i.code = wo.item_code
         WHERE d.id = ?",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;

    Ok(row.map(|r| {
        let code: String = r.get("operator_code");
        let enc: String = r.get("operator_name_enc");
        let operator_name = state.vault.decrypt(&enc).unwrap_or_else(|_| code.clone());
        DailyOperatorTaskDto {
            id: r.get("id"),
            work_date: r.get("work_date"),
            plant_code: r.get("plant_code"),
            operator_id: r.get("operator_id"),
            operator_code: code,
            operator_name,
            operation_id: r.get("operation_id"),
            gyr_id: r.get("gyr_id"),
            gyr_number: r.get("gyr_number"),
            item_code: r.get("item_code"),
            item_name: r.get("item_name"),
            op_number: r.get("op_number"),
            op_name: r.get("op_name"),
            workstation_code: r.get("workstation_code"),
            open_qty: r.get("open_qty"),
            completed_qty: r.get("completed_qty"),
            title: r.get("title"),
            target_qty: r.get("target_qty"),
            notes: r.get("notes"),
            seq_order: r.get::<i64, _>("seq_order") as i32,
            status: r.get("status"),
            assigned_by_code: r.get("assigned_by_code"),
            assigned_by_name: r.get("assigned_by_name"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }
    }))
}

pub async fn list_daily_tasks(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<DailyTasksQuery>,
) -> AppResult<Json<DailyTasksOverviewDto>> {
    let enabled = is_daily_tasks_enabled(&state.db).await;
    let work_date = q
        .date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());

    let can_view_all = user
        .require_any(&[
            PERM_ADMIN_FULL_SYSTEM,
            PERM_SHIFT_ASSIGN_DAILY_TASKS,
            PERM_STATS_VIEW_PLANT,
        ])
        .is_ok();

    let forced_plant = resolve_plant_scope(&state, &user).await?;
    let plant_filter = forced_plant.or_else(|| {
        q.plant_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "ALL")
            .map(str::to_string)
    });

    let op_filter = if q.mine.unwrap_or(false) || !can_view_all {
        Some(user.operator_id)
    } else {
        q.operator_id
    };

    let mut sql = String::from(
        "SELECT d.id, d.work_date, d.plant_code, d.operator_id,
                optr.code AS operator_code, optr.full_name_enc AS operator_name_enc,
                d.operation_id, o.gyr_id, wo.gyr_number, wo.item_code, i.name AS item_name,
                o.op_number, o.op_name, o.workstation_code,
                CAST(o.open_qty AS REAL) AS open_qty,
                CAST(o.completed_qty AS REAL) AS completed_qty,
                d.title, d.target_qty, d.notes, d.seq_order, d.status,
                d.assigned_by_code, d.assigned_by_name, d.created_at, d.updated_at
         FROM daily_operator_tasks d
         JOIN operators optr ON optr.id = d.operator_id
         LEFT JOIN operations o ON o.id = d.operation_id
         LEFT JOIN work_orders wo ON wo.gyr_id = o.gyr_id
         LEFT JOIN items i ON i.code = wo.item_code
         WHERE d.work_date = ?",
    );
    if plant_filter.is_some() {
        sql.push_str(" AND d.plant_code = ?");
    }
    if op_filter.is_some() {
        sql.push_str(" AND d.operator_id = ?");
    }
    sql.push_str(" ORDER BY d.operator_id ASC, d.seq_order ASC, d.id ASC");

    let mut query = sqlx::query(&sql).bind(&work_date);
    if let Some(ref pf) = plant_filter {
        query = query.bind(pf);
    }
    if let Some(oid) = op_filter {
        query = query.bind(oid);
    }

    let rows = query.fetch_all(&state.db).await?;
    let tasks = rows
        .into_iter()
        .map(|r| {
            let code: String = r.get("operator_code");
            let enc: String = r.get("operator_name_enc");
            let operator_name = state.vault.decrypt(&enc).unwrap_or_else(|_| code.clone());
            DailyOperatorTaskDto {
                id: r.get("id"),
                work_date: r.get("work_date"),
                plant_code: r.get("plant_code"),
                operator_id: r.get("operator_id"),
                operator_code: code,
                operator_name,
                operation_id: r.get("operation_id"),
                gyr_id: r.get("gyr_id"),
                gyr_number: r.get("gyr_number"),
                item_code: r.get("item_code"),
                item_name: r.get("item_name"),
                op_number: r.get("op_number"),
                op_name: r.get("op_name"),
                workstation_code: r.get("workstation_code"),
                open_qty: r.get("open_qty"),
                completed_qty: r.get("completed_qty"),
                title: r.get("title"),
                target_qty: r.get("target_qty"),
                notes: r.get("notes"),
                seq_order: r.get::<i64, _>("seq_order") as i32,
                status: r.get("status"),
                assigned_by_code: r.get("assigned_by_code"),
                assigned_by_name: r.get("assigned_by_name"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            }
        })
        .collect();

    Ok(Json(DailyTasksOverviewDto {
        enabled,
        work_date,
        tasks,
    }))
}

pub async fn create_daily_task(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateDailyTaskRequest>,
) -> AppResult<Json<DailyOperatorTaskDto>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_SHIFT_ASSIGN_DAILY_TASKS])?;

    let target_op = sqlx::query(
        "SELECT id, code, default_plant_code FROM operators WHERE id = ?",
    )
    .bind(req.operator_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("A kiválasztott dolgozó nem található".into()))?;
    let op_default_plant: Option<String> = target_op.get("default_plant_code");

    let lead_scope = resolve_plant_scope(&state, &user).await?;
    let mut derived_title = req.title.clone().unwrap_or_default().trim().to_string();
    let mut op_plant: Option<String> = None;

    if let Some(op_id) = req.operation_id {
        let op_row = sqlx::query(
            "SELECT o.op_number, o.op_name, wo.gyr_number, w.plant_code
             FROM operations o
             JOIN work_orders wo ON wo.gyr_id = o.gyr_id
             JOIN workstations w ON w.code = o.workstation_code
             WHERE o.id = ?",
        )
        .bind(op_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("A kiválasztott művelet nem található".into()))?;
        let gyr: String = op_row.get("gyr_number");
        let onum: i32 = op_row.get("op_number");
        let onm: String = op_row.get("op_name");
        op_plant = Some(op_row.get("plant_code"));
        if derived_title.is_empty() {
            derived_title = format!("{gyr} / {onum}. {onm}");
        }
    }

    if derived_title.is_empty() {
        return Err(AppError::BadRequest(
            "Adj meg műveletet vagy feladat megnevezést!".into(),
        ));
    }

    let plant_code = lead_scope
        .clone()
        .or(req.plant_code.clone().filter(|s| !s.trim().is_empty()))
        .or(op_plant)
        .or(op_default_plant)
        .unwrap_or_else(|| "SZS".into());

    let work_date = req
        .work_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());

    let seq_order = match req.seq_order {
        Some(s) if s > 0 => s,
        _ => {
            let max_s: i64 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(seq_order), 0) FROM daily_operator_tasks WHERE work_date = ? AND operator_id = ?",
            )
            .bind(&work_date)
            .bind(req.operator_id)
            .fetch_one(&state.db)
            .await?;
            (max_s + 1) as i32
        }
    };

    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "INSERT INTO daily_operator_tasks
         (work_date, plant_code, operator_id, operation_id, title, target_qty, notes, seq_order, status, assigned_by_id, assigned_by_code, assigned_by_name, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'PENDING', ?, ?, ?, ?, ?)",
    )
    .bind(&work_date)
    .bind(&plant_code)
    .bind(req.operator_id)
    .bind(req.operation_id)
    .bind(&derived_title)
    .bind(req.target_qty.filter(|q| *q > 0.0))
    .bind(req.notes.unwrap_or_default().trim())
    .bind(seq_order)
    .bind(user.operator_id)
    .bind(&user.code)
    .bind(&user.full_name)
    .bind(&now)
    .bind(&now)
    .execute(&state.db)
    .await?;

    let id = res.last_insert_rowid();
    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "DAILY_TASK_CREATE",
        "daily_operator_tasks",
        &id.to_string(),
        None,
        Some(format!(
            r#"{{"operator_id":{},"work_date":"{work_date}","title":"{derived_title}"}}"#,
            req.operator_id
        )),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::DailyTasksUpdated {
        plant_code: plant_code.clone(),
        operator_id: req.operator_id,
        work_date: work_date.clone(),
    });

    let dto = fetch_daily_task_by_id(&state, id)
        .await?
        .ok_or_else(|| AppError::Internal("Napi feladat mentési hiba".into()))?;
    Ok(Json(dto))
}

pub async fn update_daily_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateDailyTaskRequest>,
) -> AppResult<Json<DailyOperatorTaskDto>> {
    let cur = fetch_daily_task_by_id(&state, id)
        .await?
        .ok_or_else(|| AppError::NotFound("Napi feladat nem található".into()))?;

    let is_assigner = user
        .require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_SHIFT_ASSIGN_DAILY_TASKS])
        .is_ok();
    if !is_assigner && cur.operator_id != user.operator_id {
        return Err(AppError::Forbidden(
            "Csak saját napi feladatot módosíthatsz.".into(),
        ));
    }

    let next_status = req
        .status
        .as_deref()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| matches!(s.as_str(), "PENDING" | "IN_PROGRESS" | "DONE" | "SKIPPED"))
        .unwrap_or_else(|| cur.status.clone());
    let next_seq = req.seq_order.unwrap_or(cur.seq_order);
    let next_target = req.target_qty.or(cur.target_qty);
    let next_notes = req.notes.unwrap_or_else(|| cur.notes.clone());
    let next_title = req
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| cur.title.clone());

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE daily_operator_tasks
         SET status = ?, seq_order = ?, target_qty = ?, notes = ?, title = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(&next_status)
    .bind(next_seq)
    .bind(next_target)
    .bind(&next_notes)
    .bind(&next_title)
    .bind(&now)
    .bind(id)
    .execute(&state.db)
    .await?;

    state.ws_hub.broadcast(WsEvent::DailyTasksUpdated {
        plant_code: cur.plant_code.clone(),
        operator_id: cur.operator_id,
        work_date: cur.work_date.clone(),
    });

    let updated = fetch_daily_task_by_id(&state, id)
        .await?
        .ok_or_else(|| AppError::Internal("Napi feladat olvasási hiba".into()))?;
    Ok(Json(updated))
}

pub async fn delete_daily_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_SHIFT_ASSIGN_DAILY_TASKS])?;
    let cur = fetch_daily_task_by_id(&state, id)
        .await?
        .ok_or_else(|| AppError::NotFound("Napi feladat nem található".into()))?;

    sqlx::query("DELETE FROM daily_operator_tasks WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "DAILY_TASK_DELETE",
        "daily_operator_tasks",
        &id.to_string(),
        None,
        None,
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::DailyTasksUpdated {
        plant_code: cur.plant_code,
        operator_id: cur.operator_id,
        work_date: cur.work_date,
    });
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ToggleDailyPlanBody {
    pub enabled: bool,
}

pub async fn toggle_daily_tasks_enabled(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ToggleDailyPlanBody>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_SHIFT_ASSIGN_DAILY_TASKS])?;
    sqlx::query(
        "INSERT INTO system_settings (key, value) VALUES ('daily_task_plan_enabled', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(if body.enabled { "true" } else { "false" })
    .execute(&state.db)
    .await?;

    state.ws_hub.broadcast(WsEvent::DailyTasksUpdated {
        plant_code: "ALL".into(),
        operator_id: 0,
        work_date: Local::now().format("%Y-%m-%d").to_string(),
    });
    Ok(Json(json!({ "ok": true, "enabled": body.enabled })))
}

// =========================================================================
// 2. RAKTÁRI LELTÁROZÁS & ANDROID ZEBRA VONALKÓD OLVASÓ
// =========================================================================

#[derive(Deserialize)]
pub struct LookupQuery {
    pub barcode: String,
}

/// Felismeri a `CIKKSZAM`, `CIKKSZAM|LOT|RAKTAR`, vagy `LOT_REF` vonalkódot
fn parse_warehouse_barcode(raw: &str) -> (String, Option<String>, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.contains('|') {
        let parts: Vec<&str> = trimmed.split('|').collect();
        let item = parts.first().map(|s| s.trim().to_string()).unwrap_or_default();
        let lot = parts
            .get(1)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let wh = parts
            .get(2)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        return (item, lot, wh);
    }
    (trimmed.to_string(), None, None)
}

async fn resolve_item_by_barcode(
    pool: &SqlitePool,
    raw_barcode: &str,
    hint_wh: Option<&str>,
    hint_lot: Option<&str>,
) -> AppResult<Option<(ItemDto, Option<String>, Option<String>)>> {
    let (primary, bc_lot, bc_wh) = parse_warehouse_barcode(raw_barcode);
    let eff_wh = hint_wh
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(bc_wh);
    let eff_lot = hint_lot
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(bc_lot);

    if primary.is_empty() {
        return Ok(None);
    }

    // 1. Közvetlen egyezés items.code alapján (kis/nagybetű független)
    if let Some(r) = sqlx::query(
        "SELECT code, name, unit, allow_negative_stock,
                CAST(COALESCE(min_stock_qty, 0.0) AS REAL) AS min_q,
                CAST(COALESCE((SELECT SUM(free_qty) FROM inventory_lots WHERE item_code = items.code), 0.0) AS REAL) AS free_q
         FROM items WHERE UPPER(code) = UPPER(?) LIMIT 1",
    )
    .bind(&primary)
    .fetch_optional(pool)
    .await?
    {
        return Ok(Some((
            ItemDto {
                code: r.get("code"),
                name: r.get("name"),
                unit: r.get("unit"),
                allow_negative_stock: r.get::<i64, _>("allow_negative_stock") == 1,
                total_free_stock: r.get("free_q"),
                min_stock_qty: r.get("min_q"),
            },
            eff_wh,
            eff_lot,
        )));
    }

    // 2. LOT/Sarzs vonalkód alapján keressük ki a tételt + raktárat
    if let Some(lr) = sqlx::query(
        "SELECT l.item_code, l.warehouse_code, l.lot_ref,
                i.name, i.unit, i.allow_negative_stock,
                CAST(COALESCE(i.min_stock_qty, 0.0) AS REAL) AS min_q,
                CAST(COALESCE((SELECT SUM(free_qty) FROM inventory_lots WHERE item_code = i.code), 0.0) AS REAL) AS free_q
         FROM inventory_lots l
         JOIN items i ON i.code = l.item_code
         WHERE UPPER(l.lot_ref) = UPPER(?)
         LIMIT 1",
    )
    .bind(&primary)
    .fetch_optional(pool)
    .await?
    {
        let matched_wh: String = eff_wh.unwrap_or_else(|| lr.get("warehouse_code"));
        let matched_lot: String = eff_lot.unwrap_or_else(|| lr.get("lot_ref"));
        return Ok(Some((
            ItemDto {
                code: lr.get("item_code"),
                name: lr.get("name"),
                unit: lr.get("unit"),
                allow_negative_stock: lr.get::<i64, _>("allow_negative_stock") == 1,
                total_free_stock: lr.get("free_q"),
                min_stock_qty: lr.get("min_q"),
            },
            Some(matched_wh),
            Some(matched_lot),
        )));
    }

    Ok(None)
}

pub async fn barcode_lookup(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(q): Query<LookupQuery>,
) -> AppResult<Json<BarcodeLookupDto>> {
    let resolved = resolve_item_by_barcode(&state.db, &q.barcode, None, None).await?;
    let mut lots = Vec::new();
    let mut warehouses = Vec::new();
    if let Some((ref it, _, _)) = resolved {
        let rows = sqlx::query(
            "SELECT l.id, l.item_code, i.name AS item_name, l.warehouse_code, l.lot_ref, l.free_qty
             FROM inventory_lots l
             JOIN items i ON i.code = l.item_code
             WHERE l.item_code = ?
             ORDER BY l.warehouse_code, l.lot_ref",
        )
        .bind(&it.code)
        .fetch_all(&state.db)
        .await?;
        for r in rows {
            let wh: String = r.get("warehouse_code");
            if !warehouses.contains(&wh) {
                warehouses.push(wh.clone());
            }
            lots.push(InventoryLotDto {
                id: r.get("id"),
                item_code: r.get("item_code"),
                item_name: Some(r.get("item_name")),
                warehouse_code: wh,
                lot_ref: r.get("lot_ref"),
                free_qty: r.get("free_qty"),
            });
        }
    }

    Ok(Json(BarcodeLookupDto {
        barcode: q.barcode,
        found: resolved.is_some(),
        matched_warehouse: resolved.as_ref().and_then(|x| x.1.clone()),
        matched_lot_ref: resolved.as_ref().and_then(|x| x.2.clone()),
        item: resolved.map(|x| x.0),
        lots,
        warehouses,
    }))
}

async fn fetch_stocktake_session_dto(
    pool: &SqlitePool,
    id: i64,
) -> AppResult<Option<StocktakeSessionDto>> {
    let row = sqlx::query(
        "SELECT s.id, s.code, s.title, s.warehouse_code, s.status, s.notes,
                s.created_by_code, s.created_at, s.closed_by_code, s.closed_at,
                (SELECT COUNT(*) FROM stocktake_items si WHERE si.session_id = s.id) AS total_items,
                (SELECT COUNT(*) FROM stocktake_items si WHERE si.session_id = s.id AND si.counted_qty IS NOT NULL) AS counted_items,
                (SELECT COUNT(*) FROM stocktake_items si WHERE si.session_id = s.id AND si.counted_qty IS NOT NULL AND ABS(si.counted_qty - si.expected_qty) > 0.0001) AS discrepancy_items
         FROM stocktake_sessions s WHERE s.id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| StocktakeSessionDto {
        id: r.get("id"),
        code: r.get("code"),
        title: r.get("title"),
        warehouse_code: r.get("warehouse_code"),
        status: r.get("status"),
        notes: r.get("notes"),
        created_by_code: r.get("created_by_code"),
        created_at: r.get("created_at"),
        closed_by_code: r.get("closed_by_code"),
        closed_at: r.get("closed_at"),
        total_items: r.get("total_items"),
        counted_items: r.get("counted_items"),
        discrepancy_items: r.get("discrepancy_items"),
    }))
}

pub async fn list_stocktakes(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<StocktakeSessionDto>>> {
    let rows = sqlx::query(
        "SELECT s.id, s.code, s.title, s.warehouse_code, s.status, s.notes,
                s.created_by_code, s.created_at, s.closed_by_code, s.closed_at,
                (SELECT COUNT(*) FROM stocktake_items si WHERE si.session_id = s.id) AS total_items,
                (SELECT COUNT(*) FROM stocktake_items si WHERE si.session_id = s.id AND si.counted_qty IS NOT NULL) AS counted_items,
                (SELECT COUNT(*) FROM stocktake_items si WHERE si.session_id = s.id AND si.counted_qty IS NOT NULL AND ABS(si.counted_qty - si.expected_qty) > 0.0001) AS discrepancy_items
         FROM stocktake_sessions s
         ORDER BY CASE WHEN s.status = 'OPEN' THEN 0 ELSE 1 END, s.id DESC",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| StocktakeSessionDto {
                id: r.get("id"),
                code: r.get("code"),
                title: r.get("title"),
                warehouse_code: r.get("warehouse_code"),
                status: r.get("status"),
                notes: r.get("notes"),
                created_by_code: r.get("created_by_code"),
                created_at: r.get("created_at"),
                closed_by_code: r.get("closed_by_code"),
                closed_at: r.get("closed_at"),
                total_items: r.get("total_items"),
                counted_items: r.get("counted_items"),
                discrepancy_items: r.get("discrepancy_items"),
            })
            .collect(),
    ))
}

pub async fn create_stocktake(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateStocktakeRequest>,
) -> AppResult<Json<StocktakeSessionDto>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_INV_STOCKTAKE,
        PERM_INV_STOCK_MOVE,
    ])?;

    let title = req.title.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest("Add meg a leltár megnevezését!".into()));
    }
    let wh_filter = req
        .warehouse_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "ALL")
        .map(str::to_string);

    let count_today: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stocktake_sessions")
        .fetch_one(&state.db)
        .await?;
    let code = format!(
        "LELT-{}-{:02}",
        Local::now().format("%Y%m%d"),
        count_today + 1
    );
    let now = Utc::now().to_rfc3339();

    let mut tx = state.db.begin().await?;
    let res = sqlx::query(
        "INSERT INTO stocktake_sessions (code, title, warehouse_code, status, notes, created_by_code, created_at)
         VALUES (?, ?, ?, 'OPEN', ?, ?, ?)",
    )
    .bind(&code)
    .bind(title)
    .bind(wh_filter.as_deref())
    .bind(req.notes.unwrap_or_default().trim())
    .bind(&user.code)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    let sid = res.last_insert_rowid();

    if req.preload_lots {
        let lots = if let Some(ref wh) = wh_filter {
            sqlx::query(
                "SELECT item_code, warehouse_code, lot_ref, free_qty FROM inventory_lots WHERE warehouse_code = ?",
            )
            .bind(wh)
            .fetch_all(&mut *tx)
            .await?
        } else {
            sqlx::query("SELECT item_code, warehouse_code, lot_ref, free_qty FROM inventory_lots")
                .fetch_all(&mut *tx)
                .await?
        };
        for l in lots {
            let ic: String = l.get("item_code");
            let whc: String = l.get("warehouse_code");
            let lr: String = l.get("lot_ref");
            let fq: f64 = l.get("free_qty");
            sqlx::query(
                "INSERT OR IGNORE INTO stocktake_items (session_id, item_code, warehouse_code, lot_ref, expected_qty)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(sid)
            .bind(&ic)
            .bind(&whc)
            .bind(&lr)
            .bind(fq)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "STOCKTAKE_CREATE",
        "stocktake_sessions",
        &sid.to_string(),
        None,
        Some(format!(r#"{{"code":"{code}","title":"{title}"}}"#)),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::StocktakeUpdated {
        session_id: sid,
        action: "CREATED".into(),
    });

    let dto = fetch_stocktake_session_dto(&state.db, sid)
        .await?
        .ok_or_else(|| AppError::Internal("Leltár olvasási hiba".into()))?;
    Ok(Json(dto))
}

pub async fn get_stocktake_detail(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<StocktakeDetailDto>> {
    let session = fetch_stocktake_session_dto(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("A leltár munkamenet nem található".into()))?;

    let rows = sqlx::query(
        "SELECT si.id, si.session_id, si.item_code, COALESCE(i.name, si.item_code) AS item_name,
                COALESCE(i.unit, 'db') AS unit, si.warehouse_code, si.lot_ref,
                CAST(si.expected_qty AS REAL) AS expected_qty,
                si.counted_qty, si.last_scanned_at, si.last_scanned_by, si.scanner_device
         FROM stocktake_items si
         LEFT JOIN items i ON i.code = si.item_code
         WHERE si.session_id = ?
         ORDER BY CASE WHEN si.counted_qty IS NULL THEN 0 ELSE 1 END, si.item_code, si.warehouse_code, si.lot_ref",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;

    let items = rows
        .into_iter()
        .map(|r| {
            let expected: f64 = r.get("expected_qty");
            let counted: Option<f64> = r.get("counted_qty");
            let variance = counted.map(|c| ((c - expected) * 100.0).round() / 100.0);
            StocktakeItemDto {
                id: r.get("id"),
                session_id: r.get("session_id"),
                item_code: r.get("item_code"),
                item_name: r.get("item_name"),
                unit: r.get("unit"),
                warehouse_code: r.get("warehouse_code"),
                lot_ref: r.get("lot_ref"),
                expected_qty: expected,
                counted_qty: counted,
                variance_qty: variance,
                last_scanned_at: r.get("last_scanned_at"),
                last_scanned_by: r.get("last_scanned_by"),
                scanner_device: r.get("scanner_device"),
            }
        })
        .collect();

    Ok(Json(StocktakeDetailDto { session, items }))
}

pub async fn scan_stocktake(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<i64>,
    Json(req): Json<ScanStocktakeRequest>,
) -> AppResult<Json<StocktakeItemDto>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_INV_STOCKTAKE,
        PERM_INV_STOCK_MOVE,
    ])?;

    let sess = fetch_stocktake_session_dto(&state.db, session_id)
        .await?
        .ok_or_else(|| AppError::NotFound("A leltár munkamenet nem található".into()))?;
    if sess.status != "OPEN" {
        return Err(AppError::Conflict(
            "Ez a leltár már le van zárva, nem módosítható.".into(),
        ));
    }

    let resolved = resolve_item_by_barcode(
        &state.db,
        &req.barcode_or_item,
        req.warehouse_code.as_deref(),
        req.lot_ref.as_deref(),
    )
    .await?;

    let (item_code, item_name, unit, parsed_wh, parsed_lot) = match resolved {
        Some((it, wh, lot)) => (it.code, it.name, it.unit, wh, lot),
        None => {
            return Err(AppError::NotFound(format!(
                "Ismeretlen cikkszám vagy LOT vonalkód: '{}'",
                req.barcode_or_item.trim()
            )));
        }
    };

    let eff_wh = parsed_wh
        .or_else(|| sess.warehouse_code.clone())
        .unwrap_or_else(|| "KULSO-RAKT".into());

    // Ha nem volt megadva LOT, próbáljuk az első létező LOT-ot abban a raktárban, különben '0'
    let eff_lot = match parsed_lot {
        Some(l) => l,
        None => sqlx::query_scalar::<_, String>(
            "SELECT lot_ref FROM inventory_lots WHERE item_code = ? AND warehouse_code = ? ORDER BY free_qty DESC LIMIT 1",
        )
        .bind(&item_code)
        .bind(&eff_wh)
        .fetch_optional(&state.db)
        .await?
        .unwrap_or_else(|| "0".into()),
    };

    let expected_qty: f64 = sqlx::query_scalar::<_, f64>(
        "SELECT CAST(COALESCE(free_qty, 0.0) AS REAL) FROM inventory_lots WHERE item_code = ? AND warehouse_code = ? AND lot_ref = ?",
    )
    .bind(&item_code)
    .bind(&eff_wh)
    .bind(&eff_lot)
    .fetch_optional(&state.db)
    .await?
    .unwrap_or(0.0);

    let mode = req
        .mode
        .as_deref()
        .map(|s| s.trim().to_uppercase())
        .unwrap_or_else(|| "ADD".into());
    let now = Utc::now().to_rfc3339();
    let device = req
        .scanner_device
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Desktop");

    if mode == "SET" {
        sqlx::query(
            "INSERT INTO stocktake_items
             (session_id, item_code, warehouse_code, lot_ref, expected_qty, counted_qty, last_scanned_at, last_scanned_by, scanner_device)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(session_id, item_code, warehouse_code, lot_ref) DO UPDATE SET
               counted_qty = excluded.counted_qty,
               last_scanned_at = excluded.last_scanned_at,
               last_scanned_by = excluded.last_scanned_by,
               scanner_device = excluded.scanner_device",
        )
        .bind(session_id)
        .bind(&item_code)
        .bind(&eff_wh)
        .bind(&eff_lot)
        .bind(expected_qty)
        .bind(req.qty.max(0.0))
        .bind(&now)
        .bind(&user.code)
        .bind(device)
        .execute(&state.db)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO stocktake_items
             (session_id, item_code, warehouse_code, lot_ref, expected_qty, counted_qty, last_scanned_at, last_scanned_by, scanner_device)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(session_id, item_code, warehouse_code, lot_ref) DO UPDATE SET
               counted_qty = MAX(0.0, COALESCE(stocktake_items.counted_qty, 0.0) + excluded.counted_qty),
               last_scanned_at = excluded.last_scanned_at,
               last_scanned_by = excluded.last_scanned_by,
               scanner_device = excluded.scanner_device",
        )
        .bind(session_id)
        .bind(&item_code)
        .bind(&eff_wh)
        .bind(&eff_lot)
        .bind(expected_qty)
        .bind(req.qty)
        .bind(&now)
        .bind(&user.code)
        .bind(device)
        .execute(&state.db)
        .await?;
    }

    let r = sqlx::query(
        "SELECT id, CAST(expected_qty AS REAL) AS expected_qty, counted_qty, last_scanned_at, last_scanned_by, scanner_device
         FROM stocktake_items WHERE session_id = ? AND item_code = ? AND warehouse_code = ? AND lot_ref = ?",
    )
    .bind(session_id)
    .bind(&item_code)
    .bind(&eff_wh)
    .bind(&eff_lot)
    .fetch_one(&state.db)
    .await?;

    let exp: f64 = r.get("expected_qty");
    let cnt: Option<f64> = r.get("counted_qty");
    state.ws_hub.broadcast(WsEvent::StocktakeUpdated {
        session_id,
        action: "SCANNED".into(),
    });

    Ok(Json(StocktakeItemDto {
        id: r.get("id"),
        session_id,
        item_code,
        item_name,
        unit,
        warehouse_code: eff_wh,
        lot_ref: eff_lot,
        expected_qty: exp,
        counted_qty: cnt,
        variance_qty: cnt.map(|c| ((c - exp) * 100.0).round() / 100.0),
        last_scanned_at: r.get("last_scanned_at"),
        last_scanned_by: r.get("last_scanned_by"),
        scanner_device: r.get("scanner_device"),
    }))
}

pub async fn close_stocktake(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<i64>,
    Json(req): Json<CloseStocktakeRequest>,
) -> AppResult<Json<Value>> {
    user.require_any(&[
        PERM_ADMIN_FULL_SYSTEM,
        PERM_INV_STOCKTAKE,
        PERM_INV_STOCK_MOVE,
    ])?;

    let sess = fetch_stocktake_session_dto(&state.db, session_id)
        .await?
        .ok_or_else(|| AppError::NotFound("A leltár nem található".into()))?;
    if sess.status != "OPEN" {
        return Err(AppError::Conflict("Ez a leltár már le lett zárva.".into()));
    }

    let now = Utc::now().to_rfc3339();
    let mut adjustments_applied: i64 = 0;

    let mut tx = state.db.begin().await?;
    if req.apply_adjustments {
        let rows = sqlx::query(
            "SELECT item_code, warehouse_code, lot_ref, CAST(expected_qty AS REAL) AS expected_qty, counted_qty
             FROM stocktake_items WHERE session_id = ? AND counted_qty IS NOT NULL",
        )
        .bind(session_id)
        .fetch_all(&mut *tx)
        .await?;

        for r in rows {
            let ic: String = r.get("item_code");
            let wh: String = r.get("warehouse_code");
            let lr: String = r.get("lot_ref");
            let exp: f64 = r.get("expected_qty");
            let cnt: f64 = r.get("counted_qty");
            let diff = ((cnt - exp) * 1000.0).round() / 1000.0;
            if diff.abs() > 0.0001 {
                sqlx::query(
                    "INSERT INTO inventory_lots (item_code, warehouse_code, lot_ref, free_qty)
                     VALUES (?, ?, ?, ?)
                     ON CONFLICT(item_code, warehouse_code, lot_ref) DO UPDATE SET free_qty = excluded.free_qty",
                )
                .bind(&ic)
                .bind(&wh)
                .bind(&lr)
                .bind(cnt)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO inventory_movements (item_code, from_warehouse, to_warehouse, lot_ref, qty, movement_type, reference_id, actor_code, created_at)
                     VALUES (?, ?, ?, ?, ?, 'STOCKTAKE_ADJ', ?, ?, ?)",
                )
                .bind(&ic)
                .bind(if diff < 0.0 { Some(wh.as_str()) } else { None })
                .bind(if diff >= 0.0 { Some(wh.as_str()) } else { None })
                .bind(&lr)
                .bind(diff)
                .bind(&sess.code)
                .bind(&user.code)
                .bind(&now)
                .execute(&mut *tx)
                .await?;

                adjustments_applied += 1;
            }
        }
    }

    sqlx::query(
        "UPDATE stocktake_sessions SET status = 'CLOSED', closed_by_code = ?, closed_at = ? WHERE id = ?",
    )
    .bind(&user.code)
    .bind(&now)
    .bind(session_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    record_audit(
        &state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "STOCKTAKE_CLOSE",
        "stocktake_sessions",
        &session_id.to_string(),
        None,
        Some(format!(
            r#"{{"code":"{}","apply_adjustments":{},"adjustments":{adjustments_applied}}}"#,
            sess.code, req.apply_adjustments
        )),
    )
    .await?;

    state.ws_hub.broadcast(WsEvent::StocktakeUpdated {
        session_id,
        action: "CLOSED".into(),
    });
    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "RAKT".into(),
        action: "STOCKTAKE_CLOSED".into(),
    });

    Ok(Json(json!({
        "ok": true,
        "adjustments_applied": adjustments_applied
    })))
}

pub async fn delete_stocktake(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<i64>,
) -> AppResult<Json<Value>> {
    user.require_any(&[PERM_ADMIN_FULL_SYSTEM, PERM_INV_STOCKTAKE])?;
    sqlx::query("DELETE FROM stocktake_sessions WHERE id = ?")
        .bind(session_id)
        .execute(&state.db)
        .await?;
    state.ws_hub.broadcast(WsEvent::StocktakeUpdated {
        session_id,
        action: "DELETED".into(),
    });
    Ok(Json(json!({ "ok": true })))
}

/// Beépített Android Zebra Chrome / Enterprise Browser mobil felület (`GET /scanner` vagy `GET /zebra`)
pub async fn zebra_scanner_page() -> Html<&'static str> {
    Html(include_str!("../assets/zebra_scanner.html"))
}
