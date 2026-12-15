-- NEXUS-MES (Rust Edition) v3.0 Complete Relational Schema

PRAGMA foreign_keys = ON;

-- 1. SZERVEZET & INFRASTRUKTÚRA
CREATE TABLE IF NOT EXISTS plants (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS halls (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    plant_code TEXT NOT NULL REFERENCES plants(code),
    olm_mode_override TEXT NULL,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS workstations (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    plant_code TEXT NOT NULL REFERENCES plants(code),
    hall_code TEXT NULL REFERENCES halls(code),
    flow_x INTEGER NOT NULL DEFAULT 0,
    flow_y INTEGER NOT NULL DEFAULT 0,
    allow_parallel_jobs INTEGER NOT NULL DEFAULT 0,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS machines (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    workstation_code TEXT NOT NULL REFERENCES workstations(code),
    status TEXT NOT NULL DEFAULT 'IDLE',
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS printers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    ip_address TEXT NOT NULL,
    port INTEGER NOT NULL DEFAULT 9100,
    protocol TEXT NOT NULL DEFAULT 'RAW_ZPL_9100',
    default_workstation TEXT NULL,
    username_enc TEXT NULL,
    password_enc TEXT NULL,
    online INTEGER NOT NULL DEFAULT 0,
    last_checked_at TEXT NULL,
    active INTEGER NOT NULL DEFAULT 1
);

-- 2. FELHASZNÁLÓK ÉS JOGOSULTSÁGOK (RBAC + AES-256-GCM + ARGON2ID)
CREATE TABLE IF NOT EXISTS roles (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    permissions_json TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE IF NOT EXISTS operators (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,
    full_name_enc TEXT NOT NULL,
    rfid_enc TEXT NULL,
    rfid_blind_idx TEXT NULL UNIQUE,
    wage_grade_enc TEXT NULL,
    password_hash TEXT NOT NULL,
    pin_hash TEXT NULL,
    role_code TEXT NOT NULL REFERENCES roles(code),
    default_plant_code TEXT NULL,
    custom_permissions_json TEXT NOT NULL DEFAULT '[]',
    active INTEGER NOT NULL DEFAULT 1
);

-- 3. MŰSZAKOK, SZÜNETEK ÉS RENDSZERBEÁLLÍTÁSOK
CREATE TABLE IF NOT EXISTS shifts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    start_hhmm TEXT NOT NULL,
    end_hhmm TEXT NOT NULL,
    planned_minutes INTEGER NOT NULL DEFAULT 480,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS breaks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    hall_code TEXT NULL REFERENCES halls(code),
    shift_code TEXT NULL,
    name TEXT NOT NULL,
    start_hhmm TEXT NOT NULL,
    end_hhmm TEXT NOT NULL,
    is_paid INTEGER NOT NULL DEFAULT 1,
    auto_deduct INTEGER NOT NULL DEFAULT 1,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS system_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- 4. OLM (MUNKAÜGYI JELENLÉT, MUNKAMENETEK & ANOMÁLIÁK)
CREATE TABLE IF NOT EXISTS attendance_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    shift_code TEXT NOT NULL DEFAULT 'DE',
    clock_in_at TEXT NOT NULL,
    clock_out_at TEXT NULL,
    total_seconds INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'OPEN',
    close_reason TEXT NULL
);

CREATE INDEX IF NOT EXISTS idx_attendance_op_open ON attendance_logs(operator_id, clock_out_at);

CREATE TABLE IF NOT EXISTS user_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    workstation_code TEXT NOT NULL,
    client_instance_id TEXT NOT NULL,
    device_info TEXT NOT NULL DEFAULT 'Windows Desktop',
    started_at TEXT NOT NULL,
    last_heartbeat_at TEXT NOT NULL,
    ended_at TEXT NULL,
    is_active INTEGER NOT NULL DEFAULT 1,
    terminated_reason TEXT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_active ON user_sessions(operator_id, is_active);

CREATE TABLE IF NOT EXISTS olm_anomalies (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    attendance_id INTEGER NOT NULL REFERENCES attendance_logs(id),
    operation_id INTEGER NULL REFERENCES operations(id),
    anomaly_type TEXT NOT NULL,
    lost_seconds INTEGER NOT NULL DEFAULT 0,
    resolved INTEGER NOT NULL DEFAULT 0,
    resolved_by TEXT NULL,
    resolution_note TEXT NULL,
    created_at TEXT NOT NULL
);

-- 5. CIKKTÖRZS, GYR, MŰVELETTERV, DBJ (BOM) ÉS KÉSZLET
CREATE TABLE IF NOT EXISTS items (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    unit TEXT NOT NULL DEFAULT 'db',
    allow_negative_stock INTEGER NOT NULL DEFAULT 0,
    drawing_path TEXT NULL,
    doc_path TEXT NULL
);

CREATE TABLE IF NOT EXISTS work_orders (
    gyr_id TEXT PRIMARY KEY,
    gyr_number TEXT NOT NULL,
    item_code TEXT NOT NULL REFERENCES items(code),
    ordered_qty REAL NOT NULL,
    due_date TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'R',
    radan_sent INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_wo_number ON work_orders(gyr_number);

CREATE TABLE IF NOT EXISTS operations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    gyr_id TEXT NOT NULL REFERENCES work_orders(gyr_id),
    op_number INTEGER NOT NULL,
    op_name TEXT NOT NULL,
    workstation_code TEXT NOT NULL REFERENCES workstations(code),
    machine_code TEXT NULL,
    is_key_op INTEGER NOT NULL DEFAULT 0,
    std_time_sec_per_unit REAL NOT NULL DEFAULT 60.0,
    planned_setup_sec REAL NOT NULL DEFAULT 0.0,
    open_qty REAL NOT NULL,
    completed_qty REAL NOT NULL DEFAULT 0.0,
    scrap_qty REAL NOT NULL DEFAULT 0.0,
    status TEXT NOT NULL DEFAULT 'R',
    notes TEXT NULL,
    UNIQUE(gyr_id, op_number)
);

CREATE INDEX IF NOT EXISTS idx_op_ws ON operations(workstation_code, status);

CREATE TABLE IF NOT EXISTS bom_components (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    gyr_id TEXT NOT NULL REFERENCES work_orders(gyr_id),
    op_number INTEGER NOT NULL DEFAULT 10,
    component_item_code TEXT NOT NULL REFERENCES items(code),
    qty_per_unit REAL NOT NULL
);

CREATE TABLE IF NOT EXISTS inventory_lots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_code TEXT NOT NULL REFERENCES items(code),
    warehouse_code TEXT NOT NULL,
    lot_ref TEXT NOT NULL DEFAULT '0',
    free_qty REAL NOT NULL DEFAULT 0.0,
    UNIQUE(item_code, warehouse_code, lot_ref)
);

CREATE TABLE IF NOT EXISTS inventory_movements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_code TEXT NOT NULL REFERENCES items(code),
    from_warehouse TEXT NULL,
    to_warehouse TEXT NULL,
    lot_ref TEXT NOT NULL,
    qty REAL NOT NULL,
    movement_type TEXT NOT NULL,
    reference_id TEXT NULL,
    actor_code TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- 6. AKTÍV MUNKÁK, SMED ÁTSZERELÉS, LEJELENTÉSEK, ÁLLÁSIDŐK, SELEJT OKOK
CREATE TABLE IF NOT EXISTS downtime_reasons (
    code TEXT PRIMARY KEY,
    description TEXT NOT NULL,
    category TEXT NOT NULL,
    is_planned INTEGER NOT NULL DEFAULT 0,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS scrap_reasons (
    code TEXT PRIMARY KEY,
    description TEXT NOT NULL,
    category TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS active_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id INTEGER NOT NULL REFERENCES operations(id),
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    workstation_code TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at TEXT NULL,
    paused_seconds INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'RUNNING'
);

CREATE INDEX IF NOT EXISTS idx_active_jobs_op ON active_jobs(operator_id, status);

CREATE TABLE IF NOT EXISTS setup_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id INTEGER NOT NULL REFERENCES operations(id),
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    workstation_code TEXT NOT NULL,
    planned_sec REAL NOT NULL DEFAULT 0.0,
    started_at TEXT NOT NULL,
    ended_at TEXT NULL,
    actual_sec INTEGER NOT NULL DEFAULT 0,
    notes TEXT NULL
);

CREATE TABLE IF NOT EXISTS downtime_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    workstation_code TEXT NOT NULL,
    operation_id INTEGER NULL REFERENCES operations(id),
    active_job_id INTEGER NULL REFERENCES active_jobs(id),
    reason_code TEXT NOT NULL REFERENCES downtime_reasons(code),
    started_at TEXT NOT NULL,
    ended_at TEXT NULL,
    duration_seconds INTEGER NOT NULL DEFAULT 0,
    auto_closed INTEGER NOT NULL DEFAULT 0,
    notes TEXT NULL
);

CREATE TABLE IF NOT EXISTS production_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id INTEGER NOT NULL REFERENCES operations(id),
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    workstation_code TEXT NOT NULL,
    good_qty REAL NOT NULL DEFAULT 0.0,
    scrap_qty REAL NOT NULL DEFAULT 0.0,
    scrap_reason_code TEXT NULL,
    gross_seconds INTEGER NOT NULL DEFAULT 0,
    break_deducted_seconds INTEGER NOT NULL DEFAULT 0,
    downtime_deducted_seconds INTEGER NOT NULL DEFAULT 0,
    setup_deducted_seconds INTEGER NOT NULL DEFAULT 0,
    net_duration_seconds INTEGER NOT NULL DEFAULT 0,
    unit_takt_seconds REAL NULL,
    report_type TEXT NOT NULL DEFAULT 'NORMAL',
    notes TEXT NULL,
    reported_at TEXT NOT NULL
);

