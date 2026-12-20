use crate::auth::hash_secret;
use crate::config::AppConfig;
use chrono::{Duration, Utc};
use nexus_core::crypto::CryptoVault;
use nexus_core::permissions::default_roles;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::fs;
use std::path::Path;
use std::str::FromStr;

pub async fn init_db(config: &AppConfig, vault: &CryptoVault) -> anyhow::Result<SqlitePool> {
    if let Some(db_path) = config
        .server
        .database_url
        .strip_prefix("sqlite://")
        .and_then(|s| s.split('?').next())
    {
        if let Some(parent) = Path::new(db_path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
    }

    let opts = SqliteConnectOptions::from_str(&config.server.database_url)?
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
        .busy_timeout(std::time::Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(16)
        .connect_with(opts)
        .await?;

    let schema = include_str!("../migrations/001_initial_schema.sql");
    sqlx::raw_sql(schema).execute(&pool).await?;

    // Safe forward migrations for existing databases
    let _ = sqlx::query("ALTER TABLE operators ADD COLUMN custom_permissions_json TEXT NOT NULL DEFAULT '[]'")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE items ADD COLUMN allow_negative_stock INTEGER NOT NULL DEFAULT 0")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE plants ADD COLUMN flow_x INTEGER NOT NULL DEFAULT 220")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE plants ADD COLUMN flow_y INTEGER NOT NULL DEFAULT 180")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE halls ADD COLUMN flow_x INTEGER NOT NULL DEFAULT 320")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE halls ADD COLUMN flow_y INTEGER NOT NULL DEFAULT 220")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE operators ADD COLUMN qr_token TEXT")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE workstations ADD COLUMN require_competency INTEGER NOT NULL DEFAULT 0")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE downtime_logs ADD COLUMN approval_status TEXT NOT NULL DEFAULT 'PENDING'")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE downtime_logs ADD COLUMN approved_by TEXT NULL")
        .execute(&pool)
        .await;
    let _ = sqlx::query(
        "CREATE TABLE IF NOT EXISTS terminals (
            client_instance_id TEXT PRIMARY KEY,
            custom_name TEXT NULL,
            ip_address TEXT NOT NULL DEFAULT '',
            device_info TEXT NOT NULL DEFAULT '',
            workstation_code TEXT NULL,
            last_operator_code TEXT NULL,
            last_operator_name TEXT NULL,
            last_seen_at TEXT NOT NULL,
            first_seen_at TEXT NOT NULL
        )",
    )
    .execute(&pool)
    .await;
    let _ = sqlx::query(
        "CREATE TABLE IF NOT EXISTS processed_client_events (
            event_id TEXT PRIMARY KEY,
            response_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        )",
    )
    .execute(&pool)
    .await;
    let _ = sqlx::query(
        "CREATE TABLE IF NOT EXISTS floor_map_elements (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kind TEXT NOT NULL,
            label TEXT NOT NULL DEFAULT '',
            x REAL NOT NULL,
            y REAL NOT NULL,
            x2 REAL NOT NULL DEFAULT 0,
            y2 REAL NOT NULL DEFAULT 0,
            w REAL NOT NULL DEFAULT 100,
            h REAL NOT NULL DEFAULT 60,
            rotation_deg REAL NOT NULL DEFAULT 0,
            color_hex TEXT NOT NULL DEFAULT '#38BDF8',
            stroke_width REAL NOT NULL DEFAULT 2.0,
            linked_code TEXT NULL,
            layer_order INTEGER NOT NULL DEFAULT 0
        )",
    )
    .execute(&pool)
    .await;
    for ddl in [
        "ALTER TABLE fai_records ADD COLUMN inspection_kind TEXT NOT NULL DEFAULT 'FIRST_ARTICLE'",
        "ALTER TABLE fai_records ADD COLUMN sample_qty REAL NOT NULL DEFAULT 1.0",
        "ALTER TABLE fai_records ADD COLUMN defect_qty REAL NOT NULL DEFAULT 0.0",
        "ALTER TABLE fai_records ADD COLUMN ticket_id INTEGER NULL",
        "ALTER TABLE fai_records ADD COLUMN hold_id INTEGER NULL",
    ] {
        let _ = sqlx::query(ddl).execute(&pool).await;
    }
    let _ = sqlx::query(
        "CREATE TABLE IF NOT EXISTS quality_holds (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            scope_type TEXT NOT NULL,
            scope_ref TEXT NOT NULL,
            display_label TEXT NOT NULL DEFAULT '',
            reason TEXT NOT NULL,
            severity TEXT NOT NULL DEFAULT 'HOLD',
            parent_hold_id INTEGER NULL,
            related_ticket_id INTEGER NULL,
            status TEXT NOT NULL DEFAULT 'ACTIVE',
            created_by_code TEXT NOT NULL,
            created_by_name TEXT NOT NULL,
            created_at TEXT NOT NULL,
            released_by_code TEXT NULL,
            released_by_name TEXT NULL,
            release_note TEXT NULL,
            released_at TEXT NULL
        )",
    )
    .execute(&pool)
    .await;
    let _ = sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_quality_holds_active ON quality_holds(status, scope_type, scope_ref)",
    )
    .execute(&pool)
    .await;
    for ddl in [
        "ALTER TABLE operations ADD COLUMN priority_rank INTEGER NOT NULL DEFAULT 100",
        "ALTER TABLE operations ADD COLUMN is_urgent INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE items ADD COLUMN min_stock_qty REAL NOT NULL DEFAULT 0.0",
    ] {
        let _ = sqlx::query(ddl).execute(&pool).await;
    }
    for tbl in [
        "CREATE TABLE IF NOT EXISTS meo_spec_points (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            item_code TEXT NOT NULL REFERENCES items(code),
            op_number INTEGER NULL,
            param_name TEXT NOT NULL,
            nominal_val REAL NOT NULL,
            min_val REAL NOT NULL,
            max_val REAL NOT NULL,
            unit TEXT NOT NULL DEFAULT 'mm'
        )",
        "CREATE TABLE IF NOT EXISTS meo_measurements (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            fai_record_id INTEGER NOT NULL REFERENCES fai_records(id) ON DELETE CASCADE,
            param_name TEXT NOT NULL,
            nominal_val REAL NOT NULL,
            min_val REAL NOT NULL,
            max_val REAL NOT NULL,
            measured_val REAL NOT NULL,
            unit TEXT NOT NULL DEFAULT 'mm',
            in_tolerance INTEGER NOT NULL DEFAULT 1
        )",
        "CREATE TABLE IF NOT EXISTS shift_handovers (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            shift_code TEXT NOT NULL,
            plant_code TEXT NULL,
            from_operator_code TEXT NOT NULL,
            from_operator_name TEXT NOT NULL,
            summary_json TEXT NOT NULL,
            notes TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'PENDING_ACCEPT',
            handed_over_at TEXT NOT NULL,
            accepted_by_code TEXT NULL,
            accepted_by_name TEXT NULL,
            accepted_at TEXT NULL
        )",
        "CREATE TABLE IF NOT EXISTS pm_schedules (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            machine_code TEXT NOT NULL,
            workstation_code TEXT NOT NULL,
            title TEXT NOT NULL,
            interval_type TEXT NOT NULL DEFAULT 'DAYS',
            interval_value INTEGER NOT NULL DEFAULT 7,
            last_done_cycles INTEGER NOT NULL DEFAULT 0,
            last_done_at TEXT NULL,
            next_due_cycles INTEGER NOT NULL DEFAULT 1000,
            next_due_date TEXT NULL,
            active INTEGER NOT NULL DEFAULT 1
        )",
        "CREATE TABLE IF NOT EXISTS meo_inspection_requests (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            scope_type TEXT NOT NULL DEFAULT 'OPERATION',
            gyr_id TEXT NOT NULL,
            gyr_number TEXT NOT NULL,
            operation_id INTEGER NULL,
            op_number INTEGER NULL,
            op_name TEXT NULL,
            item_code TEXT NOT NULL,
            item_name TEXT NOT NULL DEFAULT '',
            workstation_code TEXT NOT NULL,
            terminal_name TEXT NOT NULL DEFAULT '',
            priority TEXT NOT NULL DEFAULT 'NORMAL',
            reason TEXT NOT NULL,
            requested_by_operator_id INTEGER NOT NULL,
            requested_by_code TEXT NOT NULL,
            requested_by_name TEXT NOT NULL,
            requested_at TEXT NOT NULL DEFAULT (datetime('now')),
            status TEXT NOT NULL DEFAULT 'OPEN',
            claimed_by_operator_id INTEGER NULL,
            claimed_by_code TEXT NULL,
            claimed_by_name TEXT NULL,
            claimed_at TEXT NULL,
            fai_record_id INTEGER NULL,
            resolution_status TEXT NULL,
            resolution_note TEXT NULL,
            completed_at TEXT NULL
        )",
        "CREATE TABLE IF NOT EXISTS daily_operator_tasks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            work_date TEXT NOT NULL,
            plant_code TEXT NOT NULL,
            operator_id INTEGER NOT NULL REFERENCES operators(id) ON DELETE CASCADE,
            operation_id INTEGER NULL REFERENCES operations(id) ON DELETE SET NULL,
            title TEXT NOT NULL,
            target_qty REAL NULL,
            notes TEXT NOT NULL DEFAULT '',
            seq_order INTEGER NOT NULL DEFAULT 1,
            status TEXT NOT NULL DEFAULT 'PENDING',
            assigned_by_id INTEGER NOT NULL,
            assigned_by_code TEXT NOT NULL,
            assigned_by_name TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        )",
        "CREATE TABLE IF NOT EXISTS stocktake_sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            code TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            warehouse_code TEXT NULL,
            status TEXT NOT NULL DEFAULT 'OPEN',
            notes TEXT NOT NULL DEFAULT '',
            created_by_code TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            closed_by_code TEXT NULL,
            closed_at TEXT NULL
        )",
        "CREATE TABLE IF NOT EXISTS stocktake_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id INTEGER NOT NULL REFERENCES stocktake_sessions(id) ON DELETE CASCADE,
            item_code TEXT NOT NULL,
            warehouse_code TEXT NOT NULL,
            lot_ref TEXT NOT NULL DEFAULT '0',
            expected_qty REAL NOT NULL DEFAULT 0.0,
            counted_qty REAL NULL,
            last_scanned_at TEXT NULL,
            last_scanned_by TEXT NULL,
            scanner_device TEXT NULL,
            UNIQUE(session_id, item_code, warehouse_code, lot_ref)
        )",
    ] {
        let _ = sqlx::query(tbl).execute(&pool).await;
    }

    upgrade_legacy_demo_topology_if_untouched(&pool).await?;
    seed_if_empty(&pool, config, vault).await?;
    ensure_core_seed_integrity(&pool, vault).await?;
    ensure_demo_production_and_reasons(&pool, config, vault).await?;
    ensure_new_settings_defaults(&pool).await?;
    ensure_operator_qr_tokens(&pool).await?;
    Ok(pool)
}

