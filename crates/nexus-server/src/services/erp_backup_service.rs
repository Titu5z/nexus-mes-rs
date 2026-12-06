use crate::audit::record_audit;
use crate::error::{AppError, AppResult};
use crate::services::csv_engine;
use crate::state::AppState;
use chrono::{DateTime, Local, Utc};
use nexus_core::models::{BackupInfoDto, ErpSyncStatusDto};
use sqlx::Row;
use std::fs;
use std::path::{Path, PathBuf};

async fn get_setting(state: &AppState, key: &str, default_val: &str) -> String {
    sqlx::query_scalar::<_, String>("SELECT value FROM system_settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_val.to_string())
}

async fn set_setting(state: &AppState, key: &str, val: &str) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO system_settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(val)
    .execute(&state.db)
    .await?;
    Ok(())
}

pub async fn run_sqlite_backup_now(
    state: &AppState,
    actor_id: Option<i64>,
    actor_code: Option<&str>,
    source_ip: &str,
) -> AppResult<BackupInfoDto> {
    let dir_str = get_setting(state, "backup_dir", "backups").await;
    let dir = PathBuf::from(&dir_str);
    fs::create_dir_all(&dir).map_err(|e| AppError::Internal(format!("Backup mappa hiba: {e}")))?;

    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let file_name = format!("mes_backup_{ts}.db");
    let dest = dir.join(&file_name);
    let dest_sql = dest.to_string_lossy().replace('\\', "/").replace('\'', "''");

    sqlx::query(&format!("VACUUM INTO '{dest_sql}'"))
        .execute(&state.db)
        .await?;

    let meta = fs::metadata(&dest).map_err(|e| AppError::Internal(e.to_string()))?;
    set_setting(state, "last_backup_at", &Utc::now().to_rfc3339()).await?;

    // Rotate backups (keep newest 10)
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut files: Vec<_> = entries
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("mes_backup_")
            })
            .collect();
        files.sort_by_key(|f| f.file_name());
        if files.len() > 10 {
            let to_del = files.len() - 10;
            for f in files.into_iter().take(to_del) {
                let _ = fs::remove_file(f.path());
            }
        }
    }

    let _ = record_audit(
        state,
        actor_id,
        actor_code,
        source_ip,
        "DB_BACKUP_CREATED",
        "system_backup",
        &file_name,
        None,
        Some(format!(r#"{{"size_bytes":{}}}"#, meta.len())),
    )
    .await;

    tracing::info!("[BACKUP] Adatbázis biztonsági mentés kész: {}", dest.display());

    Ok(BackupInfoDto {
        file_name,
        size_bytes: meta.len(),
        created_at: Utc::now().to_rfc3339(),
    })
}

pub async fn list_backups(state: &AppState) -> AppResult<Vec<BackupInfoDto>> {
    let dir_str = get_setting(state, "backup_dir", "backups").await;
    let dir = Path::new(&dir_str);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".db") {
                if let Ok(meta) = e.metadata() {
                    let mod_str = meta
                        .modified()
                        .ok()
                        .map(|m| DateTime::<Utc>::from(m).to_rfc3339())
                        .unwrap_or_default();
                    out.push(BackupInfoDto {
                        file_name: name,
                        size_bytes: meta.len(),
                        created_at: mod_str,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    Ok(out)
}

fn infer_entity_from_filename(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    for ent in csv_engine::supported_entities() {
        if lower.contains(ent) {
            return Some(ent);
        }
    }
    None
}

pub async fn get_erp_status(state: &AppState) -> AppResult<ErpSyncStatusDto> {
    let watch_enabled = get_setting(state, "erp_watch_enabled", "false").await == "true";
    let inbox_dir = get_setting(state, "erp_inbox_dir", "erp_inbox").await;
    let outbox_dir = get_setting(state, "erp_outbox_dir", "erp_outbox").await;
    let last_sync_note = sqlx::query_scalar::<_, String>(
        "SELECT value FROM system_settings WHERE key = 'erp_last_sync_note'",
    )
    .fetch_optional(&state.db)
    .await?;

    let mut pending = Vec::new();
    if Path::new(&inbox_dir).exists() {
        if let Ok(entries) = fs::read_dir(&inbox_dir) {
            for e in entries.flatten() {
                if e.path().is_file() {
                    let fname = e.file_name().to_string_lossy().to_string();
                    if fname.to_lowercase().ends_with(".csv") {
                        pending.push(fname);
                    }
                }
            }
        }
    }

    let outbox_cnt = if Path::new(&outbox_dir).exists() {
        fs::read_dir(&outbox_dir)
            .ok()
            .map(|it| it.flatten().filter(|e| e.path().is_file()).count())
            .unwrap_or(0)
    } else {
        0
    };

    Ok(ErpSyncStatusDto {
        watch_enabled,
        inbox_dir,
        outbox_dir,
        pending_inbox_files: pending,
        outbox_files_count: outbox_cnt,
        last_sync_note,
    })
}

pub async fn run_erp_watch_cycle(state: &AppState, actor_code: &str) -> AppResult<ErpSyncStatusDto> {
    let inbox_dir = get_setting(state, "erp_inbox_dir", "erp_inbox").await;
    let outbox_dir = get_setting(state, "erp_outbox_dir", "erp_outbox").await;
    let processed_dir = Path::new(&inbox_dir).join("processed");
    let _ = fs::create_dir_all(&inbox_dir);
    let _ = fs::create_dir_all(&outbox_dir);
    let _ = fs::create_dir_all(&processed_dir);

    let mut imported_files = 0usize;
    let mut imported_rows = 0usize;

    if let Ok(entries) = fs::read_dir(&inbox_dir) {
        let mut files: Vec<_> = entries
            .flatten()
            .filter(|e| {
                let low = e.file_name().to_string_lossy().to_lowercase();
                e.path().is_file() && (low.ends_with(".csv") || low.ends_with(".tsv") || low.ends_with(".txt"))
            })
            .collect();
        files.sort_by_key(|f| f.file_name());

        for entry in files {
            let fname = entry.file_name().to_string_lossy().to_string();
            let low_name = fname.to_lowercase();
            let Ok(raw_bytes) = fs::read(entry.path()) else {
                continue;
            };
            let decoded = csv_engine::decode_csv_bytes(&raw_bytes);
            let head_low = decoded.lines().next().unwrap_or("").to_lowercase();
            let is_qad_combined = low_name.starts_with("qad")
                || head_low.contains("wo_nbr")
                || head_low.contains("wo_part")
                || head_low.contains("wr_op");

            if is_qad_combined {
                match csv_engine::import_qad_combined(
                    state,
                    &decoded,
                    false,
                    0,
                    actor_code,
                    "QAD-WATCH",
                )
                .await
                {
                    Ok(res) => {
                        imported_files += 1;
                        imported_rows += res.operations_upserted;
                        let dest = processed_dir.join(format!(
                            "{}_{}",
                            Local::now().format("%Y%m%d%H%M%S"),
                            fname
                        ));
                        let _ = fs::rename(entry.path(), dest);
                        tracing::info!(
                            "[QAD-SYNC] Összevont QAD import kész: {} -> +{} művelet",
                            fname,
                            res.operations_upserted
                        );
                    }
                    Err(e) => {
                        tracing::warn!("[QAD-SYNC] Import hiba ({fname}): {e}");
                    }
                }
            } else if let Some(entity) = infer_entity_from_filename(&fname) {
                match csv_engine::import_entity(
                    state,
                    entity,
                    &decoded,
                    false,
                    0,
                    actor_code,
                    "ERP-WATCH",
                )
                .await
                {
                    Ok(res) => {
                        imported_files += 1;
                        imported_rows += res.inserted + res.updated;
                        let dest = processed_dir.join(format!(
                            "{}_{}",
                            Local::now().format("%Y%m%d%H%M%S"),
                            fname
                        ));
                        let _ = fs::rename(entry.path(), dest);
                        tracing::info!(
                            "[ERP-SYNC] Importálva: {} ({}) -> +{} / ~{}",
                            fname,
                            entity,
                            res.inserted,
                            res.updated
                        );
                    }
                    Err(e) => {
                        tracing::warn!("[ERP-SYNC] Import hiba ({fname}): {e}");
                    }
                }
            }
        }
    }

    // Export new production reports since last outbox checkpoint
    let last_rep_id: i64 = get_setting(state, "erp_outbox_last_report_id", "0")
        .await
        .parse()
        .unwrap_or(0);

    let new_reps = sqlx::query(
        "SELECT pr.id, pr.reported_at, w.gyr_id, w.gyr_number, w.item_code, o.op_number,
                pr.workstation_code, opr.code as operator_code,
                CAST(pr.good_qty AS REAL) as good_qty, CAST(pr.scrap_qty AS REAL) as scrap_qty,
                pr.net_duration_seconds, pr.report_type
         FROM production_reports pr
         JOIN operations o ON o.id = pr.operation_id
         JOIN work_orders w ON w.gyr_id = o.gyr_id
         JOIN operators opr ON opr.id = pr.operator_id
         WHERE pr.id > ?
         ORDER BY pr.id ASC",
    )
    .bind(last_rep_id)
    .fetch_all(&state.db)
    .await?;

    let mut exported_rows = 0usize;
    if !new_reps.is_empty() {
        let mut csv_out = String::from(
            "\u{FEFF}report_id;reported_at;gyr_id;gyr_number;item_code;op_number;workstation_code;operator_code;good_qty;scrap_qty;net_sec;report_type\n",
        );
        let mut max_id = last_rep_id;
        for r in &new_reps {
            let rid: i64 = r.get("id");
            if rid > max_id {
                max_id = rid;
            }
            csv_out.push_str(&format!(
                "{};{};{};{};{};{};{};{};{};{};{};{}\n",
                rid,
                r.get::<String, _>("reported_at"),
                r.get::<String, _>("gyr_id"),
                r.get::<String, _>("gyr_number"),
                r.get::<String, _>("item_code"),
                r.get::<i32, _>("op_number"),
                r.get::<String, _>("workstation_code"),
                r.get::<String, _>("operator_code"),
                r.get::<f64, _>("good_qty"),
                r.get::<f64, _>("scrap_qty"),
                r.get::<i64, _>("net_duration_seconds"),
                r.get::<String, _>("report_type"),
            ));
            exported_rows += 1;
        }
        let out_file = Path::new(&outbox_dir).join(format!(
            "qad_mes_reports_{}.csv",
            Local::now().format("%Y%m%d_%H%M%S")
        ));
        let _ = fs::write(&out_file, csv_out);
        set_setting(state, "erp_outbox_last_report_id", &max_id.to_string()).await?;
        tracing::info!(
            "[ERP-SYNC] Exportálva {} lejelentés -> {}",
            exported_rows,
            out_file.display()
        );
    }

    let note = format!(
        "{}: bejövő {} fájl ({} sor), kimenő {} riport",
        Local::now().format("%H:%M:%S"),
        imported_files,
        imported_rows,
        exported_rows
    );
    set_setting(state, "erp_last_sync_note", &note).await?;
    get_erp_status(state).await
}
