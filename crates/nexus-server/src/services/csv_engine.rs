use crate::audit::record_audit;
use crate::auth::hash_secret;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use encoding_rs::WINDOWS_1250;
use nexus_core::crypto::CryptoVault;
use nexus_core::models::{CsvErrorItem, CsvImportResult, QadImportResultDto};
use sqlx::Row;
use std::collections::HashMap;

pub fn supported_entities() -> &'static [&'static str] {
    &[
        "plants",
        "workstations",
        "operators",
        "items",
        "work_orders",
        "operations",
        "bom_components",
        "inventory_lots",
        "downtime_reasons",
        "scrap_reasons",
        "attendance_logs",
    ]
}

pub fn template_for(entity: &str) -> AppResult<String> {
    let body = match entity {
        "plants" => "code;name;active\nAE;Áramellátó Egység;1\n",
        "workstations" => "code;name;plant_code;hall_code;flow_x;flow_y;allow_parallel_jobs;active\nTESZT;Szabványossági Próbapad;SZS;CSARNOK-FO;320;240;0;1\n",
        "operators" => "code;full_name;rfid_card_uid;wage_grade;password_or_pin;role_code;default_plant_code;active\nkg-99;Teszt János;RFID-KG99;OP2;1234;OPERATOR;SZS;1\n",
        "items" => "code;name;unit\nVSZ-KSZ-999B;Minta Elosztószekrény 400V;db\n",
        "work_orders" => "gyr_id;gyr_number;item_code;ordered_qty;due_date;status;radan_sent\n4109001;VS-2026-9001;VSZ-KSZ-600A;50;2026-12-22;R;1\n",
        "operations" => "gyr_id;op_number;op_name;workstation_code;machine_code;is_key_op;std_time_sec_per_unit;planned_setup_sec;open_qty;status;notes\n4109001;10;DIN-sín & kábeltartó szerelés;SZS;SZS-SZ-01;1;45;180;50;R;CSV importált művelet\n",
        "bom_components" => "gyr_id;op_number;component_item_code;qty_per_unit\n4109001;10;VRE-CU-10X40;1.2\n",
        "inventory_lots" => "item_code;warehouse_code;lot_ref;free_qty\nVTE-MOD-DIN32;KULSO-RAKT;LOT-2026-09;200\n",
        "downtime_reasons" => "code;description;category;is_planned;active\nT1;Szerszámcsere;Átszerelés;1;1\n",
        "scrap_reasons" => "code;description;category;active\nS9;Egyéb minőségi hiba;Minőség;1\n",
        "attendance_logs" => "operator_code;shift_code;clock_in_at;clock_out_at;total_seconds;status\n",
        _ => return Err(AppError::BadRequest(format!("Ismeretlen CSV entitás: {entity}"))),
    };
    Ok(format!("\u{FEFF}{body}"))
}

pub fn decode_csv_bytes(raw: &[u8]) -> String {
    let bytes = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
    if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_string()
    } else {
        let (cow, _, _) = WINDOWS_1250.decode(bytes);
        cow.into_owned()
    }
}

pub fn detect_delimiter(sample: &str) -> u8 {
    let tab = sample.matches('\t').count();
    let semi = sample.matches(';').count();
    let comma = sample.matches(',').count();
    if tab > semi && tab > comma {
        b'\t'
    } else if semi >= comma {
        b';'
    } else {
        b','
    }
}