async fn ensure_core_seed_integrity(pool: &SqlitePool, vault: &CryptoVault) -> anyhow::Result<()> {
    // Mindig biztosítsuk, hogy az alap szerepkörök (beleértve TMK és OFFICE) létezzenek
    for (code, name, perms) in default_roles() {
        let perms_json = serde_json::to_string(&perms)?;
        sqlx::query("INSERT OR IGNORE INTO roles (code, name, permissions_json) VALUES (?, ?, ?)")
            .bind(code)
            .bind(name)
            .bind(perms_json)
            .execute(pool)
            .await?;
    }

    // TMK és IRODA üzemek/munkahelyek pótlása meglévő adatbázisban is
    for (code, name, fx, fy) in [
        ("TMK", "TMK Karbantartó Üzem", 540, 290),
        ("IRODA", "Iroda & Vezetőség", 740, 120),
    ] {
        sqlx::query(
            "INSERT OR IGNORE INTO plants (code, name, flow_x, flow_y, active) VALUES (?, ?, ?, ?, 1)",
        )
        .bind(code)
        .bind(name)
        .bind(fx)
        .bind(fy)
        .execute(pool)
        .await?;
    }
    sqlx::query(
        "INSERT OR IGNORE INTO halls (code, name, plant_code, flow_x, flow_y, active)
         VALUES ('CSARNOK-IRODA', 'Irodaépület & Vezetőség', 'IRODA', 740, 190, 1)",
    )
    .execute(pool)
    .await?;

    for (code, name, plant, hall, fx, fy, par, comp) in [
        ("TMK", "TMK Karbantartás", "TMK", "CSARNOK-FO", 540, 355, 1, 0),
        ("IRODA", "Iroda", "IRODA", "CSARNOK-IRODA", 740, 260, 1, 0),
    ] {
        sqlx::query(
            "INSERT OR IGNORE INTO workstations (code, name, plant_code, hall_code, flow_x, flow_y, allow_parallel_jobs, require_competency, active)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1)",
        )
        .bind(code)
        .bind(name)
        .bind(plant)
        .bind(hall)
        .bind(fx)
        .bind(fy)
        .bind(par)
        .bind(comp)
        .execute(pool)
        .await?;
    }
    sqlx::query(
        "INSERT OR IGNORE INTO machines (code, name, workstation_code, status, active)
         VALUES ('TMK-G01', 'TMK Diagnosztikai & Szerelőpad', 'TMK', 'IDLE', 1)",
    )
    .execute(pool)
    .await?;

    let op_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operators")
        .fetch_one(pool)
        .await?;
    let tmk_seeded: Option<String> = sqlx::query_scalar(
        "SELECT value FROM system_settings WHERE key = 'v32_tmk_iroda_seeded'",
    )
    .fetch_optional(pool)
    .await?;

    if op_cnt == 0 || tmk_seeded.as_deref() != Some("1") {
        let seed_users = [
            ("admin", "Rendszer Adminisztrátor", "RFID-ADMIN", "M5", "admin123", "0000", "ADMIN", "IRODA"),
            ("vezeto", "Kovács Gábor (Műszakvezető)", "RFID-VEZ01", "M4", "vezeto123", "1111", "SHIFT_LEAD", "SZS"),
            ("kg-78", "László Viktor Titusz", "RFID-KG78", "OP3", "1234", "7878", "OPERATOR", "SZS"),
            ("kg-51", "Nagy István", "RFID-KG51", "OP2", "1234", "5151", "OPERATOR", "AE"),
            ("tervezo", "Tóth Eszter (Technológus)", "RFID-TERV", "T1", "terv123", "2222", "PLANNER", "IRODA"),
            ("raktar", "Szabó Béla (Raktáros)", "RFID-RAK1", "R1", "rak123", "3333", "WAREHOUSE", "KULSO-RAKT"),
            ("tmk-01", "Varga Péter (TMK Karbantartó)", "RFID-TMK01", "K1", "tmk123", "4444", "TMK", "TMK"),
            ("iroda-01", "Kiss Anna (Irodai Ügyintéző)", "RFID-IRD01", "I1", "iroda123", "6666", "OFFICE", "IRODA"),
        ];
        for (code, name, rfid, grade, pass, pin, role, plant) in seed_users {
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operators WHERE code = ?")
                .bind(code)
                .fetch_one(pool)
                .await?;
            if exists == 0 && (op_cnt == 0 || code == "tmk-01" || code == "iroda-01") {
                let name_enc = vault.encrypt(name).map_err(anyhow::Error::msg)?;
                let rfid_enc = vault.encrypt(rfid).map_err(anyhow::Error::msg)?;
                let rfid_idx = CryptoVault::blind_index(rfid);
                let grade_enc = vault.encrypt(grade).map_err(anyhow::Error::msg)?;
                let pass_hash = hash_secret(pass).map_err(anyhow::Error::msg)?;
                let pin_hash = hash_secret(pin).map_err(anyhow::Error::msg)?;
                let qr_tok = format!("{:016X}", uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF_FFFF_FFFF);
                sqlx::query(
                    "INSERT INTO operators (code, full_name_enc, rfid_enc, rfid_blind_idx, wage_grade_enc, password_hash, pin_hash, role_code, default_plant_code, qr_token, active)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1)",
                )
                .bind(code)
                .bind(name_enc)
                .bind(rfid_enc)
                .bind(rfid_idx)
                .bind(grade_enc)
                .bind(pass_hash)
                .bind(pin_hash)
                .bind(role)
                .bind(plant)
                .bind(qr_tok)
                .execute(pool)
                .await?;
            }
        }
        let _ = sqlx::query(
            "UPDATE operators SET default_plant_code = 'IRODA' WHERE code IN ('admin', 'tervezo') AND (default_plant_code IS NULL OR default_plant_code IN ('A02-IK', 'IDOM', 'SZS', ''))",
        )
        .execute(pool)
        .await;
        sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('v32_tmk_iroda_seeded', '1')")
            .execute(pool)
            .await?;
    }

    // Jogosultságok bővítése (map.view / map.edit) meglévő szerepkörökhöz egyszeri migrációként
    let map_perms_seeded: Option<String> = sqlx::query_scalar(
        "SELECT value FROM system_settings WHERE key = 'v33_map_perms_seeded'",
    )
    .fetch_optional(pool)
    .await?;
    if map_perms_seeded.as_deref() != Some("1") {
        let role_rows = sqlx::query("SELECT code, permissions_json FROM roles")
            .fetch_all(pool)
            .await?;
        for rr in role_rows {
            let rcode: String = rr.get("code");
            let pjson: String = rr.get("permissions_json");
            let mut perms: Vec<String> = serde_json::from_str(&pjson).unwrap_or_default();
            let mut changed = false;
            if rcode != "ADMIN" && !perms.iter().any(|p| p == "map.view" || p == "admin.full_system") {
                perms.push("map.view".into());
                changed = true;
            }
            if rcode == "SHIFT_LEAD" && !perms.iter().any(|p| p == "map.edit") {
                perms.push("map.edit".into());
                changed = true;
            }
            if changed {
                let updated = serde_json::to_string(&perms)?;
                sqlx::query("UPDATE roles SET permissions_json = ? WHERE code = ?")
                    .bind(updated)
                    .bind(rcode)
                    .execute(pool)
                    .await?;
            }
        }
        sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('v33_map_perms_seeded', '1')")
            .execute(pool)
            .await?;
    }

    // MEO (Quality Control) felhasználó & jogosultság migráció (az IRODA üzemhez csatolva)
    let meo_seeded: Option<String> = sqlx::query_scalar(
        "SELECT value FROM system_settings WHERE key = 'v35_meo_seeded'",
    )
    .fetch_optional(pool)
    .await?;
    if meo_seeded.as_deref() != Some("1") {
        let meo_exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operators WHERE code = 'meo-01'")
            .fetch_one(pool)
            .await?;
        if meo_exists == 0 {
            let name_enc = vault.encrypt("Szabó Éva (MEO Minőségellenőr)").map_err(anyhow::Error::msg)?;
            let rfid_enc = vault.encrypt("RFID-MEO01").map_err(anyhow::Error::msg)?;
            let rfid_idx = CryptoVault::blind_index("RFID-MEO01");
            let grade_enc = vault.encrypt("Q1").map_err(anyhow::Error::msg)?;
            let pass_hash = hash_secret("meo123").map_err(anyhow::Error::msg)?;
            let pin_hash = hash_secret("5555").map_err(anyhow::Error::msg)?;
            let qr_tok = format!("{:016X}", uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF_FFFF_FFFF);
            sqlx::query(
                "INSERT INTO operators (code, full_name_enc, rfid_enc, rfid_blind_idx, wage_grade_enc, password_hash, pin_hash, role_code, default_plant_code, qr_token, active)
                 VALUES ('meo-01', ?, ?, ?, ?, ?, ?, 'MEO', 'IRODA', ?, 1)",
            )
            .bind(name_enc)
            .bind(rfid_enc)
            .bind(rfid_idx)
            .bind(grade_enc)
            .bind(pass_hash)
            .bind(pin_hash)
            .bind(qr_tok)
            .execute(pool)
            .await?;
        }
        // Műszakvezető és tervező MEO jogosultságok pótlása meglévő szerepkörökhöz
        for (rcode, add_perms) in [
            ("SHIFT_LEAD", vec!["meo.inspect", "meo.quarantine"]),
            ("PLANNER", vec!["meo.inspect"]),
        ] {
            if let Some(pjson) = sqlx::query_scalar::<_, String>("SELECT permissions_json FROM roles WHERE code = ?")
                .bind(rcode)
                .fetch_optional(pool)
                .await?
            {
                let mut perms: Vec<String> = serde_json::from_str(&pjson).unwrap_or_default();
                let mut changed = false;
                for ap in add_perms {
                    if !perms.iter().any(|p| p == ap) {
                        perms.push(ap.to_string());
                        changed = true;
                    }
                }
                if changed {
                    let updated = serde_json::to_string(&perms)?;
                    sqlx::query("UPDATE roles SET permissions_json = ? WHERE code = ?")
                        .bind(updated)
                        .bind(rcode)
                        .execute(pool)
                        .await?;
                }
            }
        }
        sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('v35_meo_seeded', '1')")
            .execute(pool)
            .await?;
    }

    // Alapértelmezett gyári alaprajz (blueprint elemek) egyszeri feltöltése
    let floor_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM floor_map_elements")
        .fetch_one(pool)
        .await?;
    let floor_seeded: Option<String> = sqlx::query_scalar(
        "SELECT value FROM system_settings WHERE key = 'v33_floor_map_seeded'",
    )
    .fetch_optional(pool)
    .await?;
    if floor_cnt == 0 && floor_seeded.as_deref() != Some("1") {
        let starter_elems = [
            // Fő Csarnok kontúr + külső egységek
            ("BOX", "Fő Szerelőcsarnok", 40.0_f32, 30.0_f32, 0.0_f32, 0.0_f32, 620.0_f32, 435.0_f32, 0.0_f32, "#38BDF8", 2.0_f32, Some("CSARNOK-FO"), 0),
            ("BOX", "Irodaház", 685.0, 30.0, 0.0, 0.0, 275.0, 175.0, 0.0, "#A78BFA", 2.0, Some("CSARNOK-IRODA"), 0),
            ("BOX", "Külső Raktár Csarnok", 685.0, 240.0, 0.0, 0.0, 275.0, 225.0, 0.0, "#F59E0B", 2.0, Some("CSARNOK-KULSO"), 0),
            ("DOOR", "Főkapu (Anyagbeadás)", 658.0, 315.0, 0.0, 0.0, 36.0, 36.0, 0.0, "#22C55E", 2.5, None, 2),
            ("AIRLOCK", "Zsiliptér (Átadó)", 658.0, 215.0, 0.0, 0.0, 34.0, 34.0, 0.0, "#38BDF8", 2.0, None, 2),
            ("EMERGENCY_EXIT", "Vészkijárat #1", 40.0, 230.0, 0.0, 0.0, 30.0, 30.0, 0.0, "#10B981", 2.5, None, 2),
            ("EMERGENCY_EXIT", "Vészkijárat #2", 340.0, 458.0, 0.0, 0.0, 30.0, 26.0, 0.0, "#10B981", 2.5, None, 2),
            ("WINDOW", "Ablaksor", 180.0, 26.0, 0.0, 0.0, 140.0, 10.0, 0.0, "#94A3B8", 2.0, None, 2),
            ("LINE", "Targoncás közlekedő sáv", 65.0, 245.0, 640.0, 245.0, 0.0, 0.0, 0.0, "#64748B", 2.0, None, 1),
            ("LABEL", "FŐ KÖZLEKEDŐ FOLYOSÓ", 265.0, 228.0, 0.0, 0.0, 180.0, 20.0, 0.0, "#94A3B8", 1.0, None, 3),
        ];
        for (kind, label, x, y, x2, y2, w, h, rot, col, sw, link, layer) in starter_elems {
            sqlx::query(
                "INSERT INTO floor_map_elements (kind, label, x, y, x2, y2, w, h, rotation_deg, color_hex, stroke_width, linked_code, layer_order)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(kind)
            .bind(label)
            .bind(x)
            .bind(y)
            .bind(x2)
            .bind(y2)
            .bind(w)
            .bind(h)
            .bind(rot)
            .bind(col)
            .bind(sw)
            .bind(link)
            .bind(layer)
            .execute(pool)
            .await?;
        }
        sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('v33_floor_map_seeded', '1')")
            .execute(pool)
            .await?;
    }

    // Központi megosztott rajzmappa alapbeállítás (villanyszerelési üzemrészek)
    let shared_dir_path = Path::new("vault/shared_drawings");
    for old_sub in ["Befuvo", "Idom", "Legkezelo"] {
        let p = shared_dir_path.join(old_sub);
        if p.exists() {
            let _ = fs::remove_dir(&p);
        }
    }
    if !shared_dir_path.exists()
        || !shared_dir_path.join("Szekrenyszereles").exists()
    {
        let _ = fs::create_dir_all(shared_dir_path.join("Szekrenyszereles"));
        let _ = fs::create_dir_all(shared_dir_path.join("Aramellato_Egyseg"));
        let _ = fs::create_dir_all(shared_dir_path.join("Kabelszereles"));
    }
    Ok(())
}

async fn upgrade_legacy_demo_topology_if_untouched(pool: &SqlitePool) -> anyhow::Result<()> {
    let already_migrated: Option<String> = sqlx::query_scalar(
        "SELECT value FROM system_settings WHERE key = 'topology_v39_electrical_migrated'",
    )
    .fetch_optional(pool)
    .await?;
    if already_migrated.as_deref() == Some("1") {
        return Ok(());
    }

    let has_old_demo: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM plants WHERE code IN ('A02-IK', 'A03-BE', 'A01-HK', 'BEFUVO', 'IDOM', 'LEGKEZELO', 'DOBOZ', 'KLIMA', 'HANG', 'RAKLAP')",
    )
    .fetch_one(pool)
    .await?;
    let has_old_ws: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM workstations WHERE code IN ('IDM-ZI', 'A02IK-ZI', 'BEFUVO', 'IDOM', 'LEGKEZELO')",
    )
    .fetch_one(pool)
    .await?;
    let has_old_items: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM items WHERE code LIKE 'FBEDB%' OR code LIKE 'AALKR%' OR code = 'LEMEZ-GALV-08'",
    )
    .fetch_one(pool)
    .await?;
    if has_old_demo == 0 && has_old_ws == 0 && has_old_items == 0 {
        sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('topology_v39_electrical_migrated', '1')")
            .execute(pool)
            .await?;
        return Ok(());
    }

    tracing::info!("Korábbi törzsadat-struktúra átmigrálása villanyszerelési és kapcsolószekrény-gyártási modellre...");
    let mut conn = pool.acquire().await?;
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&mut *conn)
        .await?;
    for tbl in [
        "meo_measurements",
        "meo_spec_points",
        "meo_inspection_requests",
        "pm_schedules",
        "quality_holds",
        "shift_handovers",
        "fai_records",
        "tooling_items",
        "operator_competencies",
        "active_jobs",
        "downtime_logs",
        "setup_logs",
        "tickets",
        "universal_comments",
        "drawings",
        "takt_proposals",
        "production_reports",
        "bom_components",
        "operations",
        "work_orders",
        "inventory_movements",
        "inventory_lots",
        "items",
        "scrap_reasons",
        "downtime_reasons",
        "breaks",
        "shifts",
        "user_sessions",
        "attendance_logs",
        "olm_anomalies",
        "floor_map_elements",
        "operators",
        "roles",
        "printers",
        "machines",
        "workstations",
        "halls",
        "plants",
    ] {
        let q = format!("DELETE FROM {tbl}");
        let _ = sqlx::query(&q).execute(&mut *conn).await;
    }
    let _ = sqlx::query(
        "DELETE FROM system_settings WHERE key IN ('v32_tmk_iroda_seeded', 'v33_map_perms_seeded', 'v33_floor_map_seeded', 'v35_meo_seeded', 'v36_ops_qa_seeded')",
    )
    .execute(&mut *conn)
    .await;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut *conn)
        .await?;
    sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('topology_v3_real_seeded', '1')")
        .execute(&mut *conn)
        .await?;
    sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('topology_v39_electrical_migrated', '1')")
        .execute(&mut *conn)
        .await?;
    drop(conn);
    Ok(())
}

