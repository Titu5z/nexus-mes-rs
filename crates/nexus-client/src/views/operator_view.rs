use crate::api_client::ApiClient;
use crate::offline_queue::is_network_error;
use crate::table_helper::{col_cell, contains_hu, resizable_table_header};
use crate::theme::{
    attach_tooltip, card_frame, format_duration, hu_ticket_category, hu_ticket_priority,
    pill_badge, ThemePalette,
};
use chrono::{Local, Utc};
use nexus_core::models::*;
use serde_json::json;

#[derive(Default)]
pub struct OperatorViewState {
    pub operations: Vec<OperationQueueDto>,
    pub active_jobs: Vec<ActiveJobDto>,
    pub directory: Vec<OperatorDirectoryDto>,
    pub downtime_reasons: Vec<DowntimeReasonDto>,
    pub scrap_reasons: Vec<ScrapReasonDto>,
    pub printers: Vec<PrinterDto>,
    pub meo_calls: Vec<MeoCallDto>,
    pub daily_tasks_enabled: bool,
    pub my_daily_tasks: Vec<DailyOperatorTaskDto>,
    pub selected_op_id: Option<i64>,
    pub selected_job_id: Option<i64>,

    // Queue filters (QAD / Shopfloor style)
    pub filter_global: String,
    pub filter_gyr: String,
    pub filter_op: String,
    pub filter_item: String,
    pub filter_name: String,
    pub filter_ws: String,
    pub filter_due: String,
    pub filter_notes: String,
    pub include_closed: bool,
    pub only_my_workstation: bool,
    pub dept_scope: String, // "WS" = gépcsoport, "HALL" = teljes csarnok, "ALL" = összes üzem
    pub last_ws: String,

    // Start Job / Attach Crew Modal (multi-operator selection)
    pub crew_modal_op_id: Option<i64>,
    pub crew_modal_title: String,
    pub crew_modal_is_attach: bool, // false = start new job with crew, true = attach crew to running op
    pub crew_selected_ids: Vec<i64>,

    // Detach Colleague Modal (requires produced qty)
    pub detach_modal_member: Option<CoOperatorInfo>,
    pub detach_modal_job_label: String,
    pub detach_good_qty: String,
    pub detach_scrap_qty: String,
    pub detach_scrap_reason: String,
    pub detach_notes: String,

    // Report Modal
    pub report_modal_job: Option<ActiveJobDto>,
    pub report_good_qty: String,
    pub report_scrap_qty: String,
    pub report_scrap_reason: String,
    pub report_notes: String,
    pub report_close_job: bool,
    pub report_receive_wh: String,
    pub report_bom: Vec<BomRequirementDto>,
    pub report_lot_splits: Vec<(usize, i64, String, String)>,

    // Downtime Modal
    pub dt_modal_open: bool,
    pub dt_target_job_id: Option<i64>,
    pub dt_target_ws: String,
    pub dt_notes: String,

    // BOM Preview Modal
    pub bom_modal_open: bool,
    pub bom_modal_title: String,
    pub bom_preview: Vec<BomRequirementDto>,

    // Comments Modal
    pub comment_modal_open: bool,
    pub comment_entity_type: String,
    pub comment_entity_id: String,
    pub comments_list: Vec<CommentDto>,
    pub new_comment_body: String,
    pub new_comment_warning: bool,

    // Print Label Modal
    pub print_modal_open: bool,
    pub print_op_id: i64,
    pub print_op_label: String,
    pub print_printer_id: i64,
    pub print_qty: String,
    pub print_lot_ref: String,
    pub print_copies: u32,
    pub print_zpl_preview: Option<String>,

    // Quick Ticket / Machine Fault Modal
    pub ticket_modal_open: bool,
    pub ticket_title: String,
    pub ticket_desc: String,
    pub ticket_category: String,
    pub ticket_priority: String,
    pub ticket_op_id: Option<i64>,
    pub ticket_job_id: Option<i64>,
    pub ticket_also_start_downtime: bool,

    // MEO First Article Inspection (FAI) Modal
    pub fai_modal_op: Option<OperationQueueDto>,
    pub fai_measured: String,
    pub fai_note: String,
    pub fai_passed: bool,
    pub fai_pin_or_qr: String,
}

impl OperatorViewState {
    pub fn refresh(&mut self, api: &ApiClient) -> Result<(), String> {
        let ws = self.last_ws.clone();
        self.refresh_for_ws(api, &ws)
    }

    pub fn refresh_for_ws(&mut self, api: &ApiClient, current_ws: &str) -> Result<(), String> {
        self.last_ws = current_ws.to_string();
        if self.dept_scope.is_empty() {
            self.dept_scope = "WS".into();
        }
        let mut ops_url = if current_ws.trim().is_empty() || self.dept_scope == "ALL" {
            "/api/v1/mes/operations".to_string()
        } else if self.dept_scope == "HALL" {
            format!("/api/v1/mes/operations?hall_of={}", urlencoding::encode(current_ws))
        } else {
            format!("/api/v1/mes/operations?workstation={}", urlencoding::encode(current_ws))
        };
        if self.include_closed {
            if ops_url.contains('?') {
                ops_url.push_str("&include_closed=true");
            } else {
                ops_url.push_str("?include_closed=true");
            }
        }
        self.active_jobs = api.get("/api/v1/mes/active-jobs")?;
        self.operations = api.get(&ops_url)?;
        self.directory = api.get("/api/v1/users/directory").unwrap_or_default();
        self.downtime_reasons = api.get("/api/v1/mes/downtime-reasons").unwrap_or_else(|_| self.downtime_reasons.clone());
        self.scrap_reasons = api.get("/api/v1/mes/scrap-reasons").unwrap_or_else(|_| self.scrap_reasons.clone());
        self.printers = api.get("/api/v1/printers").unwrap_or_else(|_| self.printers.clone());
        self.meo_calls = api.get("/api/v1/meo/calls?status=ALL").unwrap_or_default();
        if let Ok(dt) = api.get::<DailyTasksOverviewDto>("/api/v1/mes/daily-tasks?mine=true") {
            self.daily_tasks_enabled = dt.enabled;
            self.my_daily_tasks = dt.tasks;
        }
        if self.print_printer_id == 0 {
            if let Some(p) = self.printers.first() {
                self.print_printer_id = p.id;
            }
        }
        Ok(())
    }

    pub fn open_report_modal(&mut self, api: &ApiClient, job: ActiveJobDto) -> Result<(), String> {
        let bom: Vec<BomRequirementDto> = match api.get(&format!("/api/v1/mes/operations/{}/bom", job.operation_id)) {
            Ok(b) => b,
            Err(e) if is_network_error(&e) => Vec::new(),
            Err(e) => return Err(e),
        };
        self.report_good_qty = format!("{}", job.open_qty);
        self.report_scrap_qty = "0".to_string();
        self.report_scrap_reason = self
            .scrap_reasons
            .first()
            .map(|r| r.code.clone())
            .unwrap_or_default();
        self.report_notes.clear();
        self.report_close_job = true;
        self.report_receive_wh.clear();

        let mut splits = Vec::new();
        for (idx, comp) in bom.iter().enumerate() {
            if let Some(first_lot) = comp.available_lots.first() {
                let req = comp.qty_per_unit * job.open_qty;
                let qty_fill = if comp.allow_negative_stock {
                    req
                } else {
                    req.min(first_lot.free_qty.max(0.0))
                };
                splits.push((idx, first_lot.id, format!("{qty_fill:.2}"), "0".to_string()));
            }
        }
        self.report_bom = bom;
        self.report_lot_splits = splits;
        self.report_modal_job = Some(job);
        Ok(())
    }