pub async fn export_entity(state: &AppState, entity: &str) -> AppResult<String> {
    let mut out = String::from("\u{FEFF}");
    match entity {
        "plants" => {
            out.push_str("code;name;active\n");
            let rows = sqlx::query("SELECT code, name, active FROM plants ORDER BY code")
                .fetch_all(&state.db)
                .await?;
            for r in rows {
                out.push_str(&format!(
                    "{};{};{}\n",
                    r.get::<String, _>("code"),
                    r.get::<String, _>("name"),
                    r.get::<i64, _>("active")
                ));
            }
        }
        "workstations" => {
            out.push_str("code;name;plant_code;hall_code;flow_x;flow_y;allow_parallel_jobs;active\n");
            let rows = sqlx::query("SELECT code, name, plant_code, hall_code, flow_x, flow_y, allow_parallel_jobs, active FROM workstations ORDER BY code")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!(
                    "{};{};{};{};{};{};{};{}\n",
                    r.get::<String, _>("code"),
                    r.get::<String, _>("name"),
                    r.get::<String, _>("plant_code"),
                    r.get::<Option<String>, _>("hall_code").unwrap_or_default(),
                    r.get::<i32, _>("flow_x"),
                    r.get::<i32, _>("flow_y"),
                    r.get::<i64, _>("allow_parallel_jobs"),
                    r.get::<i64, _>("active")
                ));
            }
        }
        "operators" => {
            out.push_str("code;full_name;rfid_card_uid;wage_grade;role_code;default_plant_code;active\n");
            let rows = sqlx::query("SELECT code, full_name_enc, rfid_enc, wage_grade_enc, role_code, default_plant_code, active FROM operators ORDER BY code")
                .fetch_all(&state.db).await?;
            for r in rows {
                let name = state.vault.decrypt(&r.get::<String, _>("full_name_enc")).unwrap_or_default();
                let rfid = r.get::<Option<String>, _>("rfid_enc").and_then(|e| state.vault.decrypt(&e).ok()).unwrap_or_default();
                let grade = r.get::<Option<String>, _>("wage_grade_enc").and_then(|e| state.vault.decrypt(&e).ok()).unwrap_or_default();
                out.push_str(&format!(
                    "{};{};{};{};{};{};{}\n",
                    r.get::<String, _>("code"),
                    name,
                    rfid,
                    grade,
                    r.get::<String, _>("role_code"),
                    r.get::<Option<String>, _>("default_plant_code").unwrap_or_default(),
                    r.get::<i64, _>("active")
                ));
            }
        }
        "items" => {
            out.push_str("code;name;unit\n");
            let rows = sqlx::query("SELECT code, name, unit FROM items ORDER BY code")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!("{};{};{}\n", r.get::<String, _>("code"), r.get::<String, _>("name"), r.get::<String, _>("unit")));
            }
        }
        "work_orders" => {
            out.push_str("gyr_id;gyr_number;item_code;ordered_qty;due_date;status;radan_sent\n");
            let rows = sqlx::query("SELECT gyr_id, gyr_number, item_code, ordered_qty, due_date, status, radan_sent FROM work_orders ORDER BY due_date")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!(
                    "{};{};{};{};{};{};{}\n",
                    r.get::<String, _>("gyr_id"),
                    r.get::<String, _>("gyr_number"),
                    r.get::<String, _>("item_code"),
                    r.get::<f64, _>("ordered_qty"),
                    r.get::<String, _>("due_date"),
                    r.get::<String, _>("status"),
                    r.get::<i64, _>("radan_sent")
                ));
            }
        }
        "operations" => {
            out.push_str("gyr_id;op_number;op_name;workstation_code;machine_code;is_key_op;std_time_sec_per_unit;planned_setup_sec;open_qty;completed_qty;scrap_qty;status;notes\n");
            let rows = sqlx::query("SELECT gyr_id, op_number, op_name, workstation_code, machine_code, is_key_op, std_time_sec_per_unit, planned_setup_sec, open_qty, completed_qty, scrap_qty, status, notes FROM operations ORDER BY gyr_id, op_number")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!(
                    "{};{};{};{};{};{};{};{};{};{};{};{};{}\n",
                    r.get::<String, _>("gyr_id"),
                    r.get::<i32, _>("op_number"),
                    r.get::<String, _>("op_name"),
                    r.get::<String, _>("workstation_code"),
                    r.get::<Option<String>, _>("machine_code").unwrap_or_default(),
                    r.get::<i64, _>("is_key_op"),
                    r.get::<f64, _>("std_time_sec_per_unit"),
                    r.get::<f64, _>("planned_setup_sec"),
                    r.get::<f64, _>("open_qty"),
                    r.get::<f64, _>("completed_qty"),
                    r.get::<f64, _>("scrap_qty"),
                    r.get::<String, _>("status"),
                    r.get::<Option<String>, _>("notes").unwrap_or_default().replace(';', ",")
                ));
            }
        }
        "bom_components" => {
            out.push_str("gyr_id;op_number;component_item_code;qty_per_unit\n");
            let rows = sqlx::query("SELECT gyr_id, op_number, component_item_code, qty_per_unit FROM bom_components ORDER BY gyr_id, op_number")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!("{};{};{};{}\n", r.get::<String, _>("gyr_id"), r.get::<i32, _>("op_number"), r.get::<String, _>("component_item_code"), r.get::<f64, _>("qty_per_unit")));
            }
        }
        "inventory_lots" => {
            out.push_str("item_code;warehouse_code;lot_ref;free_qty\n");
            let rows = sqlx::query("SELECT item_code, warehouse_code, lot_ref, free_qty FROM inventory_lots ORDER BY item_code, warehouse_code")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!("{};{};{};{}\n", r.get::<String, _>("item_code"), r.get::<String, _>("warehouse_code"), r.get::<String, _>("lot_ref"), r.get::<f64, _>("free_qty")));
            }
        }
        "downtime_reasons" => {
            out.push_str("code;description;category;is_planned;active\n");
            let rows = sqlx::query("SELECT code, description, category, is_planned, active FROM downtime_reasons ORDER BY code")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!("{};{};{};{};{}\n", r.get::<String, _>("code"), r.get::<String, _>("description"), r.get::<String, _>("category"), r.get::<i64, _>("is_planned"), r.get::<i64, _>("active")));
            }
        }
        "scrap_reasons" => {
            out.push_str("code;description;category;active\n");
            let rows = sqlx::query("SELECT code, description, category, active FROM scrap_reasons ORDER BY code")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!("{};{};{};{}\n", r.get::<String, _>("code"), r.get::<String, _>("description"), r.get::<String, _>("category"), r.get::<i64, _>("active")));
            }
        }
        "attendance_logs" => {
            out.push_str("operator_code;shift_code;clock_in_at;clock_out_at;total_seconds;status;close_reason\n");
            let rows = sqlx::query("SELECT o.code, a.shift_code, a.clock_in_at, a.clock_out_at, a.total_seconds, a.status, a.close_reason FROM attendance_logs a JOIN operators o ON o.id = a.operator_id ORDER BY a.id DESC LIMIT 1000")
                .fetch_all(&state.db).await?;
            for r in rows {
                out.push_str(&format!(
                    "{};{};{};{};{};{};{}\n",
                    r.get::<String, _>("code"),
                    r.get::<String, _>("shift_code"),
                    r.get::<String, _>("clock_in_at"),
                    r.get::<Option<String>, _>("clock_out_at").unwrap_or_default(),
                    r.get::<i64, _>("total_seconds"),
                    r.get::<String, _>("status"),
                    r.get::<Option<String>, _>("close_reason").unwrap_or_default()
                ));
            }
        }
        _ => return Err(AppError::BadRequest(format!("Ismeretlen export entitás: {entity}"))),
    }
    Ok(out)
}