async fn ensure_new_settings_defaults(pool: &SqlitePool) -> anyhow::Result<()> {
    for (k, v) in [
        ("auto_backup_enabled", "true"),
        ("auto_backup_interval_hours", "6"),
        ("backup_dir", "backups"),
        ("erp_watch_enabled", "false"),
        ("erp_inbox_dir", "erp_inbox"),
        ("erp_outbox_dir", "erp_outbox"),
        ("ai_enabled", "false"),
        ("ai_provider", "LOCAL_GGUF"),
        ("ai_gguf_path", ""),
        ("ai_llama_cli_path", "llama-cli.exe"),
        ("ai_local_url", "http://127.0.0.1:8081"),
        ("ai_openrouter_api_key_enc", ""),
        ("ai_openrouter_model", "qwen/qwen-2.5-coder-32b-instruct"),
        ("ai_allow_shift_lead", "true"),
        ("ai_allow_dev_code_mode", "true"),
        ("source_workspace_dir", "."),
        ("default_ui_theme", "bento-modern"),
        ("drawings_shared_dir", "vault/shared_drawings"),
        ("daily_task_plan_enabled", "true"),
    ] {
        sqlx::query("INSERT OR IGNORE INTO system_settings (key, value) VALUES (?, ?)")
            .bind(k)
            .bind(v)
            .execute(pool)
            .await?;
    }

    let p_done: Option<String> = sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'v310_perms_seeded'")
        .fetch_optional(pool)
        .await?;
    if p_done.as_deref() != Some("1") {
        for (rc, add_perms) in [
            ("SHIFT_LEAD", vec!["shift.assign_daily_tasks", "inv.stocktake"]),
            ("WAREHOUSE", vec!["inv.stocktake"]),
        ] {
            if let Ok(Some(raw)) = sqlx::query_scalar::<_, String>("SELECT permissions_json FROM roles WHERE code = ?")
                .bind(rc)
                .fetch_optional(pool)
                .await
            {
                if let Ok(mut list) = serde_json::from_str::<Vec<String>>(&raw) {
                    let mut changed = false;
                    for ap in add_perms {
                        if !list.iter().any(|p| p == ap) {
                            list.push(ap.to_string());
                            changed = true;
                        }
                    }
                    if changed {
                        let _ = sqlx::query("UPDATE roles SET permissions_json = ? WHERE code = ?")
                            .bind(serde_json::to_string(&list)?)
                            .bind(rc)
                            .execute(pool)
                            .await;
                    }
                }
            }
        }
        sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('v310_perms_seeded', '1')")
            .execute(pool)
            .await?;
    }
    Ok(())
}