-- 7. ÖNTANULÓ TAKTIDŐ JAVASLATOK
CREATE TABLE IF NOT EXISTS takt_proposals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_template_key TEXT NOT NULL,
    item_code TEXT NOT NULL,
    op_number INTEGER NOT NULL,
    op_name TEXT NOT NULL,
    proposal_kind TEXT NOT NULL DEFAULT 'UNIT_TAKT',
    configured_sec REAL NOT NULL,
    learned_sec REAL NOT NULL,
    deviation_percent REAL NOT NULL,
    sample_count INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'PENDING_APPROVAL',
    decided_by TEXT NULL,
    decision_note TEXT NULL,
    created_at TEXT NOT NULL,
    decided_at TEXT NULL
);

-- 8. RAJZTÁR, HIBATICKETEK, UNIVERZÁLIS MEGJEGYZÉSEK
CREATE TABLE IF NOT EXISTS drawings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_code TEXT NOT NULL REFERENCES items(code),
    op_number INTEGER NULL,
    version_tag TEXT NOT NULL DEFAULT 'Rev. A',
    file_name TEXT NOT NULL,
    stored_rel_path TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    uploaded_by TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tickets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    description_enc TEXT NOT NULL,
    category TEXT NOT NULL,
    priority TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'OPEN',
    workstation_code TEXT NULL,
    machine_code TEXT NULL,
    operation_id INTEGER NULL,
    downtime_log_id INTEGER NULL,
    reporter_code TEXT NOT NULL,
    assignee_code TEXT NULL,
    mttr_seconds INTEGER NULL,
    created_at TEXT NOT NULL,
    resolved_at TEXT NULL,
    closed_at TEXT NULL
);