pub async fn import_entity(
    state: &AppState,
    entity: &str,
    raw_csv: &str,
    dry_run: bool,
    actor_id: i64,
    actor_code: &str,
    source_ip: &str,
) -> AppResult<CsvImportResult> {
    let cleaned = raw_csv.strip_prefix('\u{FEFF}').unwrap_or(raw_csv);
    let delimiter = detect_delimiter(&cleaned.chars().take(2048).collect::<String>());
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(cleaned.as_bytes());

    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| AppError::BadRequest(format!("CSV fejléc hiba: {e}")))?
        .iter()
        .map(|s| s.trim().to_string())
        .collect();

    let mut rows_maps: Vec<(usize, HashMap<String, String>)> = Vec::new();
    let mut errors: Vec<CsvErrorItem> = Vec::new();

    for (idx, rec_res) in rdr.records().enumerate() {
        let line = idx + 2;
        match rec_res {
            Ok(rec) => {
                let mut map = HashMap::new();
                for (i, h) in headers.iter().enumerate() {
                    if !h.is_empty() {
                        map.insert(h.clone(), rec.get(i).unwrap_or("").trim().to_string());
                    }
                }
                if map.values().all(|v| v.is_empty()) {
                    continue;
                }
                rows_maps.push((line, map));
            }
            Err(e) => errors.push(CsvErrorItem {
                line,
                message: format!("CSV feldolgozási hiba: {e}"),
            }),
        }
    }

    let total_rows = rows_maps.len() + errors.len();

    // Validate required fields per entity before DB transaction
    for (line, map) in &rows_maps {
        if let Err(msg) = validate_row(entity, map) {
            errors.push(CsvErrorItem { line: *line, message: msg });
        }
    }

    let valid_rows = total_rows.saturating_sub(errors.len());
    if dry_run || !errors.is_empty() {
        return Ok(CsvImportResult {
            entity: entity.to_string(),
            dry_run,
            total_rows,
            valid_rows,
            inserted: 0,
            updated: 0,
            errors: errors.into_iter().take(50).collect(),
        });
    }

    let mut inserted = 0usize;
    let mut updated = 0usize;
    let mut tx = state.db.begin().await?;

    for (_, m) in rows_maps {
        let was_update = upsert_row(&mut tx, state, entity, &m).await?;
        if was_update {
            updated += 1;
        } else {
            inserted += 1;
        }
    }
    tx.commit().await?;

    record_audit(
        state,
        Some(actor_id),
        Some(actor_code),
        source_ip,
        "CSV_IMPORT",
        entity,
        "bulk",
        None,
        Some(format!(r#"{{"inserted":{inserted},"updated":{updated}}}"#)),
    )
    .await?;

    Ok(CsvImportResult {
        entity: entity.to_string(),
        dry_run: false,
        total_rows,
        valid_rows,
        inserted,
        updated,
        errors: Vec::new(),
    })
}

fn req_field<'a>(m: &'a HashMap<String, String>, k: &str) -> Result<&'a str, String> {
    m.get(k)
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Hiányzó kötelező mező: '{k}'"))
}