async fn ensure_operator_qr_tokens(pool: &SqlitePool) -> anyhow::Result<()> {
    let missing_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM operators WHERE qr_token IS NULL OR TRIM(qr_token) = ''",
    )
    .fetch_all(pool)
    .await?;
    for id in missing_ids {
        let tok = format!(
            "{:016X}",
            uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF_FFFF_FFFF
        );
        sqlx::query("UPDATE operators SET qr_token = ? WHERE id = ?")
            .bind(tok)
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

async fn seed_if_empty(
    pool: &SqlitePool,
    config: &AppConfig,
    vault: &CryptoVault,
) -> anyhow::Result<()> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plants")
        .fetch_one(pool)
        .await?;
    if count > 0 {
        return Ok(());
    }

    tracing::info!("Üres adatbázis észlelve – alapértelmezett ipari törzsadatok feltöltése...");

    // System settings
    let default_inbound_key_enc = vault
        .encrypt("MES-OLM-GATE-KEY-2026")
        .unwrap_or_else(|_| "MES-OLM-GATE-KEY-2026".to_string());
    let settings = [
        ("olm_mode", config.olm.default_mode.as_str()),
        ("takt_min_samples", &config.takt_learning.min_samples.to_string()),
        (
            "takt_threshold_percent",
            &config.takt_learning.deviation_threshold_percent.to_string(),
        ),
        (
            "heartbeat_timeout_sec",
            &config.olm.heartbeat_timeout_sec.to_string(),
        ),
        ("max_shift_hours", &config.olm.max_shift_hours.to_string()),
        ("olm_inbound_api_key_enc", &default_inbound_key_enc),
        ("olm_external_api_url", ""),
        ("olm_external_api_key_enc", ""),
        ("olm_auto_close_jobs_on_gate_exit", "true"),
        ("flow_center_x", "490"),
        ("flow_center_y", "240"),
        ("topology_v3_real_seeded", "1"),
    ];
    for (k, v) in settings {
        sqlx::query("INSERT OR IGNORE INTO system_settings (key, value) VALUES (?, ?)")
            .bind(k)
            .bind(v)
            .execute(pool)
            .await?;
    }

    // Üzemek (Fő szerelőcsarnok 7 villamosipari üzeme + TMK karbantartás + külső raktár + Iroda)
    for (code, name, fx, fy) in [
        ("SZS", "Szekrényszerelés Üzem", 150_i32, 75_i32),
        ("AE", "Áramellátó Egység Üzem", 150_i32, 195_i32),
        ("KSZ", "Kábelszerelés Üzem", 150_i32, 315_i32),
        ("VB", "Vezérlőblokk Üzem", 150_i32, 430_i32),
        ("SGY", "Sínrendszer Gyártás Üzem", 560_i32, 90_i32),
        ("VTE", "Védelmi Tesztelő Üzem", 560_i32, 240_i32),
        ("CSO", "Csomagoló Üzem", 560_i32, 405_i32),
        ("TMK", "TMK Karbantartó Üzem", 785_i32, 395_i32),
        ("IRODA", "Iroda & Vezetőség", 490_i32, 45_i32),
        ("KULSO-RAKT", "Külső Raktár", 865_i32, 145_i32),
    ] {
        sqlx::query("INSERT INTO plants (code, name, flow_x, flow_y, active) VALUES (?, ?, ?, ?, 1)")
            .bind(code)
            .bind(name)
            .bind(fx)
            .bind(fy)
            .execute(pool)
            .await?;
    }

    // Csarnokok: Fő Szerelőcsarnok + Irodaház + Kinti Csarnok (Külső Raktár)
    for (code, name, plant, fx, fy) in [
        ("CSARNOK-FO", "Fő Szerelőcsarnok", "SZS", 380_i32, 250_i32),
        ("CSARNOK-IRODA", "Irodaház / Adminisztráció", "IRODA", 490_i32, 95_i32),
        ("CSARNOK-KULSO", "Kinti Csarnok (Külső Raktár)", "KULSO-RAKT", 840_i32, 250_i32),
    ] {
        sqlx::query("INSERT INTO halls (code, name, plant_code, flow_x, flow_y, active) VALUES (?, ?, ?, ?, ?, 1)")
            .bind(code)
            .bind(name)
            .bind(plant)
            .bind(fx)
            .bind(fy)
            .execute(pool)
            .await?;
    }

    // Munkahelyek / Üzemrészek (kezdőbetűs iparági kódokkal)
    let workstations = [
        ("SZS", "Szekrényszerelés", "SZS", "CSARNOK-FO", 75, 75, 1),
        ("AE", "Áramellátó Egység", "AE", "CSARNOK-FO", 160, 195, 1),
        ("KSZ", "Kábelszerelés", "KSZ", "CSARNOK-FO", 75, 315, 1),
        ("VB", "Vezérlőblokk", "VB", "CSARNOK-FO", 75, 430, 1),
        ("SGY", "Sínrendszer Gyártás", "SGY", "CSARNOK-FO", 665, 90, 1),
        ("VTE", "Védelmi Tesztelő", "VTE", "CSARNOK-FO", 665, 240, 1),
        ("CSO", "Csomagoló & Raklapozó", "CSO", "CSARNOK-FO", 665, 405, 1),
        ("TMK", "TMK Karbantartás", "TMK", "CSARNOK-FO", 795, 395, 1),
        ("IRODA", "Iroda", "IRODA", "CSARNOK-IRODA", 490, 140, 1),
        ("KULSO-RAKT", "Külső Raktár", "KULSO-RAKT", "CSARNOK-KULSO", 910, 310, 1),
    ];
    for (code, name, plant, hall, fx, fy, par) in workstations {
        sqlx::query(
            "INSERT INTO workstations (code, name, plant_code, hall_code, flow_x, flow_y, allow_parallel_jobs, active)
             VALUES (?, ?, ?, ?, ?, ?, ?, 1)",
        )
        .bind(code)
        .bind(name)
        .bind(plant)
        .bind(hall)
        .bind(fx)
        .bind(fy)
        .bind(par)
        .execute(pool)
        .await?;
    }

    // Gépek (villamosipari szerelősorok és próbapadok)
    for (code, name, ws) in [
        ("SZS-PR-01", "Szekrényváz Prés & Kivágó #1", "SZS"),
        ("SZS-SZ-01", "Szekrényszerelő Sor #1", "SZS"),
        ("SZS-SZ-02", "Szekrényszerelő Sor #2 (Nyomatékvezérelt)", "SZS"),
        ("AE-MF-01", "Tápegység Modulállomás #1", "AE"),
        ("KSZ-KR-01", "Automata Kábelkrimpelő #1", "KSZ"),
        ("VB-SZ-01", "PLC & Relé Szerelőállás #1", "VB"),
        ("SGY-HJ-01", "Rézsín Hajlító & Lyukasztó #1", "SGY"),
        ("VTE-PR-01", "Átütési & Terheléses Próbapad #1", "VTE"),
        ("CSO-CS-01", "Végső Csomagoló & Raklapozó #1", "CSO"),
        ("TMK-G01", "TMK Diagnosztikai & Kalibráló Pad", "TMK"),
    ] {
        sqlx::query(
            "INSERT INTO machines (code, name, workstation_code, status, active) VALUES (?, ?, ?, 'IDLE', 1)",
        )
        .bind(code)
        .bind(name)
        .bind(ws)
        .execute(pool)
        .await?;
    }

    // Nyomtatók
    sqlx::query(
        "INSERT INTO printers (name, ip_address, port, protocol, default_workstation, online, active)
         VALUES (?, ?, ?, ?, ?, 0, 1)",
    )
    .bind("Zebra ZT411 — Fő Csarnok (Szekrényszerelés)")
    .bind("127.0.0.1")
    .bind(9100)
    .bind("RAW_ZPL_9100")
    .bind("SZS")
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO printers (name, ip_address, port, protocol, default_workstation, online, active)
         VALUES (?, ?, ?, ?, ?, 0, 1)",
    )
    .bind("Külső Raktár Címkenyomtató")
    .bind("192.168.10.55")
    .bind(631)
    .bind("IPP_PDF")
    .bind("KULSO-RAKT")
    .execute(pool)
    .await?;

    // Szerepkörök
    for (code, name, perms) in default_roles() {
        let perms_json = serde_json::to_string(&perms)?;
        sqlx::query("INSERT OR IGNORE INTO roles (code, name, permissions_json) VALUES (?, ?, ?)")
            .bind(code)
            .bind(name)
            .bind(perms_json)
            .execute(pool)
            .await?;
    }

    // Felhasználók (AES-256-GCM titkosított személyes adatok + Argon2id jelszó/PIN)
    let operators = [
        ("admin", "Rendszer Adminisztrátor", "RFID-ADMIN", "M5", "admin123", "0000", "ADMIN", "IRODA"),
        ("vezeto", "Kovács Gábor (Műszakvezető)", "RFID-VEZ01", "M4", "vezeto123", "1111", "SHIFT_LEAD", "SZS"),
        ("kg-78", "László Viktor Titusz", "RFID-KG78", "OP3", "1234", "7878", "OPERATOR", "SZS"),
        ("kg-51", "Nagy István", "RFID-KG51", "OP2", "1234", "5151", "OPERATOR", "AE"),
        ("tervezo", "Tóth Eszter (Technológus)", "RFID-TERV", "T1", "terv123", "2222", "PLANNER", "IRODA"),
        ("raktar", "Szabó Béla (Raktáros)", "RFID-RAK1", "R1", "rak123", "3333", "WAREHOUSE", "KULSO-RAKT"),
        ("tmk-01", "Kovács Béla (TMK Karbantartó)", "RFID-TMK1", "K1", "tmk123", "4444", "TMK", "TMK"),
        ("iroda-01", "Kiss Anna (Irodai Ügyintéző)", "RFID-IRD1", "I1", "iroda123", "6666", "OFFICE", "IRODA"),
        ("meo-01", "Szabó Éva (MEO Minőségellenőr)", "RFID-MEO01", "Q1", "meo123", "5555", "MEO", "IRODA"),
    ];
    for (code, full_name, rfid, grade, pass, pin, role, plant) in operators {
        let full_name_enc = vault.encrypt(full_name).map_err(anyhow::Error::msg)?;
        let rfid_enc = vault.encrypt(rfid).map_err(anyhow::Error::msg)?;
        let rfid_idx = CryptoVault::blind_index(rfid);
        let grade_enc = vault.encrypt(grade).map_err(anyhow::Error::msg)?;
        let pass_hash = hash_secret(pass).map_err(anyhow::Error::msg)?;
        let pin_hash = hash_secret(pin).map_err(anyhow::Error::msg)?;

        sqlx::query(
            "INSERT INTO operators (code, full_name_enc, rfid_enc, rfid_blind_idx, wage_grade_enc, password_hash, pin_hash, role_code, default_plant_code, active)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 1)",
        )
        .bind(code)
        .bind(full_name_enc)
        .bind(rfid_enc)
        .bind(rfid_idx)
        .bind(grade_enc)
        .bind(pass_hash)
        .bind(pin_hash)
        .bind(role)
        .bind(plant)
        .execute(pool)
        .await?;
    }

    // Alapértelmezett műszakok, állás/selejt okok és minta gyártási műveletek feltöltése
    // közvetlenül az ensure_demo_production_and_reasons()-ban történik (lásd init_db).
    tracing::info!("Alap szervezeti törzsadatok feltöltve.");
    Ok(())
}