CREATE TABLE IF NOT EXISTS universal_comments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    author_code TEXT NOT NULL,
    author_name_enc TEXT NOT NULL,
    body_enc TEXT NOT NULL,
    is_pinned_warning INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_comments_entity ON universal_comments(entity_type, entity_id);

-- 9. MEGMÁSÍTHATATLAN AUDIT NAPLÓ (TAMPER-EVIDENT SHA-256 HASH LÁNC)
CREATE TABLE IF NOT EXISTS audit_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp_ms INTEGER NOT NULL,
    actor_id INTEGER NULL,
    actor_code TEXT NULL,
    source_ip TEXT NOT NULL,
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    old_json TEXT NULL,
    new_json TEXT NULL,
    prev_hash TEXT NOT NULL,
    row_hash TEXT NOT NULL
);

-- 10. MEO ELSŐ DARAB (FAI), SZERSZÁMKALIBRÁCIÓ, KOMPETENCIÁK ÉS AI MODUL
CREATE TABLE IF NOT EXISTS fai_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id INTEGER NOT NULL REFERENCES operations(id),
    gyr_id TEXT NOT NULL,
    workstation_code TEXT NOT NULL,
    inspector_code TEXT NOT NULL,
    inspector_name TEXT NOT NULL,
    measured_value TEXT NOT NULL,
    tolerance_note TEXT NULL,
    passed INTEGER NOT NULL DEFAULT 1,
    approved_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tooling_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    tool_code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    workstation_code TEXT NULL,
    calibration_due TEXT NULL,
    max_cycles INTEGER NOT NULL DEFAULT 0,
    current_cycles INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'OK',
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS operator_competencies (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operator_id INTEGER NOT NULL REFERENCES operators(id),
    workstation_code TEXT NOT NULL,
    level_name TEXT NOT NULL DEFAULT 'KEZELŐ',
    certified_until TEXT NULL,
    notes TEXT NULL,
    UNIQUE(operator_id, workstation_code)
);