fn parse_bool_int(m: &HashMap<String, String>, k: &str, default: i64) -> i64 {
    match m.get(k).map(|s| s.to_lowercase()).as_deref() {
        Some("1") | Some("true") | Some("i") | Some("igen") | Some("yes") => 1,
        Some("0") | Some("false") | Some("n") | Some("nem") | Some("no") => 0,
        _ => default,
    }
}

fn validate_row(entity: &str, m: &HashMap<String, String>) -> Result<(), String> {
    match entity {
        "plants" => {
            req_field(m, "code")?;
            req_field(m, "name")?;
        }
        "workstations" => {
            req_field(m, "code")?;
            req_field(m, "name")?;
            req_field(m, "plant_code")?;
        }
        "operators" => {
            req_field(m, "code")?;
            req_field(m, "full_name")?;
            req_field(m, "role_code")?;
        }
        "items" => {
            req_field(m, "code")?;
            req_field(m, "name")?;
        }
        "work_orders" => {
            req_field(m, "gyr_id")?;
            req_field(m, "gyr_number")?;
            req_field(m, "item_code")?;
            req_field(m, "ordered_qty")?
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "Érvénytelen ordered_qty szám".to_string())?;
            req_field(m, "due_date")?;
        }
        "operations" => {
            req_field(m, "gyr_id")?;
            req_field(m, "op_number")?
                .parse::<i32>()
                .map_err(|_| "Érvénytelen op_number egész szám".to_string())?;
            req_field(m, "op_name")?;
            req_field(m, "workstation_code")?;
            req_field(m, "open_qty")?
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "Érvénytelen open_qty szám".to_string())?;
        }
        "bom_components" => {
            req_field(m, "gyr_id")?;
            req_field(m, "component_item_code")?;
            req_field(m, "qty_per_unit")?
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "Érvénytelen qty_per_unit szám".to_string())?;
        }
        "inventory_lots" => {
            req_field(m, "item_code")?;
            req_field(m, "warehouse_code")?;
            req_field(m, "lot_ref")?;
            req_field(m, "free_qty")?
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "Érvénytelen free_qty szám".to_string())?;
        }
        "downtime_reasons" => {
            req_field(m, "code")?;
            req_field(m, "description")?;
        }
        "scrap_reasons" => {
            req_field(m, "code")?;
            req_field(m, "description")?;
        }
        _ => return Err(format!("Nem importálható entitás: {entity}")),
    }
    Ok(())
}