/// Öngyógyító (idempotens) minta törzsadat-helyreállító:
/// ha a termelési táblák (műszakok, állás/selejt okok, cikkek, GYR-ek, műveletek, BOM, raktári LOT-ok, rajz)
/// üresek lennének, automatikusan visszaállítja az alapértelmezett próbálható QAD/MES adatokat
/// a felhasználó meglévő beállításainak és alaprajzának bántása nélkül.
async fn ensure_demo_production_and_reasons(
    pool: &SqlitePool,
    config: &AppConfig,
    vault: &CryptoVault,
) -> anyhow::Result<()> {
    let shift_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shifts")
        .fetch_one(pool)
        .await?;
    if shift_cnt == 0 {
        for (code, name, s, e, mins) in [
            ("DE", "Délelőtti műszak", "06:00", "14:00", 480),
            ("DU", "Délutáni műszak", "14:00", "22:00", 480),
            ("EJ", "Éjszakai műszak", "22:00", "06:00", 480),
        ] {
            sqlx::query(
                "INSERT OR IGNORE INTO shifts (code, name, start_hhmm, end_hhmm, planned_minutes, active) VALUES (?, ?, ?, ?, ?, 1)",
            )
            .bind(code)
            .bind(name)
            .bind(s)
            .bind(e)
            .bind(mins)
            .execute(pool)
            .await?;
        }
    }

    let break_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM breaks")
        .fetch_one(pool)
        .await?;
    if break_cnt == 0 {
        for (hall, shift, name, s, e, paid, auto_ded) in [
            (None::<&str>, Some("DE"), "Reggeli szünet", "09:00", "09:15", 1, 1),
            (None::<&str>, Some("DE"), "Ebédszünet", "12:00", "12:30", 0, 1),
            (None::<&str>, Some("DU"), "Délutáni szünet", "17:30", "17:45", 1, 1),
            (None::<&str>, Some("EJ"), "Éjszakai szünet", "02:00", "02:20", 1, 1),
        ] {
            sqlx::query(
                "INSERT INTO breaks (hall_code, shift_code, name, start_hhmm, end_hhmm, is_paid, auto_deduct, active)
                 VALUES (?, ?, ?, ?, ?, ?, ?, 1)",
            )
            .bind(hall)
            .bind(shift)
            .bind(name)
            .bind(s)
            .bind(e)
            .bind(paid)
            .bind(auto_ded)
            .execute(pool)
            .await?;
        }
    }

    let dt_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM downtime_reasons")
        .fetch_one(pool)
        .await?;
    if dt_cnt == 0 {
        let downtime_reasons = [
            ("1", "Géphiba", "Műszaki", 0),
            ("2", "Anyagmozgatás", "Logisztika", 0),
            ("4", "Dokumentáció eltérés", "Technológia", 0),
            ("5", "Várakozás", "Szervezés", 0),
            ("6", "Egyéb tervezett állás", "Tervezett", 1),
            ("7", "TPM takarítás", "Tervezett", 1),
            ("8", "Átállás", "Átszerelés", 1),
            ("9", "Átszervezés", "Szervezés", 0),
            ("A", "Alapanyag hiány", "Logisztika", 0),
            ("F", "Sajátgyártású anyaghiány", "Logisztika", 0),
            ("J", "Javítás", "Műszaki", 0),
            ("L", "Létszámhiány", "HR", 0),
            ("M", "Megrendelés hiány", "Szervezés", 1),
            ("Q", "Minőségi Probléma", "Minőség", 0),
            ("QAD", "Lejelenthetőség probléma", "IT / Rendszer", 0),
            ("S", "Segédanyag hiány", "Logisztika", 0),
            ("SZ", "Szünet", "Tervezett", 1),
        ];
        for (code, desc, cat, planned) in downtime_reasons {
            sqlx::query(
                "INSERT OR IGNORE INTO downtime_reasons (code, description, category, is_planned, active) VALUES (?, ?, ?, ?, 1)",
            )
            .bind(code)
            .bind(desc)
            .bind(cat)
            .bind(planned)
            .execute(pool)
            .await?;
        }
    }

    let sr_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM scrap_reasons")
        .fetch_one(pool)
        .await?;
    if sr_cnt == 0 {
        for (code, desc, cat) in [
            ("S1", "Mérethiba / Tűrés túllépés", "Gyártási"),
            ("S2", "Felületi sérülés / Karc", "Kezelés"),
            ("S3", "Alapanyag hiba", "Anyag"),
            ("S4", "Szigetelési / Krimpelési hiba", "Technológia"),
            ("S5", "Gépbeállítási próbadarab", "Beállítás"),
        ] {
            sqlx::query(
                "INSERT OR IGNORE INTO scrap_reasons (code, description, category, active) VALUES (?, ?, ?, 1)",
            )
            .bind(code)
            .bind(desc)
            .bind(cat)
            .execute(pool)
            .await?;
        }
    }

    let item_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items")
        .fetch_one(pool)
        .await?;
    let lot_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM inventory_lots")
        .fetch_one(pool)
        .await?;
    let wo_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM work_orders")
        .fetch_one(pool)
        .await?;
    let op_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM operations")
        .fetch_one(pool)
        .await?;

    // Ha bármely alap gyártási tábla üres, biztosítsuk az alkatrész-törzset a külső kulcsok miatt
    if item_cnt == 0 || lot_cnt == 0 || wo_cnt == 0 || op_cnt == 0 {
        let items = [
            ("VSZ-KSZ-600A", "IP54 Ipari Kapcsolószekrény 600x800", "db"),
            ("VTE-MOD-DIN32", "32-pólusú DIN Sín Csatlakozó Modul", "db"),
            ("VAE-PSU-48V20", "48V/20A Stabilizált Tápegység Egység", "db"),
            ("VVB-PLC-MK2", "Programozható Vezérlőblokk Reléházzal", "db"),
            ("VKS-KAB-16X25", "16x2.5mm2 Érvéghüvelyezett Kábelköteg", "db"),
            ("VSG-CU-40X10", "40x10mm Szigetelt Rézsín Gyűjtősín", "db"),
            ("VVE-REL-400V", "400V Túláram-védelmi Tesztegység", "db"),
            ("VRE-CU-10X40", "Elektrolit Réz Sínanyag 10x40mm", "kg"),
            ("TMK-KARB-01", "TMK Megelőző Karbantartási Csomag", "db"),
        ];
        for (code, name, unit) in items {
            sqlx::query("INSERT OR IGNORE INTO items (code, name, unit) VALUES (?, ?, ?)")
                .bind(code)
                .bind(name)
                .bind(unit)
                .execute(pool)
                .await?;
        }
    }

    if lot_cnt == 0 {
        let lots = [
            ("VTE-MOD-DIN32", "KULSO-RAKT", "LOT-2026-01", 420.0),
            ("VTE-MOD-DIN32", "KULSO-RAKT", "LOT-2026-02", 180.0),
            ("VRE-CU-10X40", "KULSO-RAKT", "REZS-8841", 1250.0),
            ("VRE-CU-10X40", "FOKESZLET", "REZS-8842", 800.0),
        ];
        for (item, wh, lot, qty) in lots {
            sqlx::query(
                "INSERT INTO inventory_lots (item_code, warehouse_code, lot_ref, free_qty) VALUES (?, ?, ?, ?)",
            )
            .bind(item)
            .bind(wh)
            .bind(lot)
            .bind(qty)
            .execute(pool)
            .await?;
        }
    }

    if wo_cnt == 0 || op_cnt == 0 {
        let work_orders = [
            ("4100101", "VS-2026-0142", "VSZ-KSZ-600A", 60.0, "2026-12-18", "R", 1),
            ("4100102", "VS-2026-0145", "VAE-PSU-48V20", 100.0, "2026-12-17", "R", 1),
            ("4100103", "VS-2026-0148", "VVB-PLC-MK2", 40.0, "2026-12-19", "R", 0),
            ("4100104", "VS-2026-0151", "VKS-KAB-16X25", 12.0, "2026-12-20", "R", 1),
            ("4100105", "VS-2026-0154", "VSG-CU-40X10", 40.0, "2026-12-21", "R", 1),
            ("4100106", "VS-2026-0158", "VVE-REL-400V", 70.0, "2026-12-22", "R", 0),
            ("9000001", "TMK-2026-01", "TMK-KARB-01", 1.0, "2026-12-20", "R", 0),
        ];
        for (gyr_id, gyr_num, item, qty, due, status, radan) in work_orders {
            sqlx::query(
                "INSERT OR IGNORE INTO work_orders (gyr_id, gyr_number, item_code, ordered_qty, due_date, status, radan_sent)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(gyr_id)
            .bind(gyr_num)
            .bind(item)
            .bind(qty)
            .bind(due)
            .bind(status)
            .bind(radan)
            .execute(pool)
            .await?;
        }
    }

    if op_cnt == 0 {
        let operations = [
            ("4100101", 10, "Szekrényváz kivágás & préselés", "SZS", Some("SZS-PR-01"), 0, 25.0, 120.0, 0.0, 60.0, 0.0, "C", Some("Préselve")),
            ("4100101", 20, "DIN-sín & kábeltartó szerelés", "SZS", Some("SZS-SZ-01"), 0, 45.0, 180.0, 0.0, 60.0, 0.0, "C", None),
            ("4100101", 30, "Főkapcsoló & érintkezőpár bekötés", "SZS", Some("SZS-SZ-02"), 1, 120.0, 300.0, 60.0, 0.0, 0.0, "R", Some("Ügyelni a 4.5 Nm nyomatékra!")),
            ("4100101", 40, "Végső csomagolás & raklapozás", "CSO", Some("CSO-CS-01"), 0, 35.0, 60.0, 60.0, 0.0, 0.0, "R", None),
            ("4100102", 10, "Tápegység nyák & hűtőborda szerelés", "AE", Some("AE-MF-01"), 1, 50.0, 180.0, 75.0, 25.0, 0.0, "R", Some("25 db kész az előző műszakból")),
            ("4100102", 20, "Terheléses áramköri teszt", "VTE", Some("VTE-PR-01"), 0, 85.0, 240.0, 100.0, 0.0, 0.0, "R", None),
            ("4100103", 10, "Vezérlőblokk & relésor összeállítás", "VB", Some("VB-SZ-01"), 0, 65.0, 180.0, 40.0, 0.0, 0.0, "R", None),
            ("4100104", 10, "Kábelköteg darabolás & krimpelés", "KSZ", Some("KSZ-KR-01"), 1, 140.0, 300.0, 12.0, 0.0, 0.0, "R", None),
            ("4100105", 10, "Rézsín hajlítás & szigetelés", "SGY", Some("SGY-HJ-01"), 1, 55.0, 240.0, 70.0, 0.0, 0.0, "R", None),
            ("4100106", 10, "Átütési szigetelés-vizsgálat (2.5kV)", "VTE", Some("VTE-PR-01"), 1, 55.0, 300.0, 70.0, 0.0, 0.0, "R", None),
            ("9000001", 10, "Krimpelő & Próbapad TMK kalibráció", "TMK", Some("TMK-G01"), 1, 900.0, 120.0, 1.0, 0.0, 0.0, "R", Some("Havi nyomatékkulcs és nagyfeszültségű szonda ellenőrzés")),
        ];
        for (gyr_id, op_num, op_name, ws, mach, key_op, std_t, setup_t, open_q, comp_q, scr_q, st, notes) in operations {
            sqlx::query(
                "INSERT INTO operations (gyr_id, op_number, op_name, workstation_code, machine_code, is_key_op, std_time_sec_per_unit, planned_setup_sec, open_qty, completed_qty, scrap_qty, status, notes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(gyr_id)
            .bind(op_num)
            .bind(op_name)
            .bind(ws)
            .bind(mach)
            .bind(key_op)
            .bind(std_t)
            .bind(setup_t)
            .bind(open_q)
            .bind(comp_q)
            .bind(scr_q)
            .bind(st)
            .bind(notes)
            .execute(pool)
            .await?;
        }
        tracing::info!("Alapértelmezett gyártási műveletek ({} db GYR művelet) helyreállítva.", operations.len());
    }

    let bom_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bom_components")
        .fetch_one(pool)
        .await?;
    if bom_cnt == 0 {
        for (gyr_id, op_num, comp, qty_per) in [
            ("4100101", 30, "VTE-MOD-DIN32", 1.0),
            ("4100101", 10, "VRE-CU-10X40", 1.25),
            ("4100102", 10, "VRE-CU-10X40", 0.65),
            ("4100105", 10, "VRE-CU-10X40", 0.90),
        ] {
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM work_orders WHERE gyr_id = ?")
                .bind(gyr_id)
                .fetch_one(pool)
                .await?;
            if exists > 0 {
                sqlx::query(
                    "INSERT INTO bom_components (gyr_id, op_number, component_item_code, qty_per_unit) VALUES (?, ?, ?, ?)",
                )
                .bind(gyr_id)
                .bind(op_num)
                .bind(comp)
                .bind(qty_per)
                .execute(pool)
                .await?;
            }
        }
    }

    let now = Utc::now();
    let pr_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM production_reports")
        .fetch_one(pool)
        .await?;
    if pr_cnt == 0 {
        let op_30_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM operations WHERE gyr_id = '4100101' AND op_number = 30 LIMIT 1",
        )
        .fetch_optional(pool)
        .await?;
        let kg78_id: Option<i64> = sqlx::query_scalar("SELECT id FROM operators WHERE code = 'kg-78' LIMIT 1")
            .fetch_optional(pool)
            .await?;

        if let (Some(op_id), Some(op_uid)) = (op_30_id, kg78_id) {
            for i in 0..6 {
                let rep_time = (now - Duration::hours(4 - i / 2)).to_rfc3339();
                let good = 10.0;
                let net_sec = 960;
                sqlx::query(
                    "INSERT INTO production_reports (operation_id, operator_id, workstation_code, good_qty, scrap_qty, gross_seconds, break_deducted_seconds, downtime_deducted_seconds, setup_deducted_seconds, net_duration_seconds, unit_takt_seconds, report_type, reported_at)
                     VALUES (?, ?, 'SZS', ?, ?, 1020, 0, 60, 0, ?, 96.0, 'NORMAL', ?)",
                )
                .bind(op_id)
                .bind(op_uid)
                .bind(good)
                .bind(if i == 2 { 1.0 } else { 0.0 })
                .bind(net_sec)
                .bind(rep_time)
                .execute(pool)
                .await?;
            }

            let tp_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM takt_proposals")
                .fetch_one(pool)
                .await?;
            if tp_cnt == 0 {
                sqlx::query(
                    "INSERT INTO takt_proposals (operation_template_key, item_code, op_number, op_name, proposal_kind, configured_sec, learned_sec, deviation_percent, sample_count, status, created_at)
                     VALUES ('VSZ-KSZ-600A:30', 'VSZ-KSZ-600A', 30, 'Főkapcsoló & érintkezőpár bekötés', 'UNIT_TAKT', 120.0, 96.0, -20.0, 6, 'PENDING_APPROVAL', ?)",
                )
                .bind(now.to_rfc3339())
                .execute(pool)
                .await?;
            }

            let uc_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM universal_comments")
                .fetch_one(pool)
                .await?;
            if uc_cnt == 0 {
                let author_enc = vault.encrypt("Kovács Gábor (Műszakvezető)").map_err(anyhow::Error::msg)?;
                let body_enc = vault
                    .encrypt("Figyelem a délutáni műszaknak: A SZS-SZ-02 soron a 4.5 Nm nyomatékcsavarozó kalibrálva lett, ellenőrizzétek az első 3 szekrény bekötését!")
                    .map_err(anyhow::Error::msg)?;
                sqlx::query(
                    "INSERT INTO universal_comments (entity_type, entity_id, author_code, author_name_enc, body_enc, is_pinned_warning, created_at)
                     VALUES ('OPERATION', ?, 'vezeto', ?, ?, 1, ?)",
                )
                .bind(op_id.to_string())
                .bind(author_enc)
                .bind(body_enc)
                .bind(now.to_rfc3339())
                .execute(pool)
                .await?;
            }

            let tk_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tickets")
                .fetch_one(pool)
                .await?;
            if tk_cnt == 0 {
                let desc_enc = vault
                    .encrypt("A KSZ-KR-01 automata krimpelő lábpedálja időnként kétszer kapcsol, mikrokapcsoló csere javasolt.")
                    .map_err(anyhow::Error::msg)?;
                sqlx::query(
                    "INSERT INTO tickets (title, description_enc, category, priority, status, workstation_code, machine_code, operation_id, reporter_code, created_at)
                     VALUES ('Krimpelő lábpedál kontakt hiba', ?, 'MAINTENANCE', 'NORMAL', 'OPEN', 'KSZ', 'KSZ-KR-01', ?, 'kg-78', ?)",
                )
                .bind(desc_enc)
                .bind(op_id)
                .bind((now - Duration::minutes(45)).to_rfc3339())
                .execute(pool)
                .await?;
            }
        }
    }

    let drw_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM drawings")
        .fetch_one(pool)
        .await?;
    if drw_cnt == 0 {
        let drawings_dir = Path::new(&config.server.vault_dir).join("drawings");
        fs::create_dir_all(&drawings_dir)?;
        let old_svg = drawings_dir.join("FBEDB01000000380A_RevA.svg");
        if old_svg.exists() {
            let _ = fs::remove_file(&old_svg);
        }
        let svg_content = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 500" width="800" height="500">
  <rect width="800" height="500" fill="#0F172A"/>
  <g stroke="#1E293B" stroke-width="1">
    <line x1="0" y1="50" x2="800" y2="50"/><line x1="0" y1="100" x2="800" y2="100"/>
    <line x1="0" y1="150" x2="800" y2="150"/><line x1="0" y1="200" x2="800" y2="200"/>
    <line x1="0" y1="250" x2="800" y2="250"/><line x1="0" y1="300" x2="800" y2="300"/>
    <line x1="0" y1="350" x2="800" y2="350"/><line x1="0" y1="400" x2="800" y2="400"/>
    <line x1="100" y1="0" x2="100" y2="500"/><line x1="200" y1="0" x2="200" y2="500"/>
    <line x1="300" y1="0" x2="300" y2="500"/><line x1="400" y1="0" x2="400" y2="500"/>
    <line x1="500" y1="0" x2="500" y2="500"/><line x1="600" y1="0" x2="600" y2="500"/>
    <line x1="700" y1="0" x2="700" y2="500"/>
  </g>
  <rect x="20" y="20" width="760" height="460" fill="none" stroke="#38BDF8" stroke-width="2"/>
  <rect x="70" y="75" width="290" height="340" fill="none" stroke="#E2E8F0" stroke-width="2.5"/>
  <line x1="105" y1="145" x2="325" y2="145" stroke="#EA580C" stroke-width="4"/>
  <line x1="105" y1="215" x2="325" y2="215" stroke="#38BDF8" stroke-width="2.5" stroke-dasharray="6,4"/>
  <line x1="105" y1="285" x2="325" y2="285" stroke="#38BDF8" stroke-width="2.5" stroke-dasharray="6,4"/>
  <rect x="125" y="128" width="60" height="34" fill="#131926" stroke="#10B981" stroke-width="2"/>
  <rect x="235" y="128" width="60" height="34" fill="#131926" stroke="#10B981" stroke-width="2"/>
  <rect x="440" y="110" width="250" height="230" fill="none" stroke="#E2E8F0" stroke-width="2.5"/>
  <line x1="460" y1="170" x2="670" y2="170" stroke="#EA580C" stroke-width="3"/>
  <line x1="460" y1="230" x2="670" y2="230" stroke="#38BDF8" stroke-width="2"/>
  <text x="85" y="60" fill="#38BDF8" font-family="monospace" font-size="15">600x800 IP54 ELRENDEZÉS (DIN-SÍN)</text>
  <text x="465" y="95" fill="#FDBA74" font-family="monospace" font-size="15">NYOMATÉK: 4.5 ±0.3 Nm</text>
  <rect x="420" y="385" width="340" height="80" fill="#131926" stroke="#38BDF8" stroke-width="1.5"/>
  <text x="435" y="410" fill="#F8FAFC" font-family="monospace" font-size="14">CIKKSZÁM: VSZ-KSZ-600A</text>
  <text x="435" y="432" fill="#94A3B8" font-family="monospace" font-size="13">MEGNEVEZÉS: IP54 Kapcsolószekrény | REV. A</text>
  <text x="435" y="454" fill="#10B981" font-family="monospace" font-size="12">MŰVELET 30: FŐKAPCSOLÓ BEKÖTÉS (SZS) | MSZ EN 61439</text>
</svg>"##;
        let svg_file = drawings_dir.join("VSZ-KSZ-600A_RevA.svg");
        if !svg_file.exists() {
            fs::write(&svg_file, svg_content)?;
        }

        sqlx::query(
            "INSERT INTO drawings (item_code, op_number, version_tag, file_name, stored_rel_path, mime_type, file_size, uploaded_by, created_at)
             VALUES ('VSZ-KSZ-600A', 30, 'Rev. A', 'VSZ-KSZ-600A_RevA.svg', 'drawings/VSZ-KSZ-600A_RevA.svg', 'image/svg+xml', ?, 'tervezo', ?)",
        )
        .bind(svg_content.len() as i64)
        .bind(now.to_rfc3339())
        .execute(pool)
        .await?;
    }

    // Minta MEO tűrési pontok, TMK karbantartási tervek és minimumkészlet küszöb egyszeri feltöltése
    let v36_seeded: Option<String> = sqlx::query_scalar(
        "SELECT value FROM system_settings WHERE key = 'v36_ops_qa_seeded'",
    )
    .fetch_optional(pool)
    .await?;
    if v36_seeded.as_deref() != Some("1") {
        let spec_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM meo_spec_points")
            .fetch_one(pool)
            .await
            .unwrap_or(0);
        if spec_cnt == 0 {
            let item_ok: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE code = 'VSZ-KSZ-600A'")
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            if item_ok > 0 {
                for (op_num, p_name, nom, mn, mx, unit) in [
                    (Some(30), "Szigetelési ellenállás", 500.0_f64, 450.0_f64, 999.0_f64, "MOhm"),
                    (Some(30), "Csatlakozási nyomaték", 4.5_f64, 4.2_f64, 4.8_f64, "Nm"),
                ] {
                    sqlx::query(
                        "INSERT INTO meo_spec_points (item_code, op_number, param_name, nominal_val, min_val, max_val, unit)
                         VALUES ('VSZ-KSZ-600A', ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(op_num)
                    .bind(p_name)
                    .bind(nom)
                    .bind(mn)
                    .bind(mx)
                    .bind(unit)
                    .execute(pool)
                    .await?;
                }
            }
        }

        let pm_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pm_schedules")
            .fetch_one(pool)
            .await
            .unwrap_or(0);
        if pm_cnt == 0 {
            let today_str = chrono::Local::now().format("%Y-%m-%d").to_string();
            let next_week = (chrono::Local::now() + chrono::Duration::days(5))
                .format("%Y-%m-%d")
                .to_string();
            sqlx::query(
                "INSERT INTO pm_schedules (machine_code, workstation_code, title, interval_type, interval_value, last_done_cycles, last_done_at, next_due_cycles, next_due_date, active)
                 VALUES ('SZS-SZ-02', 'SZS', 'Nyomatékcsavarozó és szigetelésvizsgáló kalibrálás', 'DAYS', 7, 0, ?, 500, ?, 1)",
            )
            .bind(&today_str)
            .bind(&today_str)
            .execute(pool)
            .await?;

            sqlx::query(
                "INSERT INTO pm_schedules (machine_code, workstation_code, title, interval_type, interval_value, last_done_cycles, last_done_at, next_due_cycles, next_due_date, active)
                 VALUES ('KSZ-KR-01', 'KSZ', 'Automata krimpelőfej kopásvizsgálat és kenés', 'CYCLES', 500, 0, ?, 500, ?, 1)",
            )
            .bind(&today_str)
            .bind(&next_week)
            .execute(pool)
            .await?;
        }

        let _ = sqlx::query(
            "UPDATE items SET min_stock_qty = 2500.0 WHERE code = 'VRE-CU-10X40' AND min_stock_qty = 0.0",
        )
        .execute(pool)
        .await;
        let _ = sqlx::query(
            "UPDATE items SET min_stock_qty = 200.0 WHERE code = 'VTE-MOD-DIN32' AND min_stock_qty = 0.0",
        )
        .execute(pool)
        .await;

        sqlx::query("INSERT OR REPLACE INTO system_settings (key, value) VALUES ('v36_ops_qa_seeded', '1')")
            .execute(pool)
            .await?;
    }

    Ok(())
}