    pub fn open_comments(
        &mut self,
        api: &ApiClient,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<(), String> {
        self.comment_entity_type = entity_type.to_string();
        self.comment_entity_id = entity_id.to_string();
        self.comments_list = api.get(&format!(
            "/api/v1/comments?entity_type={entity_type}&entity_id={entity_id}"
        ))?;
        self.comment_modal_open = true;
        Ok(())
    }
}

pub enum OperatorAction {
    None,
    Toast(String, bool),
    OpenDrawingForItem(String),
    EnqueueOffline(String, serde_json::Value, String, Option<i64>),
    OpenMeoCallModal {
        gyr_id: String,
        gyr_number: String,
        op_id: Option<i64>,
        ws: String,
    },
}

fn start_job_with_offline(
    state: &mut OperatorViewState,
    api: &ApiClient,
    op_id: i64,
    current_ws: &str,
    my_operator_id: i64,
    co_operator_ids: Vec<i64>,
) -> OperatorAction {
    let req = StartJobRequest {
        operation_id: op_id,
        workstation_code: Some(current_ws.to_string()),
        co_operator_ids,
    };
    match api.post::<_, ActiveJobDto>("/api/v1/mes/jobs/start", &req) {
        Ok(_) => {
            let _ = state.refresh(api);
            OperatorAction::Toast("Munka sikeresen felvéve!".into(), false)
        }
        Err(e) if is_network_error(&e) => {
            if let Some(op) = state.operations.iter().find(|o| o.id == op_id).cloned() {
                let temp_id = -((Utc::now().timestamp_millis() % 1_000_000).max(1));
                state.active_jobs.insert(
                    0,
                    ActiveJobDto {
                        id: temp_id,
                        operation_id: op.id,
                        operator_id: my_operator_id,
                        operator_code: "OFFLINE".into(),
                        gyr_id: op.gyr_id.clone(),
                        gyr_number: op.gyr_number.clone(),
                        op_number: op.op_number,
                        op_name: op.op_name.clone(),
                        workstation_code: current_ws.to_string(),
                        item_code: op.item_code.clone(),
                        item_name: op.item_name.clone(),
                        open_qty: op.open_qty,
                        completed_qty: op.completed_qty,
                        scrap_qty: op.scrap_qty,
                        started_at: Utc::now(),
                        paused_seconds: 0,
                        status: "RUNNING".into(),
                        active_downtime_reason: None,
                        active_setup_id: None,
                        setup_started_at: None,
                        planned_setup_sec: op.planned_setup_sec,
                        co_operators: Vec::new(),
                        crew: Vec::new(),
                        bom_summary: op.bom_summary.clone(),
                    },
                );
                let body_val = serde_json::to_value(&req).unwrap_or_else(|_| json!({}));
                let lbl = format!("Munkafelvétel ({} / {})", op.gyr_number, op.op_name);
                OperatorAction::EnqueueOffline(
                    "/api/v1/mes/jobs/start".into(),
                    body_val,
                    lbl,
                    Some(temp_id),
                )
            } else {
                OperatorAction::Toast(e, true)
            }
        }
        Err(e) => OperatorAction::Toast(e, true),
    }
}

pub fn render_operator_view(
    ui: &mut egui::Ui,
    state: &mut OperatorViewState,
    api: &ApiClient,
    current_ws: &str,
    my_operator_id: i64,
    tip_mode: bool,
    p: &ThemePalette,
) -> OperatorAction {
    let mut action = OperatorAction::None;

    let f2 = ui.input(|i| i.key_pressed(egui::Key::F2));
    let f4 = ui.input(|i| i.key_pressed(egui::Key::F4));
    let f5 = ui.input(|i| i.key_pressed(egui::Key::F5));
    let f9 = ui.input(|i| i.key_pressed(egui::Key::F9));

    if f2 {
        if let Some(op_id) = state.selected_op_id {
            action = start_job_with_offline(state, api, op_id, current_ws, my_operator_id, Vec::new());
        }
    }

    if let Some(sel_job_id) = state
        .selected_job_id
        .or_else(|| state.active_jobs.first().map(|j| j.id))
    {
        if let Some(job) = state.active_jobs.iter().find(|j| j.id == sel_job_id).cloned() {
            if f4 {
                if job.status == "SETUP" {
                    let _ = api.post::<_, serde_json::Value>(
                        &format!("/api/v1/mes/jobs/{}/setup/finish", job.id),
                        &json!({}),
                    );
                } else {
                    let _ = api.post::<_, serde_json::Value>(
                        &format!("/api/v1/mes/jobs/{}/setup/start", job.id),
                        &json!({}),
                    );
                }
                let _ = state.refresh(api);
            } else if f5 {
                if job.status == "DOWNTIME" {
                    let _ = api.post::<_, serde_json::Value>(
                        "/api/v1/mes/downtime/stop",
                        &json!({ "active_job_id": job.id }),
                    );
                    let _ = state.refresh(api);
                } else {
                    state.dt_target_job_id = Some(job.id);
                    state.dt_target_ws = job.workstation_code.clone();
                    state.dt_modal_open = true;
                }
            } else if f9 && state.report_modal_job.is_none() {
                if let Err(e) = state.open_report_modal(api, job) {
                    action = OperatorAction::Toast(e, true);
                }
            }
        }
    }

    egui::ScrollArea::vertical()
        .id_salt("op_main_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
    // === 0. OPTIONAL SHIFT LEAD DAILY TASK PLAN ===
    if state.daily_tasks_enabled && !state.my_daily_tasks.is_empty() {
        card_frame(p).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("📋 MAI MŰSZAKVEZETŐI FELADATTERVED (Opcionális)")
                        .strong()
                        .size(13.0)
                        .color(p.accent),
                );
                let pend_cnt = state.my_daily_tasks.iter().filter(|t| t.status == "PENDING" || t.status == "IN_PROGRESS").count();
                pill_badge(ui, &format!("{pend_cnt} nyitott feladat"), if pend_cnt > 0 { p.amber } else { p.green }, p);
            });
            ui.add_space(4.0);
            for task in state.my_daily_tasks.clone() {
                let (st_lbl, st_col) = match task.status.as_str() {
                    "IN_PROGRESS" => ("FOLYAMATBAN", p.green),
                    "DONE" => ("KÉSZ ✓", p.accent),
                    "SKIPPED" => ("KIHAGYVA", p.slate),
                    _ => ("VÁRAKOZIK", p.amber),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("#{}.", task.seq_order)).monospace().strong().color(p.accent));
                    pill_badge(ui, st_lbl, st_col, p);
                    ui.label(egui::RichText::new(&task.title).strong());
                    if let Some(tq) = task.target_qty {
                        ui.label(egui::RichText::new(format!("(Cél: {:.0} db)", tq)).monospace().size(11.5).color(p.accent));
                    }
                    if !task.notes.trim().is_empty() {
                        ui.label(egui::RichText::new(format!("— {}", task.notes)).size(11.5).color(p.text_secondary));
                    }
                    ui.label(egui::RichText::new(format!("[Kiírta: {}]", task.assigned_by_name)).size(11.0).color(p.text_secondary));
                    if task.status != "DONE" {
                        if let Some(op_id) = task.operation_id {
                            let already = state.active_jobs.iter().any(|j| j.operation_id == op_id);
                            if !already && ui.small_button(egui::RichText::new("▶ Felvétel").strong().color(p.green)).clicked() {
                                action = start_job_with_offline(state, api, op_id, current_ws, my_operator_id, Vec::new());
                            }
                        }
                        if ui.small_button("✓ Kész").clicked() {
                            let _ = api.patch::<_, serde_json::Value>(&format!("/api/v1/mes/daily-tasks/{}", task.id), &json!({ "status": "DONE" }));
                            let _ = state.refresh(api);
                        }
                        if task.status == "PENDING" && ui.small_button("⏭ Kihagy").clicked() {
                            let _ = api.patch::<_, serde_json::Value>(&format!("/api/v1/mes/daily-tasks/{}", task.id), &json!({ "status": "SKIPPED" }));
                            let _ = state.refresh(api);
                        }
                    }
                });
            }
        });
        ui.add_space(6.0);
    }

    // === 1. UPPER PANEL: ACTIVE JOBS ===
    card_frame(p).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("MUNKÁBAN LÉVŐ MŰVELETEK")
                    .strong()
                    .size(13.0)
                    .color(p.text_secondary),
            );
            ui.label(
                egui::RichText::new(format!("({} aktív — azonos GYR-en belül több folyamat is felvehető)", state.active_jobs.len()))
                    .monospace()
                    .size(11.5)
                    .color(p.accent),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.button("⟳ Frissítés");
                if attach_tooltip(
                    r,
                    "Lista frissítése",
                    "Lekéri az aktuális szerver-állapotot, élő készleteket és a csapattagokat.",
                    None,
                    tip_mode,
                    p,
                )
                .clicked()
                {
                    if let Err(e) = state.refresh(api) {
                        action = OperatorAction::Toast(e, true);
                    }
                }
            });
        });
        ui.add_space(6.0);

        if state.active_jobs.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Jelenleg nincs munkában lévő művelet. Válassz egyet az alsó listából (↑ Munkába vétel vagy 👥 Csapat felvétele).")
                        .color(p.text_secondary),
                );
                ui.add_space(10.0);
            });
        } else {
            let now = Utc::now();
            let jobs_snapshot = state.active_jobs.clone();
            for job in jobs_snapshot {
                let selected = state.selected_job_id == Some(job.id);
                let status_color = match job.status.as_str() {
                    "RUNNING" => p.green,
                    "SETUP" => p.accent,
                    "DOWNTIME" => p.amber,
                    _ => p.slate,
                };
                let frame = egui::Frame::none()
                    .fill(if selected { p.accent.gamma_multiply(0.10) } else { p.bg_elevated })
                    .stroke(egui::Stroke::new(p.border_width, if selected { p.accent } else { p.border }))
                    .rounding(p.rounding)
                    .inner_margin(12.0);

                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let status_hu = match job.status.as_str() {
                            "RUNNING" => "FOLYAMATBAN",
                            "SETUP" => "ÁTSZERELÉS",
                            "DOWNTIME" => "ÁLLÁSIDŐ",
                            other => other,
                        };
                        pill_badge(ui, status_hu, status_color, p);

                        if ui
                            .selectable_label(
                                selected,
                                egui::RichText::new(format!(
                                    "{} / {}  •  {} {}",
                                    job.gyr_number, job.gyr_id, job.op_number, job.op_name
                                ))
                                .strong()
                                .monospace()
                                .size(13.5),
                            )
                            .clicked()
                        {
                            state.selected_job_id = Some(job.id);
                        }

                        ui.label(
                            egui::RichText::new(format!("| {} ({})", job.item_code, job.item_name))
                                .size(12.5)
                                .color(p.text_secondary),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let rem_btn = ui.button(egui::RichText::new("✕ Törlés").color(p.red));
                            if attach_tooltip(
                                rem_btn,
                                "Munkából való törlés",
                                "Téves munkafelvétel esetén törli a műveletet az aktívak közül.",
                                None,
                                tip_mode,
                                p,
                            )
                            .clicked()
                            {
                                match api.delete::<serde_json::Value>(&format!("/api/v1/mes/jobs/{}", job.id)) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = OperatorAction::Toast("Munka eltávolítva.".into(), false);
                                    }
                                    Err(e) => action = OperatorAction::Toast(e, true),
                                }
                            }

                            let rep_btn = ui.button(
                                egui::RichText::new("✓ Lejelentés").strong().color(p.green),
                            );
                            if attach_tooltip(
                                rep_btn,
                                "Termelés lejelentése",
                                "Elkészült és selejt darabszám rögzítése, BOM/LOT fogyasztás és taktidő számítás.",
                                Some("F9"),
                                tip_mode,
                                p,
                            )
                            .clicked()
                            {
                                if let Err(e) = state.open_report_modal(api, job.clone()) {
                                    action = OperatorAction::Toast(e, true);
                                }
                            }

                            if job.status == "DOWNTIME" {
                                let dt_stop = ui.button(
                                    egui::RichText::new("▶ Állásidő vége").strong().color(p.amber),
                                );
                                if attach_tooltip(
                                    dt_stop,
                                    "Állásidő lezárása",
                                    "Lezárja a gépleállást és újraindítja a produktív darabidő mérést.",
                                    Some("F5"),
                                    tip_mode,
                                    p,
                                )
                                .clicked()
                                {
                                    match api.post::<_, serde_json::Value>(
                                        "/api/v1/mes/downtime/stop",
                                        &json!({ "active_job_id": job.id }),
                                    ) {
                                        Ok(_) => {
                                            let _ = state.refresh(api);
                                        }
                                        Err(e) if is_network_error(&e) => {
                                            if let Some(j) = state.active_jobs.iter_mut().find(|x| x.id == job.id) {
                                                j.status = "RUNNING".into();
                                                j.active_downtime_reason = None;
                                            }
                                            action = OperatorAction::EnqueueOffline(
                                                "/api/v1/mes/downtime/stop".into(),
                                                json!({ "active_job_id": job.id }),
                                                format!("Állásidő lezárás ({})", job.gyr_number),
                                                None,
                                            );
                                        }
                                        Err(e) => action = OperatorAction::Toast(e, true),
                                    }
                                }
                            } else {
                                let dt_start = ui.button(egui::RichText::new("⏸ Állásidő").color(p.amber));
                                if attach_tooltip(
                                    dt_start,
                                    "Állásidő indítása",
                                    "Szünetelteti a munka stoppert és rögzíti a leállás okát.",
                                    Some("F5"),
                                    tip_mode,
                                    p,
                                )
                                .clicked()
                                {
                                    state.dt_target_job_id = Some(job.id);
                                    state.dt_target_ws = job.workstation_code.clone();
                                    state.dt_modal_open = true;
                                }
                            }

                            if job.status == "SETUP" {
                                let setup_elapsed = job
                                    .setup_started_at
                                    .map(|s| (now - s).num_seconds().max(0))
                                    .unwrap_or(0);
                                let fin_btn = ui.button(
                                    egui::RichText::new(format!(
                                        "✓ Átszerelés kész ({})",
                                        format_duration(setup_elapsed)
                                    ))
                                    .strong()
                                    .color(p.accent),
                                );
                                if attach_tooltip(
                                    fin_btn,
                                    "SMED Átszerelés befejezése",
                                    "Lezárja az átállási időt és elindítja a tiszta darabidő mérést.",
                                    Some("F4"),
                                    tip_mode,
                                    p,
                                )
                                .clicked()
                                {
                                    match api.post::<_, serde_json::Value>(
                                        &format!("/api/v1/mes/jobs/{}/setup/finish", job.id),
                                        &json!({}),
                                    ) {
                                        Ok(_) => {
                                            let _ = state.refresh(api);
                                            action = OperatorAction::Toast("Átszerelés lezárva.".into(), false);
                                        }
                                        Err(e) if is_network_error(&e) => {
                                            if let Some(j) = state.active_jobs.iter_mut().find(|x| x.id == job.id) {
                                                j.status = "RUNNING".into();
                                                j.setup_started_at = None;
                                            }
                                            action = OperatorAction::EnqueueOffline(
                                                format!("/api/v1/mes/jobs/{}/setup/finish", job.id),
                                                json!({}),
                                                format!("Átszerelés vége ({})", job.gyr_number),
                                                None,
                                            );
                                        }
                                        Err(e) => action = OperatorAction::Toast(e, true),
                                    }
                                }
                            } else {
                                let smed_btn = ui.button("⚙ Átszerelés");
                                if attach_tooltip(
                                    smed_btn,
                                    "Gépátszerelés indítása (SMED)",
                                    "Elkülönítve méri a gép átállítási idejét, nem rontja a darab-taktidőt.",
                                    Some("F4"),
                                    tip_mode,
                                    p,
                                )
                                .clicked()
                                {
                                    match api.post::<_, serde_json::Value>(
                                        &format!("/api/v1/mes/jobs/{}/setup/start", job.id),
                                        &json!({}),
                                    ) {
                                        Ok(_) => {
                                            let _ = state.refresh(api);
                                        }
                                        Err(e) if is_network_error(&e) => {
                                            if let Some(j) = state.active_jobs.iter_mut().find(|x| x.id == job.id) {
                                                j.status = "SETUP".into();
                                                j.setup_started_at = Some(Utc::now());
                                            }
                                            action = OperatorAction::EnqueueOffline(
                                                format!("/api/v1/mes/jobs/{}/setup/start", job.id),
                                                json!({}),
                                                format!("Átszerelés indítás ({})", job.gyr_number),
                                                None,
                                            );
                                        }
                                        Err(e) => action = OperatorAction::Toast(e, true),
                                    }
                                }
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let elapsed = ((now - job.started_at).num_seconds() - job.paused_seconds).max(0);
                        ui.label(
                            egui::RichText::new(format!("⏱ {}", format_duration(elapsed)))
                                .monospace()
                                .strong()
                                .size(15.0)
                                .color(status_color),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!(
                                "Gépcsoport: {}  |  Nyitott: {} db  |  Kész: {} db  |  Selejt: {} db",
                                job.workstation_code, job.open_qty, job.completed_qty, job.scrap_qty
                            ))
                            .monospace()
                            .size(12.0),
                        );
                        if let Some(dt_desc) = &job.active_downtime_reason {
                            ui.colored_label(
                                p.amber,
                                egui::RichText::new(format!("  [ÁLLÁSIDŐ: {dt_desc}]")).strong(),
                            );
                        }
                    });

                    // Crew / Multi-Operator Chips + Attach / Detach Controls
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Csapat:").size(11.5).color(p.text_secondary));
                        for member in &job.crew {
                            let is_me = member.operator_id == my_operator_id;
                            ui.label(
                                egui::RichText::new(format!("{} ({})", member.operator_code, member.operator_name))
                                    .monospace()
                                    .size(11.5)
                                    .color(if is_me { p.green } else { p.text_primary }),
                            );
                            let det_btn = ui.small_button("👤➖ Leválaszt");
                            if attach_tooltip(
                                det_btn,
                                "Kollega leválasztása a munkából",
                                "Kilépteti a kollegát ebből a munkából és bekéri az addig elkészült darabszámot!",
                                None,
                                tip_mode,
                                p,
                            )
                            .clicked()
                            {
                                state.detach_modal_member = Some(member.clone());
                                state.detach_modal_job_label = format!("{} / {} ({})", job.gyr_number, job.op_number, job.op_name);
                                state.detach_good_qty = "0".into();
                                state.detach_scrap_qty = "0".into();
                                state.detach_scrap_reason = state.scrap_reasons.first().map(|r| r.code.clone()).unwrap_or_default();
                                state.detach_notes.clear();
                            }
                        }

                        let add_crew_btn = ui.small_button("👤➕ Kollega felvétele");
                        if attach_tooltip(
                            add_crew_btn,
                            "Szabad kollega felvétele a munkába",
                            "Csak olyan kollegát enged hozzáadni, aki éppen nincs másik munkában.",
                            None,
                            tip_mode,
                            p,
                        )
                        .clicked()
                        {
                            let _ = state.refresh(api);
                            state.crew_modal_op_id = Some(job.operation_id);
                            state.crew_modal_title = format!("Kollegák felvétele — {} / {}", job.gyr_number, job.op_name);
                            state.crew_modal_is_attach = true;
                            state.crew_selected_ids.clear();
                        }
                    });

                    // Inline Live BOM / Required Parts + Stock Status
                    if !job.bom_summary.is_empty() {
                        ui.add_space(3.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new("Szükséges alkatrészek (DBJ):").size(11.5).color(p.text_secondary));
                            for b in &job.bom_summary {
                                let ok = b.available_stock >= b.required_for_open_qty;
                                let col = if ok {
                                    p.green
                                } else if b.allow_negative_stock {
                                    p.amber
                                } else {
                                    p.red
                                };
                                ui.colored_label(
                                    col,
                                    egui::RichText::new(format!(
                                        "• {} ({}): {:.2} {}/db [Igény: {:.1} | Készlet: {:.1}{}]",
                                        b.component_item_code,
                                        b.component_item_name,
                                        b.qty_per_unit,
                                        b.unit,
                                        b.required_for_open_qty,
                                        b.available_stock,
                                        if b.allow_negative_stock { " • negatív OK" } else { "" }
                                    ))
                                    .monospace()
                                    .size(11.0),
                                );
                            }
                        });
                    }
                });
                ui.add_space(4.0);
            }
        }
    });

    ui.add_space(6.0);

    // === 2. MIDDLE ACTION TOOLBAR ===
    card_frame(p).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let active_op_id = state
                .selected_job_id
                .and_then(|jid| state.active_jobs.iter().find(|j| j.id == jid))
                .map(|j| (j.operation_id, j.item_code.clone(), format!("{} / {} ({})", j.gyr_number, j.op_number, j.op_name)))
                .or_else(|| {
                    state.selected_op_id.and_then(|oid| {
                        state.operations.iter().find(|o| o.id == oid).map(|o| {
                            (o.id, o.item_code.clone(), format!("{} / {} ({})", o.gyr_number, o.op_number, o.op_name))
                        })
                    })
                });

            let b_dbj = ui.button("📋 DBJ (Alkatrészek & Készlet)");
            if attach_tooltip(b_dbj, "Darabjegyzék (DBJ)", "Megmutatja a művelethez szükséges alkatrészeket és azok valós idejű raktárkészletét.", None, tip_mode, p).clicked() {
                if let Some((oid, _, label)) = &active_op_id {
                    match api.get::<Vec<BomRequirementDto>>(&format!("/api/v1/mes/operations/{oid}/bom")) {
                        Ok(bom) => {
                            state.bom_preview = bom;
                            state.bom_modal_title = label.clone();
                            state.bom_modal_open = true;
                        }
                        Err(e) => action = OperatorAction::Toast(e, true),
                    }
                } else {
                    action = OperatorAction::Toast("Előbb válassz ki egy műveletet!".into(), true);
                }
            }

            let b_imp = ui.button("⏸ Improduktív Állásidő");
            if attach_tooltip(b_imp, "Improduktív Állásidő", "Művelethez nem kötött általános gépleállás vagy szervezési állás rögzítése.", None, tip_mode, p).clicked() {
                state.dt_target_job_id = None;
                state.dt_target_ws = current_ws.to_string();
                state.dt_modal_open = true;
            }

            let b_cmt = ui.button("💬 Megjegyzések");
            if attach_tooltip(b_cmt, "Univerzális Megjegyzések", "Műszakátadó üzenetek és figyelmeztetések megtekintése vagy hozzáadása.", None, tip_mode, p).clicked() {
                if let Some((oid, _, _)) = &active_op_id {
                    if let Err(e) = state.open_comments(api, "OPERATION", &oid.to_string()) {
                        action = OperatorAction::Toast(e, true);
                    }
                } else {
                    action = OperatorAction::Toast("Előbb válassz ki egy műveletet!".into(), true);
                }
            }

            let b_drw = ui.button("📐 Rajztár");
            if attach_tooltip(b_drw, "Műszaki Rajztár", "Megnyitja a kiválasztott cikkszám nagyítható műszaki rajzát.", None, tip_mode, p).clicked() {
                if let Some((_, item, _)) = &active_op_id {
                    action = OperatorAction::OpenDrawingForItem(item.clone());
                } else {
                    action = OperatorAction::Toast("Előbb válassz ki egy műveletet!".into(), true);
                }
            }

            let b_prt = ui.button("🖨 Félkész címke nyomtatás");
            if attach_tooltip(b_prt, "Hálózati Címkenyomtatás", "QR-kódos félkész/JOB címke küldése Zebra ZPL (TCP 9100) vagy IPP nyomtatóra.", None, tip_mode, p).clicked() {
                if let Some((oid, _, label)) = &active_op_id {
                    state.print_op_id = *oid;
                    state.print_op_label = label.clone();
                    state.print_qty = "10".into();
                    state.print_lot_ref = "0".into();
                    state.print_copies = 1;
                    state.print_zpl_preview = None;
                    state.print_modal_open = true;
                } else {
                    action = OperatorAction::Toast("Előbb válassz ki egy műveletet!".into(), true);
                }
            }

            let b_fault = ui.button(egui::RichText::new("🚨 Gép meghibásodott").strong().color(p.red));
            if attach_tooltip(
                b_fault,
                "Gépmeghibásodás azonnali jelentése",
                "Karbantartási vészjelzés küldése erre a gépre (igény szerint azonnali műszaki leállítással).",
                None,
                tip_mode,
                p,
            )
            .clicked()
            {
                let first_active = state.active_jobs.first();
                state.ticket_op_id = active_op_id.as_ref().map(|x| x.0);
                state.ticket_job_id = first_active.map(|j| j.id);
                state.ticket_category = "MAINTENANCE".into();
                state.ticket_priority = "PRODUCTION_STOPPED".into();
                state.ticket_title = format!("Gép meghibásodás — {}", current_ws);
                state.ticket_desc.clear();
                state.ticket_also_start_downtime = first_active.is_some();
                state.ticket_modal_open = true;
            }

            let b_tkt = ui.button("🔧 Hibabejelentés");
            if attach_tooltip(b_tkt, "Hibabejelentés indítása", "Karbantartási, informatikai, minőségi vagy logisztikai probléma bejelentése.", None, tip_mode, p).clicked() {
                state.ticket_op_id = active_op_id.as_ref().map(|x| x.0);
                state.ticket_job_id = None;
                state.ticket_category = "MAINTENANCE".into();
                state.ticket_priority = "NORMAL".into();
                state.ticket_title.clear();
                state.ticket_desc.clear();
                state.ticket_also_start_downtime = false;
                state.ticket_modal_open = true;
            }

            let b_meo_call = ui.button(egui::RichText::new("📞 MEO Hívás").strong().color(p.accent));
            if attach_tooltip(
                b_meo_call,
                "MEO Ellenőr behívása",
                "Jelzés küldése az összes MEO ellenőrnek adott GYR-hez vagy művelethez; valós időben látod ki veszi fel és mit jegyzőkönyvez.",
                None,
                tip_mode,
                p,
            )
            .clicked()
            {
                if let Some(j) = state.active_jobs.iter().find(|j| Some(j.id) == state.selected_job_id).or_else(|| state.active_jobs.first()) {
                    action = OperatorAction::OpenMeoCallModal {
                        gyr_id: j.gyr_id.clone(),
                        gyr_number: j.gyr_number.clone(),
                        op_id: Some(j.operation_id),
                        ws: j.workstation_code.clone(),
                    };
                } else if let Some(op) = state.selected_op_id.and_then(|id| state.operations.iter().find(|o| o.id == id)) {
                    action = OperatorAction::OpenMeoCallModal {
                        gyr_id: op.gyr_id.clone(),
                        gyr_number: op.gyr_number.clone(),
                        op_id: Some(op.id),
                        ws: op.workstation_code.clone(),
                    };
                } else {
                    action = OperatorAction::OpenMeoCallModal {
                        gyr_id: state.operations.first().map(|o| o.gyr_id.clone()).unwrap_or_default(),
                        gyr_number: state.operations.first().map(|o| o.gyr_number.clone()).unwrap_or_default(),
                        op_id: None,
                        ws: current_ws.to_string(),
                    };
                }
            }
        });
    });

    // Élő MEO ellenőrzési kérések státuszsávja (dolgozónak visszajelzés, ki vette fel / zárta le)
    let visible_calls: Vec<MeoCallDto> = state
        .meo_calls
        .iter()
        .filter(|c| {
            c.requested_by_operator_id == my_operator_id
                || c.workstation_code.eq_ignore_ascii_case(current_ws)
                || c.status == "OPEN"
                || c.status == "CLAIMED"
        })
        .take(4)
        .cloned()
        .collect();
    if !visible_calls.is_empty() {
        ui.add_space(4.0);
        card_frame(p).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("📞 MEO ELLENŐRZÉSI KÉRÉSEK ÁLLAPOTA:").strong().size(11.5).color(p.accent));
                for c in &visible_calls {
                    let (st_col, st_txt) = match c.status.as_str() {
                        "OPEN" => (p.amber, "🟡 MEO-ra vár".to_string()),
                        "CLAIMED" => (p.accent, format!("🔵 Felvette: {}", c.claimed_by_name.as_deref().unwrap_or("MEO"))),
                        "COMPLETED" => match c.resolution_status.as_deref() {
                            Some("HOLD") => (p.red, "🔴 ZÁROLVA".to_string()),
                            Some("FAILED") => (p.red, "❌ MEGTAGADVA".to_string()),
                            _ => (p.green, "🟢 JEGYZŐKÖNYVEZVE OK".to_string()),
                        },
                        _ => (p.text_secondary, "⚪ Visszavonva".to_string()),
                    };
                    let target_lbl = if let Some(n) = c.op_number {
                        format!("GYR {} #{}", c.gyr_number, n)
                    } else {
                        format!("GYR {} (Teljes)", c.gyr_number)
                    };
                    pill_badge(ui, &format!("{target_lbl} → {st_txt}"), st_col, p);
                    if (c.status == "OPEN" || c.status == "CLAIMED") && c.requested_by_operator_id == my_operator_id {
                        if ui.small_button("✖").on_hover_text("MEO kérés visszavonása").clicked() {
                            if api.post::<_, MeoCallDto>(&format!("/api/v1/meo/calls/{}/cancel", c.id), &json!({})).is_ok() {
                                let _ = state.refresh(api);
                            }
                        }
                    }
                }
            });
        });
    }

    ui.add_space(6.0);

    // === 3. LOWER PANEL: FILTERABLE WORK QUEUE (DEPARTMENT-SCOPED & REALTIME) ===
    card_frame(p).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("MŰVELETEK LISTÁJA (KERESÉS & MUNKÁBA VÉTEL)")
                    .strong()
                    .size(13.0)
                    .color(p.text_secondary),
            );
            let ws_scope_clicked = ui.selectable_label(state.dept_scope == "WS" || state.dept_scope.is_empty(), format!("📍 Csak gépcsoport: {current_ws}")).clicked();
            let hall_scope_clicked = ui.selectable_label(state.dept_scope == "HALL", "🏢 Teljes csarnok").clicked();
            let all_scope_clicked = ui.selectable_label(state.dept_scope == "ALL", "🌐 Összes üzem").clicked();
            if ws_scope_clicked {
                state.dept_scope = "WS".into();
                let _ = state.refresh_for_ws(api, current_ws);
            } else if hall_scope_clicked {
                state.dept_scope = "HALL".into();
                let _ = state.refresh_for_ws(api, current_ws);
            } else if all_scope_clicked {
                state.dept_scope = "ALL".into();
                let _ = state.refresh_for_ws(api, current_ws);
            }
            if ui.checkbox(&mut state.include_closed, "Zártak is").changed() {
                let _ = state.refresh_for_ws(api, current_ws);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Szűrők törlése").clicked() {
                    state.filter_global.clear();
                    state.filter_gyr.clear();
                    state.filter_op.clear();
                    state.filter_item.clear();
                    state.filter_name.clear();
                    state.filter_ws.clear();
                    state.filter_due.clear();
                    state.filter_notes.clear();
                }
            });
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                [360.0, 26.0],
                egui::TextEdit::singleline(&mut state.filter_global)
                    .hint_text("🔍 Gyorskeresés bármely adatban (megnevezés, GYR, tételkód, művelet, határidő, megjegyzés)..."),
            );
            ui.add_sized([105.0, 24.0], egui::TextEdit::singleline(&mut state.filter_gyr).hint_text("GYR szám..."));
            ui.add_sized([120.0, 24.0], egui::TextEdit::singleline(&mut state.filter_op).hint_text("Művelet / szám..."));
            ui.add_sized([140.0, 24.0], egui::TextEdit::singleline(&mut state.filter_item).hint_text("Tételkód..."));
            ui.add_sized([175.0, 24.0], egui::TextEdit::singleline(&mut state.filter_name).hint_text("Megnevezés..."));
            ui.add_sized([115.0, 24.0], egui::TextEdit::singleline(&mut state.filter_ws).hint_text("Üzem / Gép..."));
            ui.add_sized([105.0, 24.0], egui::TextEdit::singleline(&mut state.filter_due).hint_text("Határidő..."));
            ui.add_sized([130.0, 24.0], egui::TextEdit::singleline(&mut state.filter_notes).hint_text("Státusz / Megj...."));
        });
        ui.add_space(4.0);

        let total_ops = state.operations.len();
        let filtered: Vec<OperationQueueDto> = state
            .operations
            .iter()
            .filter(|op| {
                if state.only_my_workstation && op.workstation_code != current_ws {
                    return false;
                }
                if !state.filter_global.trim().is_empty() {
                    let mach = op.machine_code.as_deref().unwrap_or("");
                    let notes = op.notes.as_deref().unwrap_or("");
                    let op_s = op.op_number.to_string();
                    let ops_hit = contains_hu(&op.gyr_number, &state.filter_global)
                        || contains_hu(&op.gyr_id, &state.filter_global)
                        || contains_hu(&op_s, &state.filter_global)
                        || contains_hu(&op.op_name, &state.filter_global)
                        || contains_hu(&op.item_code, &state.filter_global)
                        || contains_hu(&op.item_name, &state.filter_global)
                        || contains_hu(&op.workstation_code, &state.filter_global)
                        || contains_hu(mach, &state.filter_global)
                        || contains_hu(&op.due_date, &state.filter_global)
                        || contains_hu(&op.status, &state.filter_global)
                        || contains_hu(notes, &state.filter_global);
                    if !ops_hit {
                        return false;
                    }
                }
                if !state.filter_gyr.is_empty()
                    && !contains_hu(&op.gyr_number, &state.filter_gyr)
                    && !contains_hu(&op.gyr_id, &state.filter_gyr)
                {
                    return false;
                }
                if !state.filter_op.is_empty()
                    && !contains_hu(&op.op_name, &state.filter_op)
                    && !op.op_number.to_string().contains(state.filter_op.trim())
                {
                    return false;
                }
                if !state.filter_item.is_empty()
                    && !contains_hu(&op.item_code, &state.filter_item)
                {
                    return false;
                }
                if !state.filter_name.is_empty()
                    && !contains_hu(&op.item_name, &state.filter_name)
                {
                    return false;
                }
                if !state.filter_ws.is_empty()
                    && !contains_hu(&op.workstation_code, &state.filter_ws)
                    && !contains_hu(op.machine_code.as_deref().unwrap_or(""), &state.filter_ws)
                {
                    return false;
                }
                if !state.filter_due.is_empty()
                    && !contains_hu(&op.due_date, &state.filter_due)
                {
                    return false;
                }
                if !state.filter_notes.is_empty()
                    && !contains_hu(&op.status, &state.filter_notes)
                    && !contains_hu(op.notes.as_deref().unwrap_or(""), &state.filter_notes)
                {
                    return false;
                }
                true
            })
            .cloned()
            .collect();

        ui.label(
            egui::RichText::new(format!(
                "Találatok: {} / {} művelet  ·  Tipp: az oszlopfejlécek jobb szélét húzva az oszlopszélesség szabadon állítható.",
                filtered.len(),
                total_ops
            ))
            .size(11.0)
            .color(p.text_secondary),
        );
        ui.add_space(4.0);

        let today_str = Local::now().format("%Y-%m-%d").to_string();
        egui::ScrollArea::horizontal().id_salt("op_queue_hscroll").show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("op_queue_vscroll").max_height(280.0).show(ui, |ui| {
                egui::Grid::new("op_queue_grid")
                    .striped(true)
                    .min_row_height(32.0)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        let w = resizable_table_header(
                            ui,
                            "op_queue_grid_v2",
                            &[
                                ("GYR szám", 118.0),
                                ("Műv.", 48.0),
                                ("Művelet neve", 135.0),
                                ("Tételkód", 130.0),
                                ("Megnevezés", 185.0),
                                ("Üzem / Gép", 105.0),
                                ("Telj. határidő", 98.0),
                                ("Haladás (Kész / Össz)", 165.0),
                                ("Alkatrészek (Készlet)", 175.0),
                                ("Aktív dolgozók", 105.0),
                                ("Munkába vétel", 265.0),
                            ],
                            p,
                        );

                        for op in filtered {
                            let is_sel = state.selected_op_id == Some(op.id);
                            col_cell(ui, w[0], |ui| {
                                ui.horizontal(|ui| {
                                    if op.is_urgent {
                                        pill_badge(ui, "⚡ SÜRGŐS", p.red, p);
                                    }
                                    if ui
                                        .selectable_label(
                                            is_sel,
                                            egui::RichText::new(format!("{} ({})", op.gyr_number, op.gyr_id))
                                                .monospace()
                                                .size(11.5),
                                        )
                                        .clicked()
                                    {
                                        state.selected_op_id = Some(op.id);
                                    }
                                });
                            });
                            col_cell(ui, w[1], |ui| {
                                ui.label(egui::RichText::new(op.op_number.to_string()).monospace());
                            });
                            col_cell(ui, w[2], |ui| {
                                ui.label(&op.op_name).on_hover_text(op.notes.as_deref().unwrap_or(&op.op_name));
                            });
                            col_cell(ui, w[3], |ui| {
                                ui.label(egui::RichText::new(&op.item_code).monospace().size(11.5));
                            });
                            col_cell(ui, w[4], |ui| {
                                ui.label(&op.item_name).on_hover_text(&op.item_name);
                            });
                            col_cell(ui, w[5], |ui| {
                                let ws_txt = if let Some(m) = &op.machine_code {
                                    format!("{} / {}", op.workstation_code, m)
                                } else {
                                    op.workstation_code.clone()
                                };
                                ui.label(egui::RichText::new(ws_txt).monospace().size(11.5).color(p.accent));
                            });
                            col_cell(ui, w[6], |ui| {
                                let due_col = if !op.due_date.is_empty() && op.due_date < today_str && op.open_qty > 0.0 {
                                    p.red
                                } else if op.due_date == today_str && op.open_qty > 0.0 {
                                    p.amber
                                } else {
                                    p.text_primary
                                };
                                ui.colored_label(
                                    due_col,
                                    egui::RichText::new(if op.due_date.is_empty() { "-" } else { &op.due_date })
                                        .monospace()
                                        .size(11.5)
                                        .strong(),
                                );
                            });
                            col_cell(ui, w[7], |ui| {
                                let denom = if op.ordered_qty > 0.0 {
                                    op.ordered_qty
                                } else {
                                    (op.completed_qty + op.open_qty).max(1.0)
                                };
                                let pct = ((op.completed_qty / denom) * 100.0).clamp(0.0, 100.0);
                                let prog_col = if op.open_qty <= 0.0 {
                                    p.green
                                } else if op.completed_qty > 0.0 {
                                    p.accent
                                } else {
                                    p.text_primary
                                };
                                let txt = if op.scrap_qty > 0.0 {
                                    format!("{:.0}/{:.0} {} ({:.0}% · Ny:{:.0} · S:{:.0})", op.completed_qty, denom, op.unit, pct, op.open_qty, op.scrap_qty)
                                } else {
                                    format!("{:.0}/{:.0} {} ({:.0}% · Ny:{:.0})", op.completed_qty, denom, op.unit, pct, op.open_qty)
                                };
                                ui.colored_label(prog_col, egui::RichText::new(txt).monospace().size(11.0).strong())
                                    .on_hover_text(format!("Kész: {} {} | Rendelt: {} {} | Nyitott: {} {} | Selejt: {} {}", op.completed_qty, op.unit, op.ordered_qty, op.unit, op.open_qty, op.unit, op.scrap_qty, op.unit));
                            });
                            col_cell(ui, w[8], |ui| {
                                if op.bom_summary.is_empty() {
                                    ui.label(egui::RichText::new("-").color(p.text_secondary));
                                } else {
                                    let summary_txt = op
                                        .bom_summary
                                        .iter()
                                        .map(|b| format!("{} x{:.1} (Készlet: {:.1})", b.component_item_name, b.required_for_open_qty, b.available_stock))
                                        .collect::<Vec<_>>()
                                        .join(", ");
                                    let all_ok = op.bom_summary.iter().all(|b| b.available_stock >= b.required_for_open_qty);
                                    let any_neg_ok = op.bom_summary.iter().any(|b| b.allow_negative_stock);
                                    let col = if all_ok { p.green } else if any_neg_ok { p.amber } else { p.red };
                                    ui.colored_label(col, egui::RichText::new(&summary_txt).size(11.0))
                                        .on_hover_text(summary_txt);
                                }
                            });
                            col_cell(ui, w[9], |ui| {
                                ui.label(
                                    egui::RichText::new(if op.active_operators.is_empty() { "-".into() } else { op.active_operators.join(", ") })
                                        .size(11.5)
                                        .color(if op.active_operators.is_empty() { p.text_secondary } else { p.green }),
                                );
                            });
                            col_cell(ui, w[10], |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                ui.horizontal(|ui| {
                                    if let Some(hold_msg) = &op.quality_hold_reason {
                                        pill_badge(ui, "ZÁROLVA", p.red, p);
                                        ui.add_enabled_ui(false, |ui| {
                                            let _ = ui.button("+ Felvesz").on_disabled_hover_text(format!(
                                                "MEO minőségi zárolás aktív:\n{hold_msg}"
                                            ));
                                        });
                                    } else {
                                        let take_btn = ui.button(egui::RichText::new("+ Felvesz").strong().color(p.accent));
                                        if attach_tooltip(
                                            take_btn,
                                            "Munkába vétel",
                                            "Elindítja a műveletet ezen a terminálon (azonos GYR-en belül több folyamat is felvehető).",
                                            Some("F2"),
                                            tip_mode,
                                            p,
                                        )
                                        .clicked()
                                        {
                                            action = start_job_with_offline(state, api, op.id, current_ws, my_operator_id, Vec::new());
                                        }

                                        let team_btn = ui.button("Csapat");
                                        if attach_tooltip(
                                            team_btn,
                                            "Munkafelvétel több kollegával",
                                            "Kiválaszthatsz szabad kollegákat is, akik együtt kezdik meg ezt a műveletet.",
                                            None,
                                            tip_mode,
                                            p,
                                        )
                                        .clicked()
                                        {
                                            let _ = state.refresh(api);
                                            state.crew_modal_op_id = Some(op.id);
                                            state.crew_modal_title = format!("Csapat munkába vétele — {} / {}", op.gyr_number, op.op_name);
                                            state.crew_modal_is_attach = false;
                                            state.crew_selected_ids.clear();
                                        }
                                    }
                                    if op.is_key_op {
                                        let fai_lbl = if op.fai_passed {
                                            egui::RichText::new("FAI").strong().color(p.green)
                                        } else {
                                            egui::RichText::new("FAI").strong().color(p.amber)
                                        };
                                        if ui.button(fai_lbl).on_hover_text("MEO Első Darab (FAI) jóváhagyás").clicked() {
                                            state.fai_modal_op = Some(op.clone());
                                            state.fai_measured = "OK / Tűrésen belül".into();
                                            state.fai_note.clear();
                                            state.fai_passed = true;
                                            state.fai_pin_or_qr.clear();
                                        }
                                    }
                                    if ui
                                        .button(egui::RichText::new("📞 MEO").color(p.accent))
                                        .on_hover_text("MEO ellenőrzés kérése ehhez a művelethez / GYR-hez")
                                        .clicked()
                                    {
                                        action = OperatorAction::OpenMeoCallModal {
                                            gyr_id: op.gyr_id.clone(),
                                            gyr_number: op.gyr_number.clone(),
                                            op_id: Some(op.id),
                                            ws: op.workstation_code.clone(),
                                        };
                                    }
                                });
                            });
                            ui.end_row();
                        }
                    });
            });
        });
    });
    });

    // === MODAL: MULTI-OPERATOR CREW SELECTION ===
    if let Some(op_id) = state.crew_modal_op_id {
        let mut open = true;
        egui::Window::new(&state.crew_modal_title)
            .open(&mut open)
            .collapsible(false)
            .default_width(480.0)
            .show(ui.ctx(), |ui| {
                ui.label(egui::RichText::new("Csak a jelenleg szabad (munkában nem lévő) kollegák vehetők fel:").color(p.text_secondary));
                ui.separator();
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for u in &state.directory {
                        if u.id == my_operator_id || !u.active {
                            continue;
                        }
                        let mut checked = state.crew_selected_ids.contains(&u.id);
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(!u.busy_in_job, |ui| {
                                if ui.checkbox(&mut checked, format!("{} — {}", u.code, u.full_name)).changed() {
                                    if checked {
                                        state.crew_selected_ids.push(u.id);
                                    } else {
                                        state.crew_selected_ids.retain(|id| *id != u.id);
                                    }
                                }
                            });
                            if u.busy_in_job {
                                ui.colored_label(p.amber, format!("[Munkában: {}]", u.current_job_label.as_deref().unwrap_or("Aktív")));
                            } else {
                                ui.colored_label(p.green, "[Szabad]");
                            }
                            if u.olm_clocked_in {
                                ui.label(egui::RichText::new("OLM ✓").size(11.0).color(p.green));
                            } else {
                                ui.label(egui::RichText::new("Nincs OLM").size(11.0).color(p.text_secondary));
                            }
                        });
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let lbl = if state.crew_modal_is_attach { "✓ Kollegák csatolása" } else { "✓ Munkába vétel csapattal" };
                    if ui.button(egui::RichText::new(lbl).strong().color(p.green)).clicked() {
                        let res: Result<(), String> = if state.crew_modal_is_attach {
                            api.post::<_, serde_json::Value>(
                                &format!("/api/v1/mes/operations/{op_id}/attach-crew"),
                                &AttachCrewRequest { operator_ids: state.crew_selected_ids.clone() },
                            ).map(|_| ())
                        } else {
                            api.post::<_, ActiveJobDto>(
                                "/api/v1/mes/jobs/start",
                                &StartJobRequest {
                                    operation_id: op_id,
                                    workstation_code: Some(current_ws.to_string()),
                                    co_operator_ids: state.crew_selected_ids.clone(),
                                },
                            ).map(|_| ())
                        };
                        match res {
                            Ok(_) => {
                                state.crew_modal_op_id = None;
                                let _ = state.refresh(api);
                                action = OperatorAction::Toast("Csapat sikeresen felvéve a munkára!".into(), false);
                            }
                            Err(e) => action = OperatorAction::Toast(e, true),
                        }
                    }
                    if ui.button("Mégse").clicked() {
                        state.crew_modal_op_id = None;
                    }
                });
            });
        if !open {
            state.crew_modal_op_id = None;
        }
    }

    // === MODAL: DETACH COLLEAGUE WITH PRODUCED QUANTITY ===
    if let Some(member) = state.detach_modal_member.clone() {
        let mut open = true;
        egui::Window::new(format!("Kollega leválasztása — {} ({})", member.operator_code, member.operator_name))
            .open(&mut open)
            .collapsible(false)
            .default_width(460.0)
            .show(ui.ctx(), |ui| {
                ui.label(format!("Művelet: {}", state.detach_modal_job_label));
                ui.colored_label(p.accent, "Add meg a kollega által addig elkészített mennyiséget! A többi kollega munkája tovább fut.");
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Addig elkészült jó db:");
                    ui.add_sized([90.0, 24.0], egui::TextEdit::singleline(&mut state.detach_good_qty));
                    ui.label("Selejt db:");
                    ui.add_sized([80.0, 24.0], egui::TextEdit::singleline(&mut state.detach_scrap_qty));
                });
                ui.horizontal(|ui| {
                    ui.label("Selejt OK-kód:");
                    egui::ComboBox::from_id_salt("detach_scrap_combo")
                        .selected_text(&state.detach_scrap_reason)
                        .show_ui(ui, |ui| {
                            for sr in &state.scrap_reasons {
                                ui.selectable_value(&mut state.detach_scrap_reason, sr.code.clone(), format!("{} - {}", sr.code, sr.description));
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Megjegyzés:");
                    ui.text_edit_singleline(&mut state.detach_notes);
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(egui::RichText::new("✓ Leválasztás és részlejelentés").strong().color(p.amber)).clicked() {
                        let gq: f64 = state.detach_good_qty.replace(',', ".").parse().unwrap_or(0.0);
                        let sq: f64 = state.detach_scrap_qty.replace(',', ".").parse().unwrap_or(0.0);
                        let req = DetachOperatorRequest {
                            active_job_id: member.active_job_id,
                            good_qty: gq,
                            scrap_qty: sq,
                            scrap_reason_code: if sq > 0.0 { Some(state.detach_scrap_reason.clone()) } else { None },
                            notes: if state.detach_notes.is_empty() { None } else { Some(state.detach_notes.clone()) },
                        };
                        match api.post::<_, ReportProductionResponse>("/api/v1/mes/jobs/detach", &req) {
                            Ok(resp) => {
                                state.detach_modal_member = None;
                                let _ = state.refresh(api);
                                action = OperatorAction::Toast(
                                    format!("{} leválasztva! Rögzített idő: {}, Új nyitott db: {}", member.operator_code, format_duration(resp.net_duration_seconds), resp.new_open_qty),
                                    false,
                                );
                            }
                            Err(e) => action = OperatorAction::Toast(e, true),
                        }
                    }
                    if ui.button("Mégse").clicked() {
                        state.detach_modal_member = None;
                    }
                });
            });
        if !open {
            state.detach_modal_member = None;
        }
    }

    // === MODAL: REPORT PRODUCTION ===
    if let Some(job) = state.report_modal_job.clone() {
        let mut open = true;
        egui::Window::new(format!("Lejelentés — {} / {} ({})", job.gyr_number, job.op_number, job.op_name))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(700.0)
            .show(ui.ctx(), |ui| {
                ui.label(format!("Tétel: {} — {}  |  Nyitott mennyiség: {} db", job.item_code, job.item_name, job.open_qty));
                ui.separator();

                ui.horizontal_wrapped(|ui| {
                    ui.label("Elkészült mennyiség:");
                    for delta in [-10.0_f64, -1.0] {
                        let lbl = if delta < 0.0 { format!("{}", delta as i64) } else { format!("+{}", delta as i64) };
                        if ui.button(lbl).clicked() {
                            let cur: f64 = state.report_good_qty.replace(',', ".").parse().unwrap_or(0.0);
                            state.report_good_qty = format!("{}", (cur + delta).max(0.0));
                        }
                    }
                    ui.add_sized([82.0, 26.0], egui::TextEdit::singleline(&mut state.report_good_qty));
                    for delta in [1.0_f64, 10.0] {
                        if ui.button(format!("+{}", delta as i64)).clicked() {
                            let cur: f64 = state.report_good_qty.replace(',', ".").parse().unwrap_or(0.0);
                            state.report_good_qty = format!("{}", (cur + delta).max(0.0));
                        }
                    }
                    if ui.small_button(format!("Max ({})", job.open_qty)).clicked() {
                        state.report_good_qty = format!("{}", job.open_qty.max(0.0));
                    }
                    ui.separator();
                    ui.label("Selejt:");
                    ui.add_sized([70.0, 26.0], egui::TextEdit::singleline(&mut state.report_scrap_qty));
                    ui.label("OK-kód:");
                    egui::ComboBox::from_id_salt("scrap_reason_combo")
                        .selected_text(&state.report_scrap_reason)
                        .show_ui(ui, |ui| {
                            for sr in &state.scrap_reasons {
                                ui.selectable_value(&mut state.report_scrap_reason, sr.code.clone(), format!("{} - {}", sr.code, sr.description));
                            }
                        });
                });

                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.report_close_job, "Munka lezárása az aktívak közül");
                    ui.label("Bevételezés raktárba (opc.):");
                    ui.add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut state.report_receive_wh).hint_text("pl. KULSO-RAKT"));
                });
                ui.horizontal(|ui| {
                    ui.label("Megjegyzés:");
                    ui.text_edit_singleline(&mut state.report_notes);
                });

                if !state.report_bom.is_empty() {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("BEÉPÜLŐ ALKATRÉSZEK (DBJ & LOT/REF FOGYASZTÁS)").strong().color(p.accent));
                    let good_v: f64 = state.report_good_qty.replace(',', ".").parse().unwrap_or(0.0);
                    let scrap_v: f64 = state.report_scrap_qty.replace(',', ".").parse().unwrap_or(0.0);
                    let tot_v = good_v + scrap_v;

                    for (comp_idx, comp) in state.report_bom.iter().enumerate() {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!(
                                    "{} ({})  •  Szükséges: {:.2} {}  •  Össz. készlet: {:.2}",
                                    comp.component_item_code,
                                    comp.component_item_name,
                                    comp.qty_per_unit * tot_v,
                                    comp.unit,
                                    comp.total_free_stock
                                )).strong());
                                if comp.allow_negative_stock {
                                    ui.colored_label(p.amber, "[Negatív készlet OK]");
                                } else {
                                    ui.colored_label(p.text_secondary, "[Negatív tiltott]");
                                }
                                if ui.button("+ LOT bontás").clicked() {
                                    if let Some(l) = comp.available_lots.first() {
                                        state.report_lot_splits.push((comp_idx, l.id, "0".into(), "0".into()));
                                    }
                                }
                            });
                            for split in state.report_lot_splits.iter_mut().filter(|s| s.0 == comp_idx) {
                                ui.horizontal(|ui| {
                                    let sel_lot_txt = comp
                                        .available_lots
                                        .iter()
                                        .find(|l| l.id == split.1)
                                        .map(|l| format!("{} / {} (Szabad: {})", l.warehouse_code, l.lot_ref, l.free_qty))
                                        .unwrap_or_else(|| "Válassz LOT-ot".into());
                                    egui::ComboBox::from_id_salt(format!("lot_{comp_idx}_{}", split.1))
                                        .selected_text(sel_lot_txt)
                                        .show_ui(ui, |ui| {
                                            for l in &comp.available_lots {
                                                ui.selectable_value(
                                                    &mut split.1,
                                                    l.id,
                                                    format!("{} / {} (Szabad: {})", l.warehouse_code, l.lot_ref, l.free_qty),
                                                );
                                            }
                                        });
                                    ui.label("Beadandó:");
                                    ui.add_sized([70.0, 22.0], egui::TextEdit::singleline(&mut split.2));
                                    ui.label("Hulladék:");
                                    ui.add_sized([60.0, 22.0], egui::TextEdit::singleline(&mut split.3));
                                });
                            }
                        });
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(egui::RichText::new("✓ Lejelentés mentése").strong().color(p.green)).clicked() {
                        let good_qty: f64 = state.report_good_qty.replace(',', ".").parse().unwrap_or(0.0);
                        let scrap_qty: f64 = state.report_scrap_qty.replace(',', ".").parse().unwrap_or(0.0);
                        let consumptions: Vec<LotConsumptionInput> = state
                            .report_lot_splits
                            .iter()
                            .filter_map(|(_, lot_id, q_s, sc_s)| {
                                let q = q_s.replace(',', ".").parse::<f64>().unwrap_or(0.0);
                                let sc = sc_s.replace(',', ".").parse::<f64>().unwrap_or(0.0);
                                if q > 0.0 || sc > 0.0 {
                                    Some(LotConsumptionInput { lot_id: *lot_id, qty: q, scrap_qty: sc })
                                } else {
                                    None
                                }
                            })
                            .collect();

                        let req = ReportProductionRequest {
                            active_job_id: job.id,
                            good_qty,
                            scrap_qty,
                            scrap_reason_code: if scrap_qty > 0.0 { Some(state.report_scrap_reason.clone()) } else { None },
                            notes: if state.report_notes.is_empty() { None } else { Some(state.report_notes.clone()) },
                            consumptions,
                            close_job: state.report_close_job,
                            receive_to_warehouse: if state.report_receive_wh.trim().is_empty() { None } else { Some(state.report_receive_wh.trim().to_string()) },
                        };
                        match api.post::<_, ReportProductionResponse>("/api/v1/mes/report", &req) {
                            Ok(resp) => {
                                let mut msg = format!(
                                    "Lejelentve! Nettó idő: {} (Szünet levonva: {}s, SMED levonva: {}s)",
                                    format_duration(resp.net_duration_seconds),
                                    resp.break_deducted_seconds,
                                    resp.setup_deducted_seconds
                                );
                                if let Some(tp) = resp.generated_takt_proposal {
                                    msg.push_str(&format!(
                                        " | Új Taktidő javaslat: {}s -> {}s ({:+.1}%)",
                                        tp.configured_sec, tp.learned_sec, tp.deviation_percent
                                    ));
                                }
                                state.report_modal_job = None;
                                let _ = state.refresh(api);
                                action = OperatorAction::Toast(msg, false);
                            }
                            Err(e) => {
                                if is_network_error(&e) {
                                    // Optimista helyi frissítés, hogy offline módban is pontos maradjon a terminál
                                    if let Some(op_item) = state.operations.iter_mut().find(|o| o.id == job.operation_id) {
                                        op_item.completed_qty += good_qty;
                                        op_item.scrap_qty += scrap_qty;
                                        op_item.open_qty = (op_item.open_qty - (good_qty + scrap_qty)).max(0.0);
                                    }
                                    if state.report_close_job {
                                        state.active_jobs.retain(|j| j.id != job.id);
                                    } else if let Some(aj) = state.active_jobs.iter_mut().find(|j| j.id == job.id) {
                                        aj.completed_qty += good_qty;
                                        aj.scrap_qty += scrap_qty;
                                        aj.open_qty = (aj.open_qty - (good_qty + scrap_qty)).max(0.0);
                                    }
                                    let lbl = format!("Lejelentés (GYR {} | Jó: {})", job.gyr_number, good_qty);
                                    let body_val = serde_json::to_value(&req).unwrap_or_else(|_| json!({}));
                                    state.report_modal_job = None;
                                    action = OperatorAction::EnqueueOffline("/api/v1/mes/report".into(), body_val, lbl, None);
                                } else {
                                    action = OperatorAction::Toast(e, true);
                                }
                            }
                        }
                    }
                    if ui.button("Mégse").clicked() {
                        state.report_modal_job = None;
                    }
                });
            });
        if !open {
            state.report_modal_job = None;
        }
    }

    // Downtime Reason Modal
    if state.dt_modal_open {
        let mut open = true;
        egui::Window::new("Állásidő indítása — Válassz ok-kódot")
            .open(&mut open)
            .collapsible(false)
            .default_width(480.0)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Megjegyzés:");
                    ui.text_edit_singleline(&mut state.dt_notes);
                });
                ui.separator();
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for dr in state.downtime_reasons.clone() {
                        let label = format!("{:<4} | {}  [{}]", dr.code, dr.description, dr.category);
                        if ui.button(egui::RichText::new(label).monospace()).clicked() {
                            let req = StartDowntimeRequest {
                                active_job_id: state.dt_target_job_id,
                                workstation_code: state.dt_target_ws.clone(),
                                reason_code: dr.code.clone(),
                                notes: if state.dt_notes.is_empty() { None } else { Some(state.dt_notes.clone()) },
                            };
                            match api.post::<_, serde_json::Value>("/api/v1/mes/downtime/start", &req) {
                                Ok(_) => {
                                    state.dt_modal_open = false;
                                    state.dt_notes.clear();
                                    let _ = state.refresh(api);
                                    action = OperatorAction::Toast(format!("Állásidő elindítva: {} - {}", dr.code, dr.description), false);
                                }
                                Err(e) if is_network_error(&e) => {
                                    if let Some(aj_id) = state.dt_target_job_id {
                                        if let Some(j) = state.active_jobs.iter_mut().find(|x| x.id == aj_id) {
                                            j.status = "DOWNTIME".into();
                                            j.active_downtime_reason = Some(format!("{} - {}", dr.code, dr.description));
                                        }
                                    }
                                    state.dt_modal_open = false;
                                    state.dt_notes.clear();
                                    let body_val = serde_json::to_value(&req).unwrap_or_else(|_| json!({}));
                                    action = OperatorAction::EnqueueOffline(
                                        "/api/v1/mes/downtime/start".into(),
                                        body_val,
                                        format!("Állásidő indítás ({})", dr.code),
                                        None,
                                    );
                                }
                                Err(e) => action = OperatorAction::Toast(e, true),
                            }
                        }
                    }
                });
            });
        if !open {
            state.dt_modal_open = false;
        }
    }

    // BOM Preview Modal
    if state.bom_modal_open {
        let mut open = true;
        egui::Window::new(format!("DBJ Alkatrészek — {}", state.bom_modal_title))
            .open(&mut open)
            .default_width(540.0)
            .show(ui.ctx(), |ui| {
                if state.bom_preview.is_empty() {
                    ui.label("Ehhez a művelethez nincs rögzített beépülő anyag.");
                } else {
                    for comp in &state.bom_preview {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("{} — {} ({} {}/db)", comp.component_item_code, comp.component_item_name, comp.qty_per_unit, comp.unit)).strong());
                                ui.colored_label(
                                    if comp.allow_negative_stock { p.amber } else { p.text_secondary },
                                    if comp.allow_negative_stock { "[Negatív készlet engedélyezett]" } else { "[Negatív tiltott]" },
                                );
                            });
                            for lot in &comp.available_lots {
                                ui.label(egui::RichText::new(format!("  • {} | LOT: {} | Szabad készlet: {}", lot.warehouse_code, lot.lot_ref, lot.free_qty)).monospace().size(12.0));
                            }
                        });
                    }
                }
            });
        if !open {
            state.bom_modal_open = false;
        }
    }

    // Comments Modal
    if state.comment_modal_open {
        let mut open = true;
        egui::Window::new(format!("Megjegyzések — {} #{}", state.comment_entity_type, state.comment_entity_id))
            .open(&mut open)
            .default_width(520.0)
            .show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    for c in &state.comments_list {
                        let frame = egui::Frame::none()
                            .fill(if c.is_pinned_warning { p.amber.gamma_multiply(0.15) } else { p.bg_elevated })
                            .stroke(egui::Stroke::new(1.0_f32, if c.is_pinned_warning { p.amber } else { p.border }))
                            .rounding(6.0)
                            .inner_margin(8.0);
                        frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if c.is_pinned_warning {
                                    ui.colored_label(p.amber, "⚠ FIGYELMEZTETÉS");
                                }
                                ui.label(egui::RichText::new(format!("{} ({})", c.author_name, c.author_code)).strong().size(12.0));
                                ui.label(egui::RichText::new(c.created_at.format("%m-%d %H:%M").to_string()).monospace().size(11.0).color(p.text_secondary));
                            });
                            ui.label(&c.body);
                        });
                        ui.add_space(4.0);
                    }
                });
                ui.separator();
                ui.text_edit_multiline(&mut state.new_comment_body);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.new_comment_warning, "⚠ Kiemelt figyelmeztetés a következő műszaknak");
                    if ui.button("Küldés").clicked() && !state.new_comment_body.trim().is_empty() {
                        match api.post::<_, serde_json::Value>(
                            "/api/v1/comments",
                            &json!({
                                "entity_type": state.comment_entity_type,
                                "entity_id": state.comment_entity_id,
                                "body": state.new_comment_body,
                                "is_pinned_warning": state.new_comment_warning,
                            }),
                        ) {
                            Ok(_) => {
                                state.new_comment_body.clear();
                                state.new_comment_warning = false;
                                let et = state.comment_entity_type.clone();
                                let eid = state.comment_entity_id.clone();
                                let _ = state.open_comments(api, &et, &eid);
                            }
                            Err(e) => action = OperatorAction::Toast(e, true),
                        }
                    }
                });
            });
        if !open {
            state.comment_modal_open = false;
        }
    }

    // Print Label Modal
    if state.print_modal_open {
        let mut open = true;
        egui::Window::new(format!("Félkész Címke Nyomtatás — {}", state.print_op_label))
            .open(&mut open)
            .default_width(500.0)
            .show(ui.ctx(), |ui| {
                let selected_printer_name = state
                    .printers
                    .iter()
                    .find(|pr| pr.id == state.print_printer_id)
                    .map(|pr| format!("{} ({}:{}) [{}]", pr.name, pr.ip_address, pr.port, if pr.online { "Elérhető" } else { "Nem elérhető" }))
                    .unwrap_or_else(|| "Nincs nyomtató".into());

                egui::ComboBox::from_label("Hálózati nyomtató")
                    .selected_text(selected_printer_name)
                    .show_ui(ui, |ui| {
                        for pr in &state.printers {
                            ui.selectable_value(
                                &mut state.print_printer_id,
                                pr.id,
                                format!("{} ({}:{}) [{}]", pr.name, pr.ip_address, pr.port, if pr.online { "Elérhető" } else { "Nem elérhető" }),
                            );
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("Mennyiség:");
                    ui.add_sized([80.0, 24.0], egui::TextEdit::singleline(&mut state.print_qty));
                    ui.label("LOT/REF:");
                    ui.add_sized([120.0, 24.0], egui::TextEdit::singleline(&mut state.print_lot_ref));
                    ui.label("Példány:");
                    ui.add(egui::DragValue::new(&mut state.print_copies).range(1..=50));
                });
                if ui.button("🖨 Címke küldése (ZPL TCP 9100)").clicked() {
                    let qty: f64 = state.print_qty.replace(',', ".").parse().unwrap_or(1.0);
                    let req = PrintLabelRequest {
                        printer_id: state.print_printer_id,
                        operation_id: state.print_op_id,
                        qty,
                        lot_ref: Some(state.print_lot_ref.clone()),
                        copies: state.print_copies,
                    };
                    match api.post::<_, serde_json::Value>("/api/v1/printers/print-label", &req) {
                        Ok(val) => {
                            let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or("Nyomtatva").to_string();
                            state.print_zpl_preview = val.get("zpl_preview").and_then(|v| v.as_str()).map(|s| s.to_string());
                            action = OperatorAction::Toast(msg, false);
                        }
                        Err(e) => action = OperatorAction::Toast(e, true),
                    }
                }
                if let Some(zpl) = &state.print_zpl_preview {
                    ui.separator();
                    ui.label("Generált Zebra ZPL parancs:");
                    ui.code(zpl);
                }
            });
        if !open {
            state.print_modal_open = false;
        }
    }

    // Gyors Hibabejelentés / Gépmeghibásodás ablak
    if state.ticket_modal_open {
        let mut open = true;
        egui::Window::new("Gépmeghibásodás / Hibabejelentés")
            .open(&mut open)
            .default_width(520.0)
            .show(ui.ctx(), |ui| {
                ui.label(egui::RichText::new(format!("Érintett munkahely: {current_ws}")).strong().color(p.accent));
                ui.label("Hiba rövid címe:");
                ui.text_edit_singleline(&mut state.ticket_title);
                ui.horizontal(|ui| {
                    egui::ComboBox::from_label("Kategória")
                        .selected_text(hu_ticket_category(&state.ticket_category))
                        .show_ui(ui, |ui| {
                            for c in ["MAINTENANCE", "IT_SYSTEM", "QUALITY", "LOGISTICS"] {
                                ui.selectable_value(&mut state.ticket_category, c.to_string(), hu_ticket_category(c));
                            }
                        });
                    egui::ComboBox::from_label("Sürgősség")
                        .selected_text(hu_ticket_priority(&state.ticket_priority))
                        .show_ui(ui, |ui| {
                            for pr in ["LOW", "NORMAL", "URGENT", "PRODUCTION_STOPPED"] {
                                ui.selectable_value(&mut state.ticket_priority, pr.to_string(), hu_ticket_priority(pr));
                            }
                        });
                });
                ui.label("Részletes leírás (mi romlott el?):");
                ui.text_edit_multiline(&mut state.ticket_desc);

                if state.ticket_job_id.is_some() {
                    ui.checkbox(
                        &mut state.ticket_also_start_downtime,
                        "⏸ Futó munka azonnali szüneteltetése GÉPHIBA állásidővel",
                    );
                }

                ui.add_space(6.0);
                if ui.button(egui::RichText::new("🚨 Hibabejelentés beküldése").strong().color(p.red)).clicked() && !state.ticket_title.trim().is_empty() {
                    let mut dt_ok = true;
                    if state.ticket_also_start_downtime {
                        if let Some(aj_id) = state.ticket_job_id {
                            let fault_reason = state
                                .downtime_reasons
                                .iter()
                                .find(|r| r.code == "1" || r.category.contains("Műszaki"))
                                .or_else(|| state.downtime_reasons.first())
                                .map(|r| r.code.clone())
                                .unwrap_or_else(|| "1".into());
                            if api.post::<_, serde_json::Value>(
                                "/api/v1/mes/downtime/start",
                                &StartDowntimeRequest {
                                    active_job_id: Some(aj_id),
                                    workstation_code: current_ws.to_string(),
                                    reason_code: fault_reason,
                                    notes: Some(format!("{}: {}", state.ticket_title, state.ticket_desc)),
                                },
                            ).is_err() {
                                dt_ok = false;
                            }
                        }
                    }

                    match api.post::<_, serde_json::Value>(
                        "/api/v1/tickets",
                        &json!({
                            "title": state.ticket_title,
                            "description": state.ticket_desc,
                            "category": state.ticket_category,
                            "priority": state.ticket_priority,
                            "workstation_code": current_ws,
                            "operation_id": state.ticket_op_id,
                        }),
                    ) {
                        Ok(_) => {
                            state.ticket_modal_open = false;
                            let _ = state.refresh(api);
                            let msg = if state.ticket_also_start_downtime && dt_ok {
                                "Géphiba ticket elküldve és műszaki állásidő elindítva!"
                            } else {
                                "Géphiba / Ticket létrehozva!"
                            };
                            action = OperatorAction::Toast(msg.into(), false);
                        }
                        Err(e) if is_network_error(&e) => {
                            let body_val = json!({
                                "title": state.ticket_title,
                                "description": state.ticket_desc,
                                "category": state.ticket_category,
                                "priority": state.ticket_priority,
                                "workstation_code": current_ws,
                                "operation_id": state.ticket_op_id,
                            });
                            let lbl = format!("Hibabejelentés ({})", state.ticket_title);
                            state.ticket_modal_open = false;
                            action = OperatorAction::EnqueueOffline("/api/v1/tickets".into(), body_val, lbl, None);
                        }
                        Err(e) => action = OperatorAction::Toast(e, true),
                    }
                }
            });
        if !open {
            state.ticket_modal_open = false;
        }
    }

    // MEO First Article Inspection (FAI) Modal
    if let Some(op_fai) = state.fai_modal_op.clone() {
        let mut open = true;
        egui::Window::new(format!("🧪 MEO Első Darab Ellenőrzés (FAI) — {}", op_fai.gyr_number))
            .open(&mut open)
            .default_width(440.0)
            .show(ui.ctx(), |ui| {
                ui.label(egui::RichText::new(format!("Művelet: {} {} ({})", op_fai.op_number, op_fai.op_name, op_fai.workstation_code)).strong());
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Mért érték / Eredmény:");
                    ui.add_sized([240.0, 22.0], egui::TextEdit::singleline(&mut state.fai_measured));
                });
                ui.horizontal(|ui| {
                    ui.label("Megjegyzés (opcionális):");
                    ui.add_sized([240.0, 22.0], egui::TextEdit::singleline(&mut state.fai_note));
                });
                ui.checkbox(&mut state.fai_passed, "✓ Első darab megfelelt (Sorozat indítható)");
                ui.horizontal(|ui| {
                    ui.label("MEO/Vezető PIN vagy QR:");
                    ui.add_sized([210.0, 22.0], egui::TextEdit::singleline(&mut state.fai_pin_or_qr).password(true).hint_text("vezeto123 / QR (ha nem vezető vagy)"));
                });
                ui.add_space(6.0);
                if ui.button("💾 MEO Jóváhagyás rögzítése").clicked() {
                    let req = ApproveFaiRequest {
                        operation_id: op_fai.id,
                        workstation_code: op_fai.workstation_code.clone(),
                        inspection_kind: Some("FIRST_ARTICLE".into()),
                        sample_qty: Some(1.0),
                        defect_qty: Some(if state.fai_passed { 0.0 } else { 1.0 }),
                        measured_value: state.fai_measured.clone(),
                        tolerance_note: if state.fai_note.trim().is_empty() { None } else { Some(state.fai_note.clone()) },
                        passed: state.fai_passed,
                        approver_pin_or_qr: if state.fai_pin_or_qr.trim().is_empty() { None } else { Some(state.fai_pin_or_qr.trim().to_string()) },
                        create_ticket: !state.fai_passed,
                        place_hold: false,
                        hold_scope_type: None,
                        cascade_related: false,
                        measurements: Vec::new(),
                        meo_request_id: None,
                    };
                    match api.post::<_, FaiRecordDto>("/api/v1/mes/fai/approve", &req) {
                        Ok(_) => {
                            state.fai_modal_op = None;
                            let _ = state.refresh(api);
                            action = OperatorAction::Toast("MEO Első Darab jóváhagyás elmentve!".into(), false);
                        }
                        Err(e) => action = OperatorAction::Toast(e, true),
                    }
                }
            });
        if !open {
            state.fai_modal_op = None;
        }
    }

    action
}