async fn upsert_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    state: &AppState,
    entity: &str,
    m: &HashMap<String, String>,
) -> AppResult<bool> {
    match entity {
        "plants" => {
            let code = &m["code"];
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plants WHERE code = ?")
                .bind(code).fetch_one(&mut **tx).await?;
            sqlx::query(
                "INSERT INTO plants (code, name, active) VALUES (?, ?, ?)
                 ON CONFLICT(code) DO UPDATE SET name = excluded.name, active = excluded.active",
            )
            .bind(code)
            .bind(&m["name"])
            .bind(parse_bool_int(m, "active", 1))
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        "workstations" => {
            let code = &m["code"];
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM workstations WHERE code = ?")
                .bind(code).fetch_one(&mut **tx).await?;
            let fx = m.get("flow_x").and_then(|v| v.parse::<i32>().ok()).unwrap_or(100);
            let fy = m.get("flow_y").and_then(|v| v.parse::<i32>().ok()).unwrap_or(100);
            let hall = m.get("hall_code").filter(|s| !s.is_empty()).cloned();
            sqlx::query(
                "INSERT INTO workstations (code, name, plant_code, hall_code, flow_x, flow_y, allow_parallel_jobs, active)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(code) DO UPDATE SET name = excluded.name, plant_code = excluded.plant_code,
                 hall_code = excluded.hall_code, flow_x = excluded.flow_x, flow_y = excluded.flow_y,
                 allow_parallel_jobs = excluded.allow_parallel_jobs, active = excluded.active",
            )
            .bind(code)
            .bind(&m["name"])
            .bind(&m["plant_code"])
            .bind(hall)
            .bind(fx)
            .bind(fy)
            .bind(parse_bool_int(m, "allow_parallel_jobs", 0))
            .bind(parse_bool_int(m, "active", 1))
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        "operators" => {
            let code = &m["code"];
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operators WHERE code = ?")
                .bind(code).fetch_one(&mut **tx).await?;
            let name_enc = state.vault.encrypt(&m["full_name"]).map_err(AppError::Internal)?;
            let rfid_plain = m.get("rfid_card_uid").filter(|s| !s.is_empty());
            let rfid_enc = rfid_plain.map(|r| state.vault.encrypt(r)).transpose().map_err(AppError::Internal)?;
            let rfid_idx = rfid_plain.map(|r| CryptoVault::blind_index(r));
            let grade_enc = m.get("wage_grade").filter(|s| !s.is_empty()).map(|g| state.vault.encrypt(g)).transpose().map_err(AppError::Internal)?;
            let pass_raw = m.get("password_or_pin").filter(|s| !s.is_empty()).map(|s| s.as_str()).unwrap_or("1234");
            let pass_hash = hash_secret(pass_raw).map_err(AppError::Internal)?;
            let plant = m.get("default_plant_code").filter(|s| !s.is_empty()).cloned();
            let active = parse_bool_int(m, "active", 1);

            if exists > 0 {
                sqlx::query(
                    "UPDATE operators SET full_name_enc = ?, rfid_enc = COALESCE(?, rfid_enc), rfid_blind_idx = COALESCE(?, rfid_blind_idx),
                     wage_grade_enc = COALESCE(?, wage_grade_enc), role_code = ?, default_plant_code = ?, active = ? WHERE code = ?",
                )
                .bind(name_enc).bind(rfid_enc).bind(rfid_idx).bind(grade_enc)
                .bind(&m["role_code"]).bind(plant).bind(active).bind(code)
                .execute(&mut **tx).await?;
            } else {
                sqlx::query(
                    "INSERT INTO operators (code, full_name_enc, rfid_enc, rfid_blind_idx, wage_grade_enc, password_hash, pin_hash, role_code, default_plant_code, active)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(code).bind(name_enc).bind(rfid_enc).bind(rfid_idx).bind(grade_enc)
                .bind(&pass_hash).bind(&pass_hash).bind(&m["role_code"]).bind(plant).bind(active)
                .execute(&mut **tx).await?;
            }
            Ok(exists > 0)
        }
        "items" => {
            let code = &m["code"];
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE code = ?")
                .bind(code).fetch_one(&mut **tx).await?;
            let unit = m.get("unit").filter(|s| !s.is_empty()).map(|s| s.as_str()).unwrap_or("db");
            sqlx::query(
                "INSERT INTO items (code, name, unit) VALUES (?, ?, ?)
                 ON CONFLICT(code) DO UPDATE SET name = excluded.name, unit = excluded.unit",
            )
            .bind(code).bind(&m["name"]).bind(unit)
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        "work_orders" => {
            let gyr_id = &m["gyr_id"];
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM work_orders WHERE gyr_id = ?")
                .bind(gyr_id).fetch_one(&mut **tx).await?;
            let qty: f64 = m["ordered_qty"].replace(',', ".").parse().unwrap_or(1.0);
            let status = m.get("status").filter(|s| !s.is_empty()).map(|s| s.as_str()).unwrap_or("R");
            let radan = parse_bool_int(m, "radan_sent", 0);
            sqlx::query(
                "INSERT INTO work_orders (gyr_id, gyr_number, item_code, ordered_qty, due_date, status, radan_sent)
                 VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(gyr_id) DO UPDATE SET gyr_number = excluded.gyr_number, item_code = excluded.item_code,
                 ordered_qty = excluded.ordered_qty, due_date = excluded.due_date, status = excluded.status, radan_sent = excluded.radan_sent",
            )
            .bind(gyr_id).bind(&m["gyr_number"]).bind(&m["item_code"]).bind(qty).bind(&m["due_date"]).bind(status).bind(radan)
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        "operations" => {
            let gyr_id = &m["gyr_id"];
            let op_num: i32 = m["op_number"].parse().unwrap_or(10);
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operations WHERE gyr_id = ? AND op_number = ?")
                .bind(gyr_id).bind(op_num).fetch_one(&mut **tx).await?;
            let open_qty: f64 = m["open_qty"].replace(',', ".").parse().unwrap_or(0.0);
            let std_t: f64 = m.get("std_time_sec_per_unit").and_then(|v| v.replace(',', ".").parse().ok()).unwrap_or(60.0);
            let setup_t: f64 = m.get("planned_setup_sec").and_then(|v| v.replace(',', ".").parse().ok()).unwrap_or(0.0);
            let mach = m.get("machine_code").filter(|s| !s.is_empty()).cloned();
            let notes = m.get("notes").filter(|s| !s.is_empty()).cloned();
            let status = m.get("status").filter(|s| !s.is_empty()).map(|s| s.as_str()).unwrap_or("R");
            sqlx::query(
                "INSERT INTO operations (gyr_id, op_number, op_name, workstation_code, machine_code, is_key_op, std_time_sec_per_unit, planned_setup_sec, open_qty, status, notes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(gyr_id, op_number) DO UPDATE SET op_name = excluded.op_name, workstation_code = excluded.workstation_code,
                 machine_code = excluded.machine_code, is_key_op = excluded.is_key_op, std_time_sec_per_unit = excluded.std_time_sec_per_unit,
                 planned_setup_sec = excluded.planned_setup_sec, open_qty = excluded.open_qty, status = excluded.status, notes = excluded.notes",
            )
            .bind(gyr_id).bind(op_num).bind(&m["op_name"]).bind(&m["workstation_code"]).bind(mach)
            .bind(parse_bool_int(m, "is_key_op", 0)).bind(std_t).bind(setup_t).bind(open_qty).bind(status).bind(notes)
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        "bom_components" => {
            let gyr_id = &m["gyr_id"];
            let op_num: i32 = m.get("op_number").and_then(|v| v.parse().ok()).unwrap_or(10);
            let comp = &m["component_item_code"];
            let qty: f64 = m["qty_per_unit"].replace(',', ".").parse().unwrap_or(1.0);
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bom_components WHERE gyr_id = ? AND op_number = ? AND component_item_code = ?")
                .bind(gyr_id).bind(op_num).bind(comp).fetch_one(&mut **tx).await?;
            if exists > 0 {
                sqlx::query("UPDATE bom_components SET qty_per_unit = ? WHERE gyr_id = ? AND op_number = ? AND component_item_code = ?")
                    .bind(qty).bind(gyr_id).bind(op_num).bind(comp).execute(&mut **tx).await?;
            } else {
                sqlx::query("INSERT INTO bom_components (gyr_id, op_number, component_item_code, qty_per_unit) VALUES (?, ?, ?, ?)")
                    .bind(gyr_id).bind(op_num).bind(comp).bind(qty).execute(&mut **tx).await?;
            }
            Ok(exists > 0)
        }
        "inventory_lots" => {
            let item = &m["item_code"];
            let wh = &m["warehouse_code"];
            let lot = &m["lot_ref"];
            let free: f64 = m["free_qty"].replace(',', ".").parse().unwrap_or(0.0);
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM inventory_lots WHERE item_code = ? AND warehouse_code = ? AND lot_ref = ?")
                .bind(item).bind(wh).bind(lot).fetch_one(&mut **tx).await?;
            sqlx::query(
                "INSERT INTO inventory_lots (item_code, warehouse_code, lot_ref, free_qty) VALUES (?, ?, ?, ?)
                 ON CONFLICT(item_code, warehouse_code, lot_ref) DO UPDATE SET free_qty = excluded.free_qty",
            )
            .bind(item).bind(wh).bind(lot).bind(free)
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        "downtime_reasons" => {
            let code = &m["code"];
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM downtime_reasons WHERE code = ?")
                .bind(code).fetch_one(&mut **tx).await?;
            let cat = m.get("category").filter(|s| !s.is_empty()).map(|s| s.as_str()).unwrap_or("Egyéb");
            sqlx::query(
                "INSERT INTO downtime_reasons (code, description, category, is_planned, active) VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(code) DO UPDATE SET description = excluded.description, category = excluded.category, is_planned = excluded.is_planned, active = excluded.active",
            )
            .bind(code).bind(&m["description"]).bind(cat).bind(parse_bool_int(m, "is_planned", 0)).bind(parse_bool_int(m, "active", 1))
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        "scrap_reasons" => {
            let code = &m["code"];
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM scrap_reasons WHERE code = ?")
                .bind(code).fetch_one(&mut **tx).await?;
            let cat = m.get("category").filter(|s| !s.is_empty()).map(|s| s.as_str()).unwrap_or("Minőség");
            sqlx::query(
                "INSERT INTO scrap_reasons (code, description, category, active) VALUES (?, ?, ?, ?)
                 ON CONFLICT(code) DO UPDATE SET description = excluded.description, category = excluded.category, active = excluded.active",
            )
            .bind(code).bind(&m["description"]).bind(cat).bind(parse_bool_int(m, "active", 1))
            .execute(&mut **tx).await?;
            Ok(exists > 0)
        }
        _ => Err(AppError::BadRequest(format!("Nem támogatott entitás: {entity}"))),
    }
}

fn qad_pick<'a>(m: &'a HashMap<String, String>, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(v) = m.get(*k).map(String::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            return Some(v);
        }
    }
    None
}

fn normalize_ws_alias(raw: &str) -> String {
    let up = raw.trim().to_uppercase();
    match up.as_str() {
        "SZS" | "SZEKRENYSZERELES" | "SZEKRÉNYSZERELÉS" | "SZEKRENY" => "SZS".into(),
        "AE" | "ARAMELLATO" | "ÁRAMELLÁTÓ" | "ÁRAMELLÁTÓ EGYSÉG" => "AE".into(),
        "KSZ" | "KABELSZERELES" | "KÁBELSZERELÉS" | "KABEL" => "KSZ".into(),
        "VB" | "VEZERLOBLOKK" | "VEZÉRLŐBLOKK" => "VB".into(),
        "SGY" | "SINRENDSZER" | "SÍNRENDSZER" | "SÍNRENDSZER GYÁRTÁS" => "SGY".into(),
        "VTE" | "VEDELMI" | "VÉDELMI TESZTELŐ" => "VTE".into(),
        "CSO" | "CSOMAGOLO" | "CSOMAGOLÓ" | "RAKLAP" => "CSO".into(),
        "TMK" | "KARBANTARTAS" | "KARBANTARTÁS" => "TMK".into(),
        "IRODA" => "IRODA".into(),
        "KULSO-RAKT" | "KÜLSŐ RAKTÁR" | "KULSO" | "RAKT" => "KULSO-RAKT".into(),
        _ => up,
    }
}

/// Rugalmas QAD / ERP összevont importáló (`items` + `work_orders` + `operations` egyetlen fájlból,
/// pontosvessző / tabulátor / vessző elválasztóval, magyar és QAD mezőnevek támogatásával).
pub async fn import_qad_combined(
    state: &AppState,
    raw_text: &str,
    dry_run: bool,
    actor_id: i64,
    actor_code: &str,
    source_ip: &str,
) -> AppResult<QadImportResultDto> {
    let first_line = raw_text.lines().next().unwrap_or("");
    let delim = detect_delimiter(first_line);
    let delim_lbl = match delim {
        b'\t' => "TAB (\\t)",
        b',' => "Vessző (,)",
        _ => "Pontosvessző (;)",
    }
    .to_string();

    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delim)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(raw_text.as_bytes());

    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| AppError::BadRequest(format!("QAD fejléc hiba: {e}")))?
        .iter()
        .map(|h| h.trim().trim_start_matches('\u{FEFF}').to_lowercase())
        .collect();

    let known_ws: Vec<String> = sqlx::query_scalar("SELECT code FROM workstations WHERE active = 1")
        .fetch_all(&state.db)
        .await?;

    let mut total_rows = 0usize;
    let mut valid_rows = 0usize;
    let mut items_upserted = 0usize;
    let mut work_orders_upserted = 0usize;
    let mut operations_upserted = 0usize;
    let mut errors = Vec::new();
    let mut tx = state.db.begin().await?;

    for (idx, rec_res) in rdr.records().enumerate() {
        let line_no = idx + 2;
        total_rows += 1;
        let rec = match rec_res {
            Ok(r) => r,
            Err(e) => {
                errors.push(CsvErrorItem {
                    line: line_no,
                    message: format!("Olvasási hiba: {e}"),
                });
                continue;
            }
        };

        let mut map = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            map.insert(h.clone(), rec.get(i).unwrap_or("").trim().to_string());
        }

        let Some(gyr_id) = qad_pick(&map, &["gyr_id", "wo_lot", "wo_id", "rendeles_id", "gyr_szam", "gyr_number", "wo_nbr"]) else {
            errors.push(CsvErrorItem {
                line: line_no,
                message: "Hiányzik a GYR azonosító (gyr_id / wo_lot / wo_nbr)".into(),
            });
            continue;
        };
        let gyr_number = qad_pick(&map, &["gyr_number", "wo_nbr", "gyr", "gyr_szam"]).unwrap_or(gyr_id);
        let Some(item_code) = qad_pick(&map, &["item_code", "wo_part", "part", "cikkszam", "tetelkod"]) else {
            errors.push(CsvErrorItem {
                line: line_no,
                message: "Hiányzik a cikkszám (item_code / wo_part / cikkszam)".into(),
            });
            continue;
        };
        let item_name = qad_pick(&map, &["item_name", "pt_desc1", "megnevezes", "nev"]).unwrap_or(item_code);
        let unit = qad_pick(&map, &["unit", "pt_um", "me", "egyseg"]).unwrap_or("db");
        let ordered_qty: f64 = qad_pick(&map, &["ordered_qty", "wo_qty_ord", "qty_ord", "mennyiseg", "rendelt_db"])
            .and_then(|v| v.replace(',', ".").parse().ok())
            .unwrap_or(1.0);
        let due_date = qad_pick(&map, &["due_date", "wo_due_date", "hatarido", "teljesitesi_hatarido"])
            .unwrap_or("2026-12-31");
        let wo_status = qad_pick(&map, &["wo_status", "status", "rendeles_statusz"]).unwrap_or("R");

        let op_num: i32 = qad_pick(&map, &["op_number", "wr_op", "op", "muvelet_szam"])
            .and_then(|v| v.parse().ok())
            .unwrap_or(10);
        let op_name = qad_pick(&map, &["op_name", "wr_desc", "muvelet", "muvelet_nev"]).unwrap_or("Gyártási művelet");
        let raw_ws = qad_pick(&map, &["workstation_code", "wr_wkctr", "uzem", "munkahely"]).unwrap_or("SZS");
        let ws_code = normalize_ws_alias(raw_ws);
        if !known_ws.iter().any(|w| w == &ws_code) {
            errors.push(CsvErrorItem {
                line: line_no,
                message: format!("Ismeretlen munkahely/üzemrész kód: {ws_code} (eredeti: {raw_ws})"),
            });
            continue;
        }
        let mach = qad_pick(&map, &["machine_code", "wr_mch", "gep"]);
        let std_t: f64 = qad_pick(&map, &["std_time_sec_per_unit", "wr_run", "norma_mp", "takt_mp"])
            .and_then(|v| v.replace(',', ".").parse().ok())
            .unwrap_or(60.0);
        let setup_t: f64 = qad_pick(&map, &["planned_setup_sec", "wr_setup", "atszereles_mp"])
            .and_then(|v| v.replace(',', ".").parse().ok())
            .unwrap_or(180.0);
        let open_qty: f64 = qad_pick(&map, &["open_qty", "nyitott_db"])
            .and_then(|v| v.replace(',', ".").parse().ok())
            .unwrap_or(ordered_qty);
        let notes = qad_pick(&map, &["notes", "megjegyzes"]);
        let priority_rank: i32 = qad_pick(&map, &["priority_rank", "prioritas"])
            .and_then(|v| v.parse().ok())
            .unwrap_or(100);
        let is_urgent = matches!(
            qad_pick(&map, &["is_urgent", "surgos"]).unwrap_or("0").to_lowercase().as_str(),
            "1" | "true" | "igen" | "yes"
        );

        valid_rows += 1;
        if !dry_run {
            sqlx::query(
                "INSERT INTO items (code, name, unit) VALUES (?, ?, ?)
                 ON CONFLICT(code) DO UPDATE SET name = COALESCE(NULLIF(excluded.name, excluded.code), items.name), unit = excluded.unit",
            )
            .bind(item_code)
            .bind(item_name)
            .bind(unit)
            .execute(&mut *tx)
            .await?;
            items_upserted += 1;

            sqlx::query(
                "INSERT INTO work_orders (gyr_id, gyr_number, item_code, ordered_qty, due_date, status, radan_sent)
                 VALUES (?, ?, ?, ?, ?, ?, 0)
                 ON CONFLICT(gyr_id) DO UPDATE SET gyr_number = excluded.gyr_number, item_code = excluded.item_code,
                 ordered_qty = excluded.ordered_qty, due_date = excluded.due_date, status = excluded.status",
            )
            .bind(gyr_id)
            .bind(gyr_number)
            .bind(item_code)
            .bind(ordered_qty)
            .bind(due_date)
            .bind(wo_status)
            .execute(&mut *tx)
            .await?;
            work_orders_upserted += 1;

            sqlx::query(
                "INSERT INTO operations (gyr_id, op_number, op_name, workstation_code, machine_code, is_key_op, std_time_sec_per_unit, planned_setup_sec, open_qty, status, notes, priority_rank, is_urgent)
                 VALUES (?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(gyr_id, op_number) DO UPDATE SET op_name = excluded.op_name, workstation_code = excluded.workstation_code,
                 machine_code = COALESCE(excluded.machine_code, operations.machine_code),
                 std_time_sec_per_unit = excluded.std_time_sec_per_unit, planned_setup_sec = excluded.planned_setup_sec,
                 open_qty = excluded.open_qty, notes = COALESCE(excluded.notes, operations.notes),
                 priority_rank = excluded.priority_rank, is_urgent = excluded.is_urgent",
            )
            .bind(gyr_id)
            .bind(op_num)
            .bind(op_name)
            .bind(&ws_code)
            .bind(mach)
            .bind(std_t)
            .bind(setup_t)
            .bind(open_qty)
            .bind(wo_status)
            .bind(notes)
            .bind(priority_rank)
            .bind(if is_urgent { 1 } else { 0 })
            .execute(&mut *tx)
            .await?;
            operations_upserted += 1;
        }
    }

    if dry_run {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
        record_audit(
            state,
            Some(actor_id),
            Some(actor_code),
            source_ip,
            "QAD_COMBINED_IMPORT",
            "operations",
            "qad_batch",
            None,
            Some(format!(
                r#"{{"items":{items_upserted},"wo":{work_orders_upserted},"ops":{operations_upserted}}}"#
            )),
        )
        .await?;
        state.ws_hub.broadcast(nexus_core::models::WsEvent::MesUpdated {
            workstation_code: "*".into(),
            action: "QAD_IMPORTED".into(),
        });
    }

    Ok(QadImportResultDto {
        dry_run,
        delimiter_detected: delim_lbl,
        total_rows,
        valid_rows,
        items_upserted,
        work_orders_upserted,
        operations_upserted,
        errors,
    })
}