CREATE TABLE IF NOT EXISTS ai_chat_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    actor_code TEXT NOT NULL,
    provider TEXT NOT NULL,
    prompt TEXT NOT NULL,
    response TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_patch_proposals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    author_code TEXT NOT NULL,
    request_text TEXT NOT NULL,
    ai_summary TEXT NOT NULL,
    target_file TEXT NULL,
    patch_preview TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'DRAFT',
    build_output TEXT NULL,
    created_at TEXT NOT NULL,
    deployed_at TEXT NULL
);

CREATE TABLE IF NOT EXISTS terminals (
    client_instance_id TEXT PRIMARY KEY,
    custom_name TEXT NULL,
    ip_address TEXT NOT NULL DEFAULT '',
    device_info TEXT NOT NULL DEFAULT '',
    workstation_code TEXT NULL,
    last_operator_code TEXT NULL,
    last_operator_name TEXT NULL,
    last_seen_at TEXT NOT NULL,
    first_seen_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS processed_client_events (
    event_id TEXT PRIMARY KEY,
    response_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS floor_map_elements (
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
);

CREATE TABLE IF NOT EXISTS quality_holds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scope_type TEXT NOT NULL, -- 'ITEM' | 'WORK_ORDER' | 'OPERATION' | 'LOT'
    scope_ref TEXT NOT NULL,
    display_label TEXT NOT NULL DEFAULT '',
    reason TEXT NOT NULL,
    severity TEXT NOT NULL DEFAULT 'HOLD', -- 'HOLD' | 'SCRAP_RISK'
    parent_hold_id INTEGER NULL,
    related_ticket_id INTEGER NULL,
    status TEXT NOT NULL DEFAULT 'ACTIVE', -- 'ACTIVE' | 'RELEASED'
    created_by_code TEXT NOT NULL,
    created_by_name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    released_by_code TEXT NULL,
    released_by_name TEXT NULL,
    release_note TEXT NULL,
    released_at TEXT NULL
);

CREATE INDEX IF NOT EXISTS idx_quality_holds_active ON quality_holds(status, scope_type, scope_ref);

CREATE TABLE IF NOT EXISTS meo_spec_points (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_code TEXT NOT NULL REFERENCES items(code),
    op_number INTEGER NULL,
    param_name TEXT NOT NULL,
    nominal_val REAL NOT NULL,
    min_val REAL NOT NULL,
    max_val REAL NOT NULL,
    unit TEXT NOT NULL DEFAULT 'mm'
);

CREATE TABLE IF NOT EXISTS meo_measurements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fai_record_id INTEGER NOT NULL REFERENCES fai_records(id) ON DELETE CASCADE,
    param_name TEXT NOT NULL,
    nominal_val REAL NOT NULL,
    min_val REAL NOT NULL,
    max_val REAL NOT NULL,
    measured_val REAL NOT NULL,
    unit TEXT NOT NULL DEFAULT 'mm',
    in_tolerance INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS shift_handovers (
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
);

CREATE TABLE IF NOT EXISTS pm_schedules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    machine_code TEXT NOT NULL,
    workstation_code TEXT NOT NULL,
    title TEXT NOT NULL,
    interval_type TEXT NOT NULL DEFAULT 'DAYS', -- 'DAYS' | 'CYCLES'
    interval_value INTEGER NOT NULL DEFAULT 7,
    last_done_cycles INTEGER NOT NULL DEFAULT 0,
    last_done_at TEXT NULL,
    next_due_cycles INTEGER NOT NULL DEFAULT 1000,
    next_due_date TEXT NULL,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS meo_inspection_requests (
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
);
