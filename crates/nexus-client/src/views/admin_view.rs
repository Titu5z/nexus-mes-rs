use crate::api_client::ApiClient;
use crate::table_helper::{col_cell, resizable_table_header};
use crate::theme::{
    attach_tooltip, card_frame, hu_ai_provider, hu_proposal_status, hu_role_name, hu_tool_status,
    kpi_tile, pill_badge, subtle_frame, ThemePalette,
};
use nexus_core::models::*;
use nexus_core::permissions::all_permissions_catalog;
use nexus_core::themes::{find_theme_preset, DEFAULT_UI_THEME_KEY, UI_THEME_CATALOG};
use serde_json::json;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AdminSubTab {
    #[default]
    UsersAndRoles,
    Terminals,
    ProductionMaster,
    InfraAndReasons,
    QualityAndComp,
    SettingsAndBreaks,
    BackupAndUpdater,
    CsvEngine,
    AuditLog,
    ThemesAndUi,
    AiConsole,
}

pub struct AdminViewState {
    pub sub_tab: AdminSubTab,
    pub settings: SystemSettingsDto,
    pub plants: Vec<PlantDto>,
    pub halls: Vec<HallDto>,
    pub workstations: Vec<WorkstationDto>,
    pub directory: Vec<OperatorDirectoryDto>,
    pub roles: Vec<RoleDto>,
    pub items: Vec<ItemDto>,
    pub work_orders: Vec<WorkOrderDto>,
    pub operations: Vec<OperationQueueDto>,
    pub boms: Vec<BomComponentUpsertDto>,
    pub downtime_reasons: Vec<DowntimeReasonDto>,
    pub scrap_reasons: Vec<ScrapReasonDto>,
    pub printers: Vec<PrinterDto>,
    pub shifts: Vec<ShiftDto>,
    pub breaks: Vec<BreakDto>,
    pub audit_logs: Vec<AuditLogDto>,
    pub audit_verify: Option<AuditVerifyResponse>,
    pub server_log_lines: Vec<String>,

    // User & Role Forms
    pub op_code: String,
    pub op_name: String,
    pub op_pass: String,
    pub op_role: String,
    pub op_rfid: String,
    pub op_plant: String,
    pub op_active: bool,
    pub op_custom_perms: Vec<String>,
    pub selected_role_idx: usize,
    pub new_role_code: String,
    pub new_role_name: String,

    // Items / WO / Operations / BOM Forms
    pub item_code: String,
    pub item_name: String,
    pub item_unit: String,
    pub item_allow_neg: bool,

    pub wo_gyr_id: String,
    pub wo_gyr_num: String,
    pub wo_item_code: String,
    pub wo_qty: String,
    pub wo_due: String,
    pub wo_status: String,
    pub wo_radan: bool,

    pub mop_gyr_id: String,
    pub mop_num: String,
    pub mop_name: String,
    pub mop_ws: String,
    pub mop_std_takt: String,
    pub mop_setup_sec: String,
    pub mop_open_qty: String,
    pub mop_notes: String,

    pub bom_gyr_id: String,
    pub bom_op_num: String,
    pub bom_comp_code: String,
    pub bom_qty_per: String,

    // Infra / Reasons / Printers / Shifts / Breaks Forms
    pub plant_code: String,
    pub plant_name: String,
    pub plant_active: bool,

    pub hall_code: String,
    pub hall_name: String,
    pub hall_plant: String,
    pub hall_active: bool,

    pub new_ws_code: String,
    pub new_ws_name: String,
    pub new_ws_plant: String,
    pub new_ws_hall: String,
    pub new_ws_fx: String,
    pub new_ws_fy: String,
    pub new_ws_parallel: bool,
    pub new_ws_active: bool,

    pub dt_code: String,
    pub dt_desc: String,
    pub dt_cat: String,
    pub dt_planned: bool,
    pub dt_active: bool,

    pub scr_code: String,
    pub scr_desc: String,
    pub scr_cat: String,
    pub scr_active: bool,

    pub new_prt_name: String,
    pub new_prt_ip: String,
    pub new_prt_port: String,
    pub new_prt_ws: String,

    pub shf_code: String,
    pub shf_name: String,
    pub shf_start: String,
    pub shf_end: String,
    pub shf_mins: String,
    pub shf_active: bool,

    pub brk_edit_id: i64,
    pub new_brk_name: String,
    pub new_brk_hall: String,
    pub new_brk_shift: String,
    pub new_brk_start: String,
    pub new_brk_end: String,
    pub new_brk_paid: bool,
    pub new_brk_auto: bool,
    pub new_brk_active: bool,

    // CSV Engine & QAD Import & Min Stock / Priority
    pub item_min_stock: String,
    pub qad_text: String,
    pub qad_result: Option<QadImportResultDto>,
    pub csv_entities: Vec<String>,
    pub csv_selected_entity: String,
    pub csv_text: String,
    pub csv_result: Option<CsvImportResult>,

    // OLM API & Kapu szimulátor UI
    pub show_olm_keys: bool,
    pub sim_gate_op_code: String,
    pub sim_gate_rfid: String,
    pub sim_gate_id: String,

    // QR Belépőkártya modal
    pub qr_modal_card: Option<OperatorQrCardDto>,

    // Kompetencia, Szerszámok, Backup, ERP Sync, LAN Frissítő & AI
    pub new_ws_req_comp: bool,
    pub competencies: Vec<CompetencyDto>,
    pub comp_op_id: i64,
    pub comp_ws: String,
    pub comp_level: String,
    pub comp_until: String,
    pub tooling: Vec<ToolingItemDto>,
    pub tl_code: String,
    pub tl_name: String,
    pub tl_ws: String,
    pub tl_due: String,
    pub tl_max_cycles: String,

    pub backups: Vec<BackupInfoDto>,
    pub erp_sync: Option<ErpSyncStatusDto>,
    pub erp_watch_toggle: bool,
    pub erp_inbox_input: String,
    pub erp_outbox_input: String,
    pub update_manifest: Option<ClientUpdateManifestDto>,
    pub pub_version: String,
    pub pub_notes: String,

    pub ai_config: AiConfigDto,
    pub ai_show_or_key: bool,
    pub ai_prompt_input: String,
    pub ai_dev_mode: bool,
    pub ai_target_file: String,
    pub ai_chat_history: Vec<serde_json::Value>,
    pub ai_proposals: Vec<AiPatchProposalDto>,

    pub active_theme_key: String,
    pub server_default_theme: String,
    pub theme_search: String,
    pub theme_category: String,
    pub user_search: String,

    pub terminals: Vec<TerminalInfoDto>,
    pub term_edit_id: String,
    pub term_edit_name: String,
    pub term_edit_ws: String,

    pub qr_printer_id: i64,
    pub qr_print_copies: u32,
    pub shared_drawings_dir: String,
    pub shared_drawings_exists: bool,
}

impl Default for AdminViewState {
    fn default() -> Self {
        Self {
            sub_tab: AdminSubTab::UsersAndRoles,
            settings: SystemSettingsDto {
                olm_mode: OlmMode::StrictAutoKickout,
                takt_min_samples: 5,
                takt_threshold_percent: 10.0,
                heartbeat_timeout_sec: 300,
                max_shift_hours: 12,
                olm_inbound_api_key: "MES-OLM-GATE-KEY-2026".into(),
                olm_external_api_url: String::new(),
                olm_external_api_key: String::new(),
                olm_auto_close_jobs_on_gate_exit: true,
                daily_task_plan_enabled: true,
            },
            plants: Vec::new(),
            halls: Vec::new(),
            workstations: Vec::new(),
            directory: Vec::new(),
            roles: Vec::new(),
            items: Vec::new(),
            work_orders: Vec::new(),
            operations: Vec::new(),
            boms: Vec::new(),
            downtime_reasons: Vec::new(),
            scrap_reasons: Vec::new(),
            printers: Vec::new(),
            shifts: Vec::new(),
            breaks: Vec::new(),
            audit_logs: Vec::new(),
            audit_verify: None,
            server_log_lines: Vec::new(),
            op_code: String::new(),
            op_name: String::new(),
            op_pass: "1234".into(),
            op_role: "OPERATOR".into(),
            op_rfid: String::new(),
            op_plant: "SZS".into(),
            op_active: true,
            op_custom_perms: Vec::new(),
            selected_role_idx: 0,
            new_role_code: String::new(),
            new_role_name: String::new(),
            item_code: String::new(),
            item_name: String::new(),
            item_unit: "db".into(),
            item_allow_neg: false,
            wo_gyr_id: String::new(),
            wo_gyr_num: String::new(),
            wo_item_code: "VSZ-KSZ-600A".into(),
            wo_qty: "50".into(),
            wo_due: "2026-12-20".into(),
            wo_status: "R".into(),
            wo_radan: true,
            mop_gyr_id: "4100101".into(),
            mop_num: "40".into(),
            mop_name: "Végső csomagolás".into(),
            mop_ws: "CSO".into(),
            mop_std_takt: "60".into(),
            mop_setup_sec: "120".into(),
            mop_open_qty: "60".into(),
            mop_notes: String::new(),
            bom_gyr_id: "4100101".into(),
            bom_op_num: "30".into(),
            bom_comp_code: "VTE-MOD-DIN32".into(),
            bom_qty_per: "1".into(),
            plant_code: String::new(),
            plant_name: String::new(),
            plant_active: true,
            hall_code: String::new(),
            hall_name: String::new(),
            hall_plant: "AE".into(),
            hall_active: true,
            new_ws_code: String::new(),
            new_ws_name: String::new(),
            new_ws_plant: "SZS".into(),
            new_ws_hall: "CSARNOK-FO".into(),
            new_ws_fx: "300".into(),
            new_ws_fy: "220".into(),
            new_ws_parallel: false,
            new_ws_active: true,
            dt_code: String::new(),
            dt_desc: String::new(),
            dt_cat: "Műszaki".into(),
            dt_planned: false,
            dt_active: true,
            scr_code: String::new(),
            scr_desc: String::new(),
            scr_cat: "Gyártási".into(),
            scr_active: true,
            new_prt_name: String::new(),
            new_prt_ip: "127.0.0.1".into(),
            new_prt_port: "9100".into(),
            new_prt_ws: "SZS".into(),
            shf_code: String::new(),
            shf_name: String::new(),
            shf_start: "06:00".into(),
            shf_end: "14:00".into(),
            shf_mins: "480".into(),
            shf_active: true,
            brk_edit_id: 0,
            new_brk_name: String::new(),
            new_brk_hall: String::new(),
            new_brk_shift: "DE".into(),
            new_brk_start: "10:00".into(),
            new_brk_end: "10:15".into(),
            new_brk_paid: true,
            new_brk_auto: true,
            new_brk_active: true,
            item_min_stock: "0".into(),
            qad_text: String::new(),
            qad_result: None,
            csv_entities: vec![
                "plants".into(),
                "workstations".into(),
                "operators".into(),
                "items".into(),
                "work_orders".into(),
                "operations".into(),
                "bom_components".into(),
                "inventory_lots".into(),
                "downtime_reasons".into(),
                "scrap_reasons".into(),
                "attendance_logs".into(),
            ],
            csv_selected_entity: "operations".into(),
            csv_text: String::new(),
            csv_result: None,
            show_olm_keys: false,
            sim_gate_op_code: "kg-78".into(),
            sim_gate_rfid: String::new(),
            sim_gate_id: "FOKAPU-01".into(),
            qr_modal_card: None,
            new_ws_req_comp: false,
            competencies: Vec::new(),
            comp_op_id: 0,
            comp_ws: "SZS".into(),
            comp_level: "KEZELŐ".into(),
            comp_until: "2027-12-31".into(),
            tooling: Vec::new(),
            tl_code: String::new(),
            tl_name: String::new(),
            tl_ws: "SZS".into(),
            tl_due: "2027-06-30".into(),
            tl_max_cycles: "10000".into(),
            backups: Vec::new(),
            erp_sync: None,
            erp_watch_toggle: false,
            erp_inbox_input: "erp_inbox".into(),
            erp_outbox_input: "erp_outbox".into(),
            update_manifest: None,
            pub_version: "3.0.1-lan".into(),
            pub_notes: "Stabil üzemi kliens frissítés".into(),
            ai_config: AiConfigDto {
                enabled: false,
                provider: "LOCAL_GGUF".into(),
                gguf_path: String::new(),
                llama_cli_path: "llama-cli.exe".into(),
                local_url: "http://127.0.0.1:8081".into(),
                openrouter_api_key: String::new(),
                openrouter_model: "qwen/qwen-2.5-coder-32b-instruct".into(),
                allow_shift_lead: true,
                allow_dev_code_mode: true,
                source_workspace_dir: ".".into(),
            },
            ai_show_or_key: false,
            ai_prompt_input: String::new(),
            ai_dev_mode: false,
            ai_target_file: "crates/nexus-client/src/views/operator_view.rs".into(),
            ai_chat_history: Vec::new(),
            ai_proposals: Vec::new(),
            active_theme_key: DEFAULT_UI_THEME_KEY.into(),
            server_default_theme: DEFAULT_UI_THEME_KEY.into(),
            theme_search: String::new(),
            theme_category: "ALL".into(),
            user_search: String::new(),
            terminals: Vec::new(),
            term_edit_id: String::new(),
            term_edit_name: String::new(),
            term_edit_ws: String::new(),
            qr_printer_id: 0,
            qr_print_copies: 1,
            shared_drawings_dir: "vault/shared_drawings".into(),
            shared_drawings_exists: false,
        }
    }
}

impl AdminViewState {
    pub fn refresh(&mut self, api: &ApiClient) -> Result<(), String> {
        self.settings = api.get("/api/v1/admin/settings")?;
        self.plants = api.get("/api/v1/admin/plants")?;
        self.halls = api.get("/api/v1/admin/halls")?;
        self.workstations = api.get("/api/v1/admin/workstations")?;
        self.directory = api.get("/api/v1/users/directory").unwrap_or_default();
        self.roles = api.get("/api/v1/admin/roles").unwrap_or_default();
        self.items = api.get("/api/v1/admin/items").unwrap_or_default();
        self.work_orders = api.get("/api/v1/admin/work-orders").unwrap_or_default();
        self.operations = api.get("/api/v1/mes/operations?include_closed=true").unwrap_or_default();
        self.boms = api.get("/api/v1/admin/bom").unwrap_or_default();
        self.downtime_reasons = api.get("/api/v1/admin/downtime-reasons").unwrap_or_default();
        self.scrap_reasons = api.get("/api/v1/admin/scrap-reasons").unwrap_or_default();
        self.printers = api.get("/api/v1/printers")?;
        self.shifts = api.get("/api/v1/admin/shifts").unwrap_or_default();
        self.breaks = api.get("/api/v1/admin/breaks")?;
        self.audit_logs = api.get("/api/v1/admin/audit").unwrap_or_default();
        if let Ok(val) = api.get::<serde_json::Value>("/api/v1/admin/server-logs") {
            if let Some(arr) = val.get("lines").and_then(|v| v.as_array()) {
                self.server_log_lines = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect();
            }
        }
        self.competencies = api.get("/api/v1/admin/competencies").unwrap_or_default();
        if self.comp_op_id == 0 {
            if let Some(first_op) = self.directory.first() {
                self.comp_op_id = first_op.id;
            }
        }
        self.tooling = api.get("/api/v1/admin/tooling").unwrap_or_default();
        self.backups = api.get("/api/v1/admin/backups").unwrap_or_default();
        if let Ok(es) = api.get::<ErpSyncStatusDto>("/api/v1/admin/erp-sync") {
            self.erp_watch_toggle = es.watch_enabled;
            self.erp_inbox_input = es.inbox_dir.clone();
            self.erp_outbox_input = es.outbox_dir.clone();
            self.erp_sync = Some(es);
        }
        self.update_manifest = api.get("/api/v1/updates/manifest").ok();
        if let Ok(ac) = api.get::<AiConfigDto>("/api/v1/ai/config") {
            self.ai_config = ac;
        }
        self.ai_chat_history = api.get("/api/v1/ai/history").unwrap_or_default();
        self.ai_proposals = api.get("/api/v1/ai/proposals").unwrap_or_default();
        self.terminals = api.get("/api/v1/admin/terminals").unwrap_or_default();
        if self.qr_printer_id == 0 {
            if let Some(first_p) = self.printers.first() {
                self.qr_printer_id = first_p.id;
            }
        }
        if let Ok(sc) = api.get::<SharedDrawingsConfigDto>("/api/v1/drawings/shared-config") {
            self.shared_drawings_dir = sc.shared_dir;
            self.shared_drawings_exists = sc.exists;
        }
        if let Ok(tc) = api.get::<UiThemeConfigDto>("/api/v1/ui-theme/default") {
            self.server_default_theme = tc.default_theme_key;
        }
        Ok(())
    }
}

pub enum AdminAction {
    None,
    Toast(String, bool),
    PreviewTheme(String),
    SaveDefaultTheme(String),
}

fn sidebar_nav_item(
    ui: &mut egui::Ui,
    current: &mut AdminSubTab,
    target: AdminSubTab,
    label: &str,
    p: &ThemePalette,
) {
    let selected = *current == target;
    let fill = if selected {
        p.accent.gamma_multiply(0.18)
    } else {
        egui::Color32::TRANSPARENT
    };
    let text_col = if selected { p.accent } else { p.text_primary };
    let resp = egui::Frame::none()
        .fill(fill)
        .stroke(if selected {
            egui::Stroke::new(1.0_f32, p.accent.gamma_multiply(0.45))
        } else {
            egui::Stroke::NONE
        })
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            ui.set_min_width(182.0);
            ui.label(egui::RichText::new(label).size(12.5).color(text_col).strong());
        })
        .response
        .interact(egui::Sense::click());
    if resp.clicked() {
        *current = target;
    }
}

pub fn render_admin_view(
    ui: &mut egui::Ui,
    state: &mut AdminViewState,
    api: &ApiClient,
    can_full_admin: bool,
    can_edit_users_roles: bool,
    can_manage_erp: bool,
    tip_mode: bool,
    p: &ThemePalette,
) -> AdminAction {
    let mut action = AdminAction::None;

    // --- BAL OLDALI ADMIN ALMENÜ SÁV (215px, fix függőleges elrendezés) ---
    egui::SidePanel::left("admin_sub_sidebar")
        .exact_width(215.0)
        .resizable(false)
        .frame(
            egui::Frame::none()
                .fill(p.bg_surface)
                .stroke(egui::Stroke::new(p.border_width, p.border))
                .rounding(egui::Rounding::same(p.rounding))
                .inner_margin(10.0),
        )
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("admin_side_nav")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("ADMIN KÖZPONT").strong().size(12.0).color(p.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Frissít").clicked() {
                                if let Err(e) = state.refresh(api) {
                                    action = AdminAction::Toast(e, true);
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);

                    ui.label(egui::RichText::new("SZERVEZET & DOLGOZÓK").size(10.5).strong().color(p.text_secondary));
                    ui.add_space(2.0);
                    sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::UsersAndRoles, "Felhasználók & QR", p);
                    sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::Terminals, "Terminálok & IP-címek", p);
                    if can_full_admin {
                        sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::InfraAndReasons, "Üzemek & Gépcsoportok", p);
                    }
                    sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::QualityAndComp, "Kompetencia & Szerszám", p);

                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("GYÁRTÁS & ADATOK").size(10.5).strong().color(p.text_secondary));
                    ui.add_space(2.0);
                    sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::ProductionMaster, "Termékek, GYR & DBJ", p);
                    if can_full_admin {
                        sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::CsvEngine, "CSV Adatcsere (Be / Ki)", p);
                    }

                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("RENDSZER & MEGJELENÉS").size(10.5).strong().color(p.text_secondary));
                    ui.add_space(2.0);
                    if can_full_admin {
                        sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::SettingsAndBreaks, "OLM, Szünet & Műszak", p);
                        sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::BackupAndUpdater, "Mentés, ERP & Frissítő", p);
                        sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::AuditLog, "Audit & Szerver Napló", p);
                    }
                    sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::ThemesAndUi, "Színsémák & Megjelenés", p);
                    sidebar_nav_item(ui, &mut state.sub_tab, AdminSubTab::AiConsole, "AI Asszisztens", p);
                });
        });

    // --- JOBB OLDALI TARTALMI TERÜLET ---
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(p.bg_app).inner_margin(egui::Margin::symmetric(10.0, 2.0)))
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("admin_main_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| match state.sub_tab {
        // === 1. USERS & PERMISSIONS ===
        AdminSubTab::UsersAndRoles => {
            let active_cnt = state.directory.iter().filter(|u| u.active).count();
            let olm_cnt = state.directory.iter().filter(|u| u.olm_clocked_in).count();
            let busy_cnt = state.directory.iter().filter(|u| u.busy_in_job).count();
            ui.horizontal_wrapped(|ui| {
                kpi_tile(ui, "Aktív dolgozók", &active_cnt.to_string(), Some("Összes regisztrált"), p.accent, p);
                kpi_tile(ui, "OLM Jelenlévő", &olm_cnt.to_string(), Some("Gyárterületen bent"), p.green, p);
                kpi_tile(ui, "Aktív munkában", &busy_cnt.to_string(), Some("Épp termelő gépnél"), p.amber, p);
                kpi_tile(ui, "QR Belépőkártyák", &active_cnt.to_string(), Some("Zebra ZPL kész"), p.secondary_accent, p);
            });
            ui.add_space(10.0);
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("FELHASZNÁLÓK LISTÁJA").strong().color(p.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("🖨 Összes QR Kártya (A4 PDF/Nyomtatás)").clicked() {
                                match api.get_text("/api/v1/admin/operators/qr-sheet") {
                                    Ok(html) => {
                                        let out_p = std::env::temp_dir().join("mes_qr_kartyak_a4.html");
                                        if std::fs::write(&out_p, html).is_ok() {
                                            #[cfg(target_os = "windows")]
                                            {
                                                let _ = std::process::Command::new("cmd")
                                                    .args(["/C", "start", "", &out_p.to_string_lossy()])
                                                    .spawn();
                                            }
                                            action = AdminAction::Toast(format!("A4 QR Kártyalap megnyitva: {}", out_p.display()), false);
                                        }
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                            ui.add_sized([165.0, 24.0], egui::TextEdit::singleline(&mut state.user_search).hint_text("Keresés név vagy kód..."));
                        });
                    });
                    ui.add_space(6.0);
                    egui::ScrollArea::both().max_height(280.0).show(ui, |ui| {
                        egui::Grid::new("users_dir_grid").striped(true).spacing([6.0, 7.0]).show(ui, |ui| {
                            let w = resizable_table_header(
                                ui,
                                "users_dir_grid",
                                &[
                                    ("Kód", 85.0),
                                    ("Név", 165.0),
                                    ("Szerepkör", 125.0),
                                    ("Üzem", 95.0),
                                    ("OLM", 65.0),
                                    ("Munka állapot", 130.0),
                                    ("Művelet", 150.0),
                                ],
                                p,
                            );
                            let uq = state.user_search.trim().to_lowercase();
                            for u in state.directory.iter().filter(|u| {
                                uq.is_empty()
                                    || u.code.to_lowercase().contains(&uq)
                                    || u.full_name.to_lowercase().contains(&uq)
                                    || u.role_code.to_lowercase().contains(&uq)
                            }).cloned().collect::<Vec<_>>() {
                                col_cell(ui, w[0], |ui| {
                                    ui.label(egui::RichText::new(&u.code).monospace().strong().color(if u.active { p.text_primary } else { p.text_secondary }));
                                });
                                col_cell(ui, w[1], |ui| {
                                    ui.label(&u.full_name);
                                });
                                col_cell(ui, w[2], |ui| {
                                    pill_badge(ui, hu_role_name(&u.role_code), p.accent, p);
                                });
                                col_cell(ui, w[3], |ui| {
                                    ui.label(egui::RichText::new(u.default_plant_code.as_deref().unwrap_or("-")).monospace().size(11.5));
                                });
                                col_cell(ui, w[4], |ui| {
                                    pill_badge(
                                        ui,
                                        if u.olm_clocked_in { "Bent" } else { "Kint" },
                                        if u.olm_clocked_in { p.green } else { p.slate },
                                        p,
                                    );
                                });
                                col_cell(ui, w[5], |ui| {
                                    if u.busy_in_job {
                                        ui.colored_label(p.amber, u.current_job_label.as_deref().unwrap_or("Dolgozik"));
                                    } else {
                                        ui.colored_label(p.green, if u.active { "Szabad" } else { "Inaktív" });
                                    }
                                });
                                col_cell(ui, w[6], |ui| {
                                    if can_edit_users_roles {
                                        ui.horizontal(|ui| {
                                            if ui.small_button("📱 QR").clicked() {
                                                match api.get::<OperatorQrCardDto>(&format!("/api/v1/admin/operators/{}/qr-card", urlencoding::encode(&u.code))) {
                                                    Ok(card) => state.qr_modal_card = Some(card),
                                                    Err(e) => action = AdminAction::Toast(e, true),
                                                }
                                            }
                                            if ui.small_button("Szerkeszt").clicked() {
                                                state.op_code = u.code.clone();
                                                state.op_name = u.full_name.clone();
                                                state.op_pass.clear();
                                                state.op_role = u.role_code.clone();
                                                state.op_rfid = u.rfid_card_uid.clone().unwrap_or_default();
                                                state.op_plant = u.default_plant_code.clone().unwrap_or_else(|| "SZS".into());
                                                state.op_active = u.active;
                                                state.op_custom_perms = u.custom_permissions.clone();
                                            }
                                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                                match api.delete::<serde_json::Value>(&format!("/api/v1/admin/operators/{}", urlencoding::encode(&u.code))) {
                                                    Ok(_) => {
                                                        let _ = state.refresh(api);
                                                        action = AdminAction::Toast(format!("Felhasználó ({}) eltávolítva/inaktiválva.", u.code), false);
                                                    }
                                                    Err(e) => action = AdminAction::Toast(e, true),
                                                }
                                            }
                                        });
                                    } else {
                                        ui.horizontal(|ui| {
                                            if ui.small_button("📱 QR").clicked() {
                                                match api.get::<OperatorQrCardDto>(&format!("/api/v1/admin/operators/{}/qr-card", urlencoding::encode(&u.code))) {
                                                    Ok(card) => state.qr_modal_card = Some(card),
                                                    Err(e) => action = AdminAction::Toast(e, true),
                                                }
                                            }
                                            ui.label(if u.active { "Aktív" } else { "Inaktív" });
                                        });
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });

                    if can_edit_users_roles {
                        ui.separator();
                        ui.label(egui::RichText::new("ÚJ FELHASZNÁLÓ FELVITELE / MÓDOSÍTÁSA").strong().color(p.accent));
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([75.0, 22.0], egui::TextEdit::singleline(&mut state.op_code).hint_text("Kód (pl. kg-90)"));
                            ui.add_sized([150.0, 22.0], egui::TextEdit::singleline(&mut state.op_name).hint_text("Teljes név"));
                            ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.op_pass).hint_text("Jelszó (opc. mód.)"));
                            ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.op_rfid).hint_text("RFID UID"));
                            let op_pl_lbl = if state.op_plant.trim().is_empty() {
                                "Minden üzem (Admin)".to_string()
                            } else {
                                state.op_plant.clone()
                            };
                            egui::ComboBox::from_id_salt("op_plant_combo")
                                .selected_text(op_pl_lbl)
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(state.op_plant.is_empty(), "Minden üzem (nincs korlát)").clicked() {
                                        state.op_plant.clear();
                                    }
                                    for pl in &state.plants {
                                        ui.selectable_value(&mut state.op_plant, pl.code.clone(), format!("{} — {}", pl.code, pl.name));
                                    }
                                });
                            egui::ComboBox::from_id_salt("op_role_combo")
                                .selected_text(&state.op_role)
                                .show_ui(ui, |ui| {
                                    for r in &state.roles {
                                        ui.selectable_value(&mut state.op_role, r.code.clone(), format!("{} - {}", r.code, r.name));
                                    }
                                });
                            ui.checkbox(&mut state.op_active, "Aktív");
                        });
                        ui.label(egui::RichText::new("Egyedi extra jogosultságok ehhez a felhasználóhoz:").size(11.5).color(p.text_secondary));
                        egui::ScrollArea::vertical().id_salt("custom_perm_scroll").max_height(130.0).show(ui, |ui| {
                            for (key, lbl) in all_permissions_catalog() {
                                let mut has = state.op_custom_perms.iter().any(|x| x == key);
                                if ui.checkbox(&mut has, format!("{lbl} ({key})")).changed() {
                                    if has {
                                        state.op_custom_perms.push(key.to_string());
                                    } else {
                                        state.op_custom_perms.retain(|x| x != key);
                                    }
                                }
                            }
                        });
                        ui.add_space(4.0);
                        if ui.button("💾 Felhasználó mentése").clicked() && !state.op_code.trim().is_empty() {
                            match api.post::<_, serde_json::Value>(
                                "/api/v1/admin/operators",
                                &json!({
                                    "code": state.op_code,
                                    "full_name": state.op_name,
                                    "rfid_card_uid": if state.op_rfid.is_empty() { None } else { Some(state.op_rfid.clone()) },
                                    "password": state.op_pass,
                                    "pin": if state.op_pass.is_empty() { None } else { Some(state.op_pass.clone()) },
                                    "role_code": state.op_role,
                                    "default_plant_code": state.op_plant,
                                    "custom_permissions": state.op_custom_perms,
                                    "active": state.op_active,
                                }),
                            ) {
                                Ok(_) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast("Felhasználó elmentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    }
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("SZEREPKÖRÖK & JOGOSULTSÁGI HATÁSKÖRÖK (RBAC)").strong().color(p.accent));
                    ui.add_space(4.0);
                    if !state.roles.is_empty() {
                        if state.selected_role_idx >= state.roles.len() {
                            state.selected_role_idx = 0;
                        }
                        ui.horizontal_wrapped(|ui| {
                            for (idx, r) in state.roles.iter().enumerate() {
                                if ui.selectable_label(state.selected_role_idx == idx, format!("{} ({})", r.code, r.name)).clicked() {
                                    state.selected_role_idx = idx;
                                }
                            }
                        });
                        ui.separator();
                        let r_code_cur = state.roles[state.selected_role_idx].code.clone();
                        let r_name_cur = state.roles[state.selected_role_idx].name.clone();
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("Szerkesztett szerepkör: {r_code_cur} — {r_name_cur}")).strong());
                            if can_edit_users_roles && r_code_cur != "ADMIN" && r_code_cur != "OPERATOR" {
                                if ui.small_button(egui::RichText::new("🗑 Szerepkör törlése").color(p.red)).clicked() {
                                    match api.delete::<serde_json::Value>(&format!("/api/v1/admin/roles/{}", urlencoding::encode(&r_code_cur))) {
                                        Ok(_) => {
                                            let _ = state.refresh(api);
                                            action = AdminAction::Toast("Szerepkör törölve!".into(), false);
                                        }
                                        Err(e) => action = AdminAction::Toast(e, true),
                                    }
                                }
                            }
                        });
                        if let Some(role) = state.roles.get_mut(state.selected_role_idx) {
                            egui::ScrollArea::vertical().id_salt("role_perm_scroll").max_height(280.0).show(ui, |ui| {
                                for (key, lbl) in all_permissions_catalog() {
                                    let mut has = role.permissions.iter().any(|x| x == key);
                                    ui.add_enabled_ui(can_edit_users_roles, |ui| {
                                        if ui.checkbox(&mut has, format!("{lbl}  [{key}]")).changed() {
                                            if has {
                                                role.permissions.push(key.to_string());
                                            } else {
                                                role.permissions.retain(|x| x != key);
                                            }
                                        }
                                    });
                                }
                            });
                        }
                        if can_edit_users_roles {
                            ui.add_space(4.0);
                            if ui.button("💾 Szerepkör jogosultságainak mentése").clicked() {
                                if let Some(role_clone) = state.roles.get(state.selected_role_idx).cloned() {
                                    match api.post::<_, serde_json::Value>("/api/v1/admin/roles", &role_clone) {
                                        Ok(_) => action = AdminAction::Toast("Szerepkör jogosultságok mentve!".into(), false),
                                        Err(e) => action = AdminAction::Toast(e, true),
                                    }
                                }
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.new_role_code).hint_text("Új kód"));
                                ui.add_sized([150.0, 22.0], egui::TextEdit::singleline(&mut state.new_role_name).hint_text("Új szerepkör neve"));
                                if ui.button("+ Új szerepkör").clicked() && !state.new_role_code.trim().is_empty() {
                                    let r = RoleDto {
                                        code: state.new_role_code.trim().to_uppercase(),
                                        name: state.new_role_name.clone(),
                                        permissions: vec!["olm.clock_in_out".into()],
                                    };
                                    match api.post::<_, serde_json::Value>("/api/v1/admin/roles", &r) {
                                        Ok(_) => {
                                            state.new_role_code.clear();
                                            state.new_role_name.clear();
                                            let _ = state.refresh(api);
                                            action = AdminAction::Toast("Új szerepkör létrehozva!".into(), false);
                                        }
                                        Err(e) => action = AdminAction::Toast(e, true),
                                    }
                                }
                            });
                        }
                    }
                });
            });
        }

        // === 2. ITEMS, WORK ORDERS, OPERATIONS & BOM ===
        AdminSubTab::ProductionMaster => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("TERMÉKEK / CIKKTÖRZS (Új, Módosítás, Törlés)").strong().color(p.accent));
                    if can_manage_erp || can_full_admin {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.item_code).hint_text("Tételkód"));
                            ui.add_sized([150.0, 22.0], egui::TextEdit::singleline(&mut state.item_name).hint_text("Megnevezés"));
                            ui.add_sized([45.0, 22.0], egui::TextEdit::singleline(&mut state.item_unit).hint_text("db/kg"));
                            ui.add_sized([65.0, 22.0], egui::TextEdit::singleline(&mut state.item_min_stock).hint_text("Min. készlet"));
                            ui.checkbox(&mut state.item_allow_neg, "Mehet negatívba");
                            if ui.button("💾 Termék mentése").clicked() && !state.item_code.trim().is_empty() {
                                let min_q = state.item_min_stock.replace(',', ".").parse::<f64>().unwrap_or(0.0);
                                match api.post::<_, serde_json::Value>(
                                    "/api/v1/admin/items",
                                    &json!({
                                        "code": state.item_code,
                                        "name": state.item_name,
                                        "unit": state.item_unit,
                                        "allow_negative_stock": state.item_allow_neg,
                                        "min_stock_qty": min_q,
                                    }),
                                ) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = AdminAction::Toast("Termék mentve!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                        });
                    }
                    egui::ScrollArea::vertical().id_salt("items_list_scroll").max_height(155.0).show(ui, |ui| {
                        for it in state.items.clone() {
                            ui.horizontal(|ui| {
                                if can_manage_erp || can_full_admin {
                                    if ui.small_button("Szerk.").clicked() {
                                        state.item_code = it.code.clone();
                                        state.item_name = it.name.clone();
                                        state.item_unit = it.unit.clone();
                                        state.item_allow_neg = it.allow_negative_stock;
                                        state.item_min_stock = it.min_stock_qty.to_string();
                                    }
                                    if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                        match api.delete::<serde_json::Value>(&format!("/api/v1/admin/items/{}", urlencoding::encode(&it.code))) {
                                            Ok(_) => {
                                                let _ = state.refresh(api);
                                                action = AdminAction::Toast("Termék törölve!".into(), false);
                                            }
                                            Err(e) => action = AdminAction::Toast(e, true),
                                        }
                                    }
                                }
                                ui.label(egui::RichText::new(format!("{} — {} ({}) | Készlet: {:.1}", it.code, it.name, it.unit, it.total_free_stock)).monospace().size(11.5));
                                if it.allow_negative_stock {
                                    ui.colored_label(p.amber, "[Negatív OK]");
                                }
                            });
                        }
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("DARABJEGYZÉK (DBJ — Szükséges alkatrészek)").strong().color(p.accent));
                    if can_manage_erp || can_full_admin {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([80.0, 22.0], egui::TextEdit::singleline(&mut state.bom_gyr_id).hint_text("GYR ID"));
                            ui.add_sized([50.0, 22.0], egui::TextEdit::singleline(&mut state.bom_op_num).hint_text("Műv."));
                            ui.add_sized([140.0, 22.0], egui::TextEdit::singleline(&mut state.bom_comp_code).hint_text("Alkatrész kód"));
                            ui.add_sized([60.0, 22.0], egui::TextEdit::singleline(&mut state.bom_qty_per).hint_text("db/egys"));
                            if ui.button("💾 DBJ mentés").clicked() {
                                let op_n = state.bom_op_num.parse::<i32>().unwrap_or(10);
                                let q = state.bom_qty_per.replace(',', ".").parse::<f64>().unwrap_or(1.0);
                                match api.post::<_, serde_json::Value>(
                                    "/api/v1/admin/bom",
                                    &BomComponentUpsertDto {
                                        gyr_id: state.bom_gyr_id.clone(),
                                        op_number: op_n,
                                        component_item_code: state.bom_comp_code.clone(),
                                        qty_per_unit: q,
                                    },
                                ) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = AdminAction::Toast("DBJ alkatrész mentve!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                        });
                    }
                    egui::ScrollArea::vertical().id_salt("bom_list_scroll").max_height(135.0).show(ui, |ui| {
                        for b in state.boms.clone() {
                            ui.horizontal(|ui| {
                                if can_manage_erp || can_full_admin {
                                    if ui.small_button("Szerk.").clicked() {
                                        state.bom_gyr_id = b.gyr_id.clone();
                                        state.bom_op_num = b.op_number.to_string();
                                        state.bom_comp_code = b.component_item_code.clone();
                                        state.bom_qty_per = b.qty_per_unit.to_string();
                                    }
                                    if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                        match api.delete::<serde_json::Value>(&format!(
                                            "/api/v1/admin/bom/{}/{}/{}",
                                            urlencoding::encode(&b.gyr_id),
                                            b.op_number,
                                            urlencoding::encode(&b.component_item_code)
                                        )) {
                                            Ok(_) => {
                                                let _ = state.refresh(api);
                                                action = AdminAction::Toast("DBJ tétel törölve!".into(), false);
                                            }
                                            Err(e) => action = AdminAction::Toast(e, true),
                                        }
                                    }
                                }
                                ui.label(egui::RichText::new(format!("GYR {} | Műv {} -> {} ({} / db)", b.gyr_id, b.op_number, b.component_item_code, b.qty_per_unit)).monospace().size(11.5));
                            });
                        }
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("GYÁRTÁSI RENDELÉSEK (GYR — Új, Módosítás, Törlés)").strong().color(p.accent));
                    if can_manage_erp || can_full_admin {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([75.0, 22.0], egui::TextEdit::singleline(&mut state.wo_gyr_id).hint_text("GYR ID"));
                            ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.wo_gyr_num).hint_text("GYR szám"));
                            ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.wo_item_code).hint_text("Tételkód"));
                            ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.wo_qty).hint_text("Menny."));
                            ui.add_sized([85.0, 22.0], egui::TextEdit::singleline(&mut state.wo_due).hint_text("YYYY-MM-DD"));
                            ui.checkbox(&mut state.wo_radan, "RADAN");
                            if ui.button("💾 GYR mentés").clicked() && !state.wo_gyr_id.trim().is_empty() {
                                let q = state.wo_qty.replace(',', ".").parse::<f64>().unwrap_or(10.0);
                                match api.post::<_, serde_json::Value>(
                                    "/api/v1/admin/work-orders",
                                    &WorkOrderDto {
                                        gyr_id: state.wo_gyr_id.clone(),
                                        gyr_number: state.wo_gyr_num.clone(),
                                        item_code: state.wo_item_code.clone(),
                                        item_name: None,
                                        ordered_qty: q,
                                        due_date: state.wo_due.clone(),
                                        status: state.wo_status.clone(),
                                        radan_sent: state.wo_radan,
                                    },
                                ) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = AdminAction::Toast("GYR elmentve!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                        });
                    }
                    egui::ScrollArea::vertical().id_salt("wo_scroll").max_height(125.0).show(ui, |ui| {
                        for w in state.work_orders.clone() {
                            ui.horizontal(|ui| {
                                if can_manage_erp || can_full_admin {
                                    if ui.small_button("Szerk.").clicked() {
                                        state.wo_gyr_id = w.gyr_id.clone();
                                        state.wo_gyr_num = w.gyr_number.clone();
                                        state.wo_item_code = w.item_code.clone();
                                        state.wo_qty = w.ordered_qty.to_string();
                                        state.wo_due = w.due_date.clone();
                                        state.wo_status = w.status.clone();
                                        state.wo_radan = w.radan_sent;
                                    }
                                    if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                        match api.delete::<serde_json::Value>(&format!("/api/v1/admin/work-orders/{}", urlencoding::encode(&w.gyr_id))) {
                                            Ok(_) => {
                                                let _ = state.refresh(api);
                                                action = AdminAction::Toast("GYR törölve!".into(), false);
                                            }
                                            Err(e) => action = AdminAction::Toast(e, true),
                                        }
                                    }
                                }
                                ui.label(egui::RichText::new(format!("{} ({}) | {} | {} db | {} [{}]", w.gyr_number, w.gyr_id, w.item_code, w.ordered_qty, w.due_date, w.status)).monospace().size(11.5));
                            });
                        }
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("FOLYAMATOK / MŰVELETEK (Új, Módosítás, Törlés)").strong().color(p.accent));
                    if can_manage_erp || can_full_admin {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([75.0, 22.0], egui::TextEdit::singleline(&mut state.mop_gyr_id).hint_text("GYR ID"));
                            ui.add_sized([45.0, 22.0], egui::TextEdit::singleline(&mut state.mop_num).hint_text("Műv#"));
                            ui.add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut state.mop_name).hint_text("Művelet neve"));
                            ui.add_sized([85.0, 22.0], egui::TextEdit::singleline(&mut state.mop_ws).hint_text("Gépcsoport"));
                            ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.mop_std_takt).hint_text("Norma(s)"));
                            ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.mop_setup_sec).hint_text("SMED(s)"));
                            ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.mop_open_qty).hint_text("Nyitott"));
                            if ui.button("💾 Folyamat mentése").clicked() {
                                let op_n = state.mop_num.parse::<i32>().unwrap_or(10);
                                let std_t = state.mop_std_takt.replace(',', ".").parse::<f64>().unwrap_or(60.0);
                                let smed_t = state.mop_setup_sec.replace(',', ".").parse::<f64>().unwrap_or(0.0);
                                let oq = state.mop_open_qty.replace(',', ".").parse::<f64>().unwrap_or(10.0);
                                match api.post::<_, serde_json::Value>(
                                    "/api/v1/admin/operations",
                                    &OperationUpsertDto {
                                        id: None,
                                        gyr_id: state.mop_gyr_id.clone(),
                                        op_number: op_n,
                                        op_name: state.mop_name.clone(),
                                        workstation_code: state.mop_ws.clone(),
                                        machine_code: None,
                                        is_key_op: false,
                                        std_time_sec_per_unit: std_t,
                                        planned_setup_sec: smed_t,
                                        open_qty: oq,
                                        status: "R".into(),
                                        notes: if state.mop_notes.is_empty() { None } else { Some(state.mop_notes.clone()) },
                                    },
                                ) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = AdminAction::Toast("Művelet/folyamat elmentve!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                        });
                    }
                    egui::ScrollArea::vertical().id_salt("mop_scroll").max_height(135.0).show(ui, |ui| {
                        for op in state.operations.clone() {
                            ui.horizontal(|ui| {
                                if can_manage_erp || can_full_admin {
                                    if ui.small_button("Szerk.").clicked() {
                                        state.mop_gyr_id = op.gyr_id.clone();
                                        state.mop_num = op.op_number.to_string();
                                        state.mop_name = op.op_name.clone();
                                        state.mop_ws = op.workstation_code.clone();
                                        state.mop_std_takt = op.std_time_sec_per_unit.to_string();
                                        state.mop_setup_sec = op.planned_setup_sec.to_string();
                                        state.mop_open_qty = op.open_qty.to_string();
                                        state.mop_notes = op.notes.clone().unwrap_or_default();
                                    }
                                    let urg_lbl = if op.is_urgent {
                                        egui::RichText::new("⚡ Sürgős").color(p.red).strong()
                                    } else {
                                        egui::RichText::new("Normál").color(p.text_secondary)
                                    };
                                    if ui.small_button(urg_lbl).on_hover_text("Sürgősségi prioritás átkapcsolása (előre sorolja a terminálban)").clicked() {
                                        let next_urg = !op.is_urgent;
                                        let next_rank = if next_urg { 10 } else { 100 };
                                        if api.post::<_, serde_json::Value>(
                                            &format!("/api/v1/mes/operations/{}/priority", op.id),
                                            &SetOperationPriorityRequest { priority_rank: next_rank, is_urgent: next_urg },
                                        ).is_ok() {
                                            let _ = state.refresh(api);
                                            action = AdminAction::Toast(if next_urg { "Művelet SÜRGŐS prioritásra állítva!".into() } else { "Prioritás visszaállítva normálra.".into() }, false);
                                        }
                                    }
                                    if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                        match api.delete::<serde_json::Value>(&format!("/api/v1/admin/operations/{}", op.id)) {
                                            Ok(_) => {
                                                let _ = state.refresh(api);
                                                action = AdminAction::Toast("Művelet törölve!".into(), false);
                                            }
                                            Err(e) => action = AdminAction::Toast(e, true),
                                        }
                                    }
                                }
                                ui.label(egui::RichText::new(format!("{} / {} {} [{}] | Nyitott: {} | Norma: {}s", op.gyr_id, op.op_number, op.op_name, op.workstation_code, op.open_qty, op.std_time_sec_per_unit)).monospace().size(11.5));
                            });
                        }
                    });
                });
            });
        }

        // === 3. INFRASTRUCTURE (PLANTS, HALLS, WORKSTATIONS), REASONS & PRINTERS ===
        AdminSubTab::InfraAndReasons => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    // PLANTS
                    ui.label(egui::RichText::new("ÜZEMEK (Új, Módosítás, Törlés)").strong().color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([75.0, 22.0], egui::TextEdit::singleline(&mut state.plant_code).hint_text("Üzem kód"));
                        ui.add_sized([150.0, 22.0], egui::TextEdit::singleline(&mut state.plant_name).hint_text("Üzem neve"));
                        ui.checkbox(&mut state.plant_active, "Aktív");
                        if ui.button("💾 Üzem mentése").clicked() && !state.plant_code.trim().is_empty() {
                            match api.post::<_, serde_json::Value>(
                                "/api/v1/admin/plants",
                                &PlantDto { code: state.plant_code.clone(), name: state.plant_name.clone(), flow_x: 0, flow_y: 0, active: state.plant_active },
                            ) {
                                Ok(_) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast("Üzem mentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });
                    for pl in state.plants.clone() {
                        ui.horizontal(|ui| {
                            if ui.small_button("Szerk.").clicked() {
                                state.plant_code = pl.code.clone();
                                state.plant_name = pl.name.clone();
                                state.plant_active = pl.active;
                            }
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                match api.delete::<serde_json::Value>(&format!("/api/v1/admin/plants/{}", urlencoding::encode(&pl.code))) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = AdminAction::Toast("Üzem törölve/inaktiválva!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                            ui.label(egui::RichText::new(format!("{} — {} {}", pl.code, pl.name, if pl.active { "" } else { "[INAKTÍV]" })).monospace().size(11.5));
                        });
                    }

                    ui.separator();
                    // HALLS
                    ui.label(egui::RichText::new("CSARNOKOK / RÉSZLEGEK (Új, Módosítás, Törlés)").strong().color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([95.0, 22.0], egui::TextEdit::singleline(&mut state.hall_code).hint_text("Csarnok kód"));
                        ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.hall_name).hint_text("Csarnok neve"));
                        ui.add_sized([65.0, 22.0], egui::TextEdit::singleline(&mut state.hall_plant).hint_text("Üzem"));
                        ui.checkbox(&mut state.hall_active, "Aktív");
                        if ui.button("💾 Csarnok mentése").clicked() && !state.hall_code.trim().is_empty() {
                            match api.post::<_, serde_json::Value>(
                                "/api/v1/admin/halls",
                                &HallDto { code: state.hall_code.clone(), name: state.hall_name.clone(), plant_code: state.hall_plant.clone(), olm_mode_override: None, flow_x: 0, flow_y: 0, active: state.hall_active },
                            ) {
                                Ok(_) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast("Csarnok mentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });
                    for h in state.halls.clone() {
                        ui.horizontal(|ui| {
                            if ui.small_button("Szerk.").clicked() {
                                state.hall_code = h.code.clone();
                                state.hall_name = h.name.clone();
                                state.hall_plant = h.plant_code.clone();
                                state.hall_active = h.active;
                            }
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                match api.delete::<serde_json::Value>(&format!("/api/v1/admin/halls/{}", urlencoding::encode(&h.code))) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = AdminAction::Toast("Csarnok törölve/inaktiválva!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                            ui.label(egui::RichText::new(format!("{} — {} [{}] {}", h.code, h.name, h.plant_code, if h.active { "" } else { "[INAKTÍV]" })).monospace().size(11.5));
                        });
                    }

                    ui.separator();
                    // WORKSTATIONS
                    ui.label(egui::RichText::new("GÉPCSOPORTOK / MUNKAHELYEK (Új, Módosítás, Törlés)").strong().color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([80.0, 22.0], egui::TextEdit::singleline(&mut state.new_ws_code).hint_text("Kód"));
                        ui.add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut state.new_ws_name).hint_text("Megnevezés"));
                        ui.add_sized([65.0, 22.0], egui::TextEdit::singleline(&mut state.new_ws_plant).hint_text("Üzem"));
                        ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.new_ws_hall).hint_text("Csarnok"));
                        ui.add_sized([40.0, 22.0], egui::TextEdit::singleline(&mut state.new_ws_fx).hint_text("X"));
                        ui.add_sized([40.0, 22.0], egui::TextEdit::singleline(&mut state.new_ws_fy).hint_text("Y"));
                        ui.checkbox(&mut state.new_ws_parallel, "Párhuzamos");
                        ui.checkbox(&mut state.new_ws_req_comp, "Komp. kötelező");
                        ui.checkbox(&mut state.new_ws_active, "Aktív");
                        if ui.button("💾 Gépcsoport mentése").clicked() && !state.new_ws_code.trim().is_empty() {
                            let fx = state.new_ws_fx.parse::<i32>().unwrap_or(300);
                            let fy = state.new_ws_fy.parse::<i32>().unwrap_or(220);
                            match api.post::<_, serde_json::Value>(
                                "/api/v1/admin/workstations",
                                &WorkstationDto {
                                    code: state.new_ws_code.clone(),
                                    name: state.new_ws_name.clone(),
                                    plant_code: state.new_ws_plant.clone(),
                                    hall_code: if state.new_ws_hall.is_empty() { None } else { Some(state.new_ws_hall.clone()) },
                                    flow_x: fx,
                                    flow_y: fy,
                                    allow_parallel_jobs: state.new_ws_parallel,
                                    require_competency: state.new_ws_req_comp,
                                    active: state.new_ws_active,
                                },
                            ) {
                                Ok(_) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast("Gépcsoport mentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });
                    egui::ScrollArea::vertical().id_salt("ws_admin_scroll").max_height(150.0).show(ui, |ui| {
                        for ws in state.workstations.clone() {
                            ui.horizontal(|ui| {
                                if ui.small_button("Szerk.").clicked() {
                                    state.new_ws_code = ws.code.clone();
                                    state.new_ws_name = ws.name.clone();
                                    state.new_ws_plant = ws.plant_code.clone();
                                    state.new_ws_hall = ws.hall_code.clone().unwrap_or_default();
                                    state.new_ws_fx = ws.flow_x.to_string();
                                    state.new_ws_fy = ws.flow_y.to_string();
                                    state.new_ws_parallel = ws.allow_parallel_jobs;
                                    state.new_ws_active = ws.active;
                                }
                                if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                    match api.delete::<serde_json::Value>(&format!("/api/v1/admin/workstations/{}", urlencoding::encode(&ws.code))) {
                                        Ok(_) => {
                                            let _ = state.refresh(api);
                                            action = AdminAction::Toast("Gépcsoport törölve/inaktiválva!".into(), false);
                                        }
                                        Err(e) => action = AdminAction::Toast(e, true),
                                    }
                                }
                                ui.label(egui::RichText::new(format!("{} — {} [{} / {}] {}", ws.code, ws.name, ws.plant_code, ws.hall_code.as_deref().unwrap_or("-"), if ws.active { "" } else { "[INAKTÍV]" })).monospace().size(11.5));
                            });
                        }
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    // PRINTERS
                    ui.label(egui::RichText::new("HÁLÓZATI NYOMTATÓK").strong().color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut state.new_prt_name).hint_text("Név"));
                        ui.add_sized([95.0, 22.0], egui::TextEdit::singleline(&mut state.new_prt_ip).hint_text("IP"));
                        ui.add_sized([50.0, 22.0], egui::TextEdit::singleline(&mut state.new_prt_port).hint_text("9100"));
                        if ui.button("💾 Nyomtató").clicked() && !state.new_prt_name.is_empty() {
                            let port = state.new_prt_port.parse::<u16>().unwrap_or(9100);
                            let _ = api.post::<_, serde_json::Value>("/api/v1/printers", &json!({
                                "name": state.new_prt_name,
                                "ip_address": state.new_prt_ip,
                                "port": port,
                                "protocol": "RAW_ZPL_9100",
                                "default_workstation": state.new_prt_ws,
                            }));
                            let _ = state.refresh(api);
                        }
                    });
                    for pr in state.printers.clone() {
                        ui.horizontal(|ui| {
                            ui.colored_label(if pr.online { p.green } else { p.red }, if pr.online { "● ONLINE" } else { "● OFFLINE" });
                            ui.label(egui::RichText::new(format!("{} ({}:{})", pr.name, pr.ip_address, pr.port)).monospace().size(11.5));
                            if ui.small_button("Teszt").clicked() {
                                let _ = api.post::<_, serde_json::Value>(&format!("/api/v1/printers/{}/probe", pr.id), &json!({}));
                                let _ = state.refresh(api);
                            }
                            if ui.small_button("Szerk.").clicked() {
                                state.new_prt_name = pr.name.clone();
                                state.new_prt_ip = pr.ip_address.clone();
                                state.new_prt_port = pr.port.to_string();
                                state.new_prt_ws = pr.default_workstation.clone().unwrap_or_default();
                            }
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                let _ = api.delete::<serde_json::Value>(&format!("/api/v1/admin/printers/{}", pr.id));
                                let _ = state.refresh(api);
                            }
                        });
                    }

                    ui.separator();
                    ui.label(egui::RichText::new("ÁLLÁSIDŐ OK-KÓDOK (Új, Módosítás, Törlés)").strong().color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.dt_code).hint_text("Kód"));
                        ui.add_sized([140.0, 22.0], egui::TextEdit::singleline(&mut state.dt_desc).hint_text("Leírás"));
                        ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.dt_cat).hint_text("Kategória"));
                        ui.checkbox(&mut state.dt_planned, "Tervezett");
                        ui.checkbox(&mut state.dt_active, "Aktív");
                        if ui.button("💾 Mentés").clicked() && !state.dt_code.trim().is_empty() {
                            let _ = api.post::<_, serde_json::Value>("/api/v1/admin/downtime-reasons", &json!({
                                "code": state.dt_code, "description": state.dt_desc, "category": state.dt_cat,
                                "is_planned": state.dt_planned, "active": state.dt_active,
                            }));
                            let _ = state.refresh(api);
                            action = AdminAction::Toast("Állásidő kód mentve!".into(), false);
                        }
                    });
                    egui::ScrollArea::vertical().id_salt("dt_reasons_scroll").max_height(150.0).show(ui, |ui| {
                        for d in state.downtime_reasons.clone() {
                            ui.horizontal(|ui| {
                                if ui.small_button("Szerk.").clicked() {
                                    state.dt_code = d.code.clone();
                                    state.dt_desc = d.description.clone();
                                    state.dt_cat = d.category.clone();
                                    state.dt_planned = d.is_planned;
                                    state.dt_active = d.active;
                                }
                                if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                    let _ = api.delete::<serde_json::Value>(&format!("/api/v1/admin/downtime-reasons/{}", urlencoding::encode(&d.code)));
                                    let _ = state.refresh(api);
                                }
                                ui.label(egui::RichText::new(format!("{:<4} | {} [{}] {}", d.code, d.description, d.category, if d.active { "" } else { "[INAKTÍV]" })).monospace().size(11.5));
                            });
                        }
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("SELEJT OK-KÓDOK (Új, Módosítás, Törlés)").strong().color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.scr_code).hint_text("Kód"));
                        ui.add_sized([150.0, 22.0], egui::TextEdit::singleline(&mut state.scr_desc).hint_text("Leírás"));
                        ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.scr_cat).hint_text("Kategória"));
                        ui.checkbox(&mut state.scr_active, "Aktív");
                        if ui.button("💾 Mentés").clicked() && !state.scr_code.trim().is_empty() {
                            let _ = api.post::<_, serde_json::Value>("/api/v1/admin/scrap-reasons", &json!({
                                "code": state.scr_code, "description": state.scr_desc, "category": state.scr_cat, "active": state.scr_active,
                            }));
                            let _ = state.refresh(api);
                            action = AdminAction::Toast("Selejt kód mentve!".into(), false);
                        }
                    });
                    for s in state.scrap_reasons.clone() {
                        ui.horizontal(|ui| {
                            if ui.small_button("Szerk.").clicked() {
                                state.scr_code = s.code.clone();
                                state.scr_desc = s.description.clone();
                                state.scr_cat = s.category.clone();
                                state.scr_active = s.active;
                            }
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                let _ = api.delete::<serde_json::Value>(&format!("/api/v1/admin/scrap-reasons/{}", urlencoding::encode(&s.code)));
                                let _ = state.refresh(api);
                            }
                            ui.label(egui::RichText::new(format!("{:<4} | {} [{}]", s.code, s.description, s.category)).monospace().size(11.5));
                        });
                    }
                });
            });
        }

        // === 4. OLM SETTINGS, SHIFTS & BREAKS (FULL CRUD) ===
        AdminSubTab::SettingsAndBreaks => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("RENDSZERBEÁLLÍTÁSOK (OLM & TAKTIDŐ)").strong().size(13.0).color(p.accent));
                    ui.add_space(6.0);
                    egui::ComboBox::from_label("OLM Munkaügyi Üzemmód")
                        .selected_text(state.settings.olm_mode.as_str())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.settings.olm_mode, OlmMode::Disabled, "DISABLED (Kikapcsolva)");
                            ui.selectable_value(&mut state.settings.olm_mode, OlmMode::OptionalSoft, "OPTIONAL_SOFT (Laza mód)");
                            ui.selectable_value(&mut state.settings.olm_mode, OlmMode::StrictAutoKickout, "STRICT_AUTO_KICKOUT (Szigorú kidobó)");
                        });
                    ui.horizontal(|ui| {
                        ui.label("Taktidő tanulás min. mintaszám:");
                        ui.add(egui::DragValue::new(&mut state.settings.takt_min_samples).range(2..=100));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Taktidő eltérés küszöb (%):");
                        ui.add(egui::DragValue::new(&mut state.settings.takt_threshold_percent).range(1.0..=50.0).speed(0.5));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Heartbeat timeout (mp):");
                        ui.add(egui::DragValue::new(&mut state.settings.heartbeat_timeout_sec).range(30..=3600));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Max műszakhossz (óra):");
                        ui.add(egui::DragValue::new(&mut state.settings.max_shift_hours).range(6..=24));
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("OLM KAPURENDSZER & API KULCSOK").strong().size(12.5).color(p.accent));
                    ui.label(
                        egui::RichText::new("Webhook: POST /api/v1/olm/gate-event  |  Header: X-OLM-API-Key")
                            .monospace()
                            .size(10.5)
                            .color(p.text_secondary),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Bejövő OLM API kulcs:");
                        ui.add_sized(
                            [210.0, 22.0],
                            egui::TextEdit::singleline(&mut state.settings.olm_inbound_api_key)
                                .password(!state.show_olm_keys)
                                .hint_text("pl. MES-OLM-GATE-KEY-2026"),
                        );
                        if ui.small_button(if state.show_olm_keys { "🙈 Rejt" } else { "👁 Mutat" }).clicked() {
                            state.show_olm_keys = !state.show_olm_keys;
                        }
                        if ui.small_button("🎲 Új kulcs").clicked() {
                            let ms = chrono::Utc::now().timestamp_millis();
                            state.settings.olm_inbound_api_key = format!("OLM-KEY-{:X}", ms);
                            state.show_olm_keys = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Kimenő OLM API URL:  ");
                        ui.add_sized(
                            [250.0, 22.0],
                            egui::TextEdit::singleline(&mut state.settings.olm_external_api_url)
                                .hint_text("https://olm.ceg.hu/api/events (opcionális)"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Kimenő OLM API kulcs:");
                        ui.add_sized(
                            [210.0, 22.0],
                            egui::TextEdit::singleline(&mut state.settings.olm_external_api_key)
                                .password(!state.show_olm_keys)
                                .hint_text("Külső OLM X-OLM-API-Key (opcionális)"),
                        );
                    });
                    ui.checkbox(
                        &mut state.settings.olm_auto_close_jobs_on_gate_exit,
                        "Kapukilépéskor (CHECK_OUT) elfelejtett nyitott munkák automatikus lezárása 0 darabbal",
                    );
                    ui.checkbox(
                        &mut state.settings.daily_task_plan_enabled,
                        "Opcionális napi műszakvezetői feladatterv megjelenítése a terminálokon",
                    );

                    ui.add_space(6.0);
                    if ui.button("💾 Beállítások & API kulcsok mentése").clicked() {
                        match api.put::<_, serde_json::Value>("/api/v1/admin/settings", &state.settings) {
                            Ok(_) => action = AdminAction::Toast("Rendszerbeállítások és OLM API kulcsok elmentve!".into(), false),
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }

                    ui.separator();
                    ui.label(
                        egui::RichText::new("📂 HÁLÓZATI MEGOSZTOTT PDF RAJZTÁR (SZERVEROLDALI MAPPA)")
                            .strong()
                            .size(12.0)
                            .color(p.accent),
                    );
                    ui.label(
                        egui::RichText::new("A dolgozói kliensek közvetlenül a szerveren keresztül tallózzák és nyitják meg innen a PDF/SVG/képes rajzokat (nem kell másolni minden terminálra).")
                            .size(11.0)
                            .color(p.text_secondary),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized(
                            [280.0, 22.0],
                            egui::TextEdit::singleline(&mut state.shared_drawings_dir)
                                .hint_text(r"pl. \\SZERVER\Rajzok vagy D:\TermekRajzok"),
                        );
                        pill_badge(
                            ui,
                            if state.shared_drawings_exists { "Mappa elérhető ✓" } else { "Nem található" },
                            if state.shared_drawings_exists { p.green } else { p.amber },
                            p,
                        );
                        if ui.button("💾 Rajzmappa mentése").clicked() {
                            match api.put::<_, SharedDrawingsConfigDto>(
                                "/api/v1/drawings/shared-config",
                                &json!({ "shared_dir": state.shared_drawings_dir }),
                            ) {
                                Ok(res) => {
                                    state.shared_drawings_dir = res.shared_dir;
                                    state.shared_drawings_exists = res.exists;
                                    let msg = if res.exists {
                                        "Központi rajzmappa mentve és ellenőrizve (elérhető)!"
                                    } else {
                                        "Rajzmappa elmentve, de ezen az útvonalon jelenleg nem elérhető a szerverről!"
                                    };
                                    action = AdminAction::Toast(msg.into(), !res.exists);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("KAPU ESEMÉNY SZIMULÁTOR (OLM TESZT)").strong().size(11.5).color(p.text_secondary));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([80.0, 22.0], egui::TextEdit::singleline(&mut state.sim_gate_op_code).hint_text("Operátor kód"));
                        ui.add_sized([95.0, 22.0], egui::TextEdit::singleline(&mut state.sim_gate_rfid).hint_text("vagy RFID UID"));
                        ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.sim_gate_id).hint_text("Kapu ID"));
                        if ui.button("🚪 Kapu Belépés (IN)").clicked() {
                            let req = OlmGateEventRequest {
                                event_type: "CHECK_IN".into(),
                                operator_code: if state.sim_gate_op_code.trim().is_empty() { None } else { Some(state.sim_gate_op_code.trim().to_string()) },
                                rfid_card_uid: if state.sim_gate_rfid.trim().is_empty() { None } else { Some(state.sim_gate_rfid.trim().to_string()) },
                                shift_code: Some("DE".into()),
                                gate_id: Some(state.sim_gate_id.trim().to_string()),
                                api_key: None,
                            };
                            match api.post::<_, OlmGateEventResponse>("/api/v1/olm/gate-simulate", &req) {
                                Ok(r) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast(r.message, false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                        if ui.button("🚪 Kapu Kilépés (OUT / 0 db zárás)").clicked() {
                            let req = OlmGateEventRequest {
                                event_type: "CHECK_OUT".into(),
                                operator_code: if state.sim_gate_op_code.trim().is_empty() { None } else { Some(state.sim_gate_op_code.trim().to_string()) },
                                rfid_card_uid: if state.sim_gate_rfid.trim().is_empty() { None } else { Some(state.sim_gate_rfid.trim().to_string()) },
                                shift_code: None,
                                gate_id: Some(state.sim_gate_id.trim().to_string()),
                                api_key: None,
                            };
                            match api.post::<_, OlmGateEventResponse>("/api/v1/olm/gate-simulate", &req) {
                                Ok(r) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast(r.message, false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("MŰSZAKOK (Új, Módosítás, Törlés)").strong().color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([50.0, 22.0], egui::TextEdit::singleline(&mut state.shf_code).hint_text("Kód"));
                        ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(&mut state.shf_name).hint_text("Műszak neve"));
                        ui.add_sized([50.0, 22.0], egui::TextEdit::singleline(&mut state.shf_start).hint_text("06:00"));
                        ui.add_sized([50.0, 22.0], egui::TextEdit::singleline(&mut state.shf_end).hint_text("14:00"));
                        ui.add_sized([50.0, 22.0], egui::TextEdit::singleline(&mut state.shf_mins).hint_text("480p"));
                        ui.checkbox(&mut state.shf_active, "Aktív");
                        if ui.button("💾 Műszak").clicked() && !state.shf_code.trim().is_empty() {
                            let mins = state.shf_mins.parse::<i32>().unwrap_or(480);
                            let _ = api.post::<_, serde_json::Value>("/api/v1/admin/shifts", &ShiftDto {
                                id: 0, code: state.shf_code.clone(), name: state.shf_name.clone(),
                                start_hhmm: state.shf_start.clone(), end_hhmm: state.shf_end.clone(),
                                planned_minutes: mins, active: state.shf_active,
                            });
                            let _ = state.refresh(api);
                            action = AdminAction::Toast("Műszak mentve!".into(), false);
                        }
                    });
                    for s in state.shifts.clone() {
                        ui.horizontal(|ui| {
                            if ui.small_button("Szerk.").clicked() {
                                state.shf_code = s.code.clone();
                                state.shf_name = s.name.clone();
                                state.shf_start = s.start_hhmm.clone();
                                state.shf_end = s.end_hhmm.clone();
                                state.shf_mins = s.planned_minutes.to_string();
                                state.shf_active = s.active;
                            }
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                let _ = api.delete::<serde_json::Value>(&format!("/api/v1/admin/shifts/{}", urlencoding::encode(&s.code)));
                                let _ = state.refresh(api);
                            }
                            ui.label(egui::RichText::new(format!("{} — {} ({}-{}, {} perc) {}", s.code, s.name, s.start_hhmm, s.end_hhmm, s.planned_minutes, if s.active { "" } else { "[INAKTÍV]" })).monospace().size(11.5));
                        });
                    }
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("MŰSZAK SZÜNETEK (Új, Módosítás, Törlés)").strong().size(13.0).color(p.accent));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(&mut state.new_brk_name).hint_text("Szünet neve"));
                        ui.add_sized([80.0, 22.0], egui::TextEdit::singleline(&mut state.new_brk_hall).hint_text("Csarnok (opc.)"));
                        ui.add_sized([50.0, 22.0], egui::TextEdit::singleline(&mut state.new_brk_shift).hint_text("Műszak"));
                        ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.new_brk_start).hint_text("09:00"));
                        ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.new_brk_end).hint_text("09:15"));
                        ui.checkbox(&mut state.new_brk_paid, "Fizetett");
                        ui.checkbox(&mut state.new_brk_auto, "Auto levonás");
                        ui.checkbox(&mut state.new_brk_active, "Aktív");
                        let btn_lbl = if state.brk_edit_id > 0 { "💾 Módosítás mentése" } else { "+ Új szünet" };
                        if ui.button(btn_lbl).clicked() && !state.new_brk_name.is_empty() {
                            match api.post::<_, serde_json::Value>(
                                "/api/v1/admin/breaks",
                                &BreakDto {
                                    id: state.brk_edit_id,
                                    hall_code: if state.new_brk_hall.trim().is_empty() { None } else { Some(state.new_brk_hall.trim().to_string()) },
                                    shift_code: if state.new_brk_shift.trim().is_empty() { None } else { Some(state.new_brk_shift.trim().to_string()) },
                                    name: state.new_brk_name.clone(),
                                    start_hhmm: state.new_brk_start.clone(),
                                    end_hhmm: state.new_brk_end.clone(),
                                    is_paid: state.new_brk_paid,
                                    auto_deduct: state.new_brk_auto,
                                    active: state.new_brk_active,
                                },
                            ) {
                                Ok(_) => {
                                    state.brk_edit_id = 0;
                                    state.new_brk_name.clear();
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast("Szünet elmentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                        if state.brk_edit_id > 0 && ui.button("Új mód").clicked() {
                            state.brk_edit_id = 0;
                            state.new_brk_name.clear();
                        }
                    });
                    ui.separator();
                    for b in state.breaks.clone() {
                        ui.horizontal(|ui| {
                            if ui.small_button("Szerk.").clicked() {
                                state.brk_edit_id = b.id;
                                state.new_brk_name = b.name.clone();
                                state.new_brk_hall = b.hall_code.clone().unwrap_or_default();
                                state.new_brk_shift = b.shift_code.clone().unwrap_or_default();
                                state.new_brk_start = b.start_hhmm.clone();
                                state.new_brk_end = b.end_hhmm.clone();
                                state.new_brk_paid = b.is_paid;
                                state.new_brk_auto = b.auto_deduct;
                                state.new_brk_active = b.active;
                            }
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                match api.delete::<serde_json::Value>(&format!("/api/v1/admin/breaks/{}", b.id)) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = AdminAction::Toast("Szünet törölve!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                            ui.label(egui::RichText::new(format!(
                                "{} ({} - {}) [Műszak: {} | Csarnok: {}] | {} | {}",
                                b.name,
                                b.start_hhmm,
                                b.end_hhmm,
                                b.shift_code.as_deref().unwrap_or("Mind"),
                                b.hall_code.as_deref().unwrap_or("Mind"),
                                if b.is_paid { "Fizetett" } else { "Nem fizetett" },
                                if b.auto_deduct { "Auto-levonás" } else { "Kézi" }
                            )).monospace().size(11.5));
                        });
                    }
                });
            });
        }

        // === 5. CSV ENGINE ===
        AdminSubTab::CsvEngine => {
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("UNIVERZÁLIS CSV IMPORT / EXPORT MOTOR").strong().size(13.0).color(p.accent));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_label("Entitás")
                        .selected_text(&state.csv_selected_entity)
                        .show_ui(ui, |ui| {
                            for e in &state.csv_entities {
                                ui.selectable_value(&mut state.csv_selected_entity, e.clone(), e);
                            }
                        });

                    let b_tpl = ui.button("📋 Sablon betöltése");
                    if attach_tooltip(b_tpl, "CSV Sablon", "Betölti a kiválasztott tábla minta CSV sablonját.", None, tip_mode, p).clicked() {
                        match api.get_text(&format!("/api/v1/admin/csv/template/{}", state.csv_selected_entity)) {
                            Ok(t) => state.csv_text = t,
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }

                    let b_exp = ui.button("⬇ Exportálás fájlba");
                    if attach_tooltip(b_exp, "Élő CSV Export", "Letölti és elmenti a tábla összes adatát.", None, tip_mode, p).clicked() {
                        match api.get_text(&format!("/api/v1/admin/csv/export/{}", state.csv_selected_entity)) {
                            Ok(txt) => {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name(format!("{}_export.csv", state.csv_selected_entity))
                                    .save_file()
                                {
                                    let _ = std::fs::write(&path, txt);
                                    action = AdminAction::Toast(format!("Exportálva: {}", path.display()), false);
                                } else {
                                    state.csv_text = txt;
                                }
                            }
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }

                    if ui.button("📂 CSV fájl megnyitása").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv", "txt"]).pick_file() {
                            if let Ok(bytes) = std::fs::read(&path) {
                                state.csv_text = String::from_utf8_lossy(&bytes).to_string();
                            }
                        }
                    }

                    let b_dry = ui.button("🔍 Próbafuttatás (mentés nélkül)");
                    if attach_tooltip(b_dry, "Előnézeti ellenőrzés", "Ellenőrzi az összes CSV sort adatbázis-módosítás nélkül.", None, tip_mode, p).clicked() {
                        match api.post::<_, CsvImportResult>(
                            &format!("/api/v1/admin/csv/import/{}", state.csv_selected_entity),
                            &CsvImportRequest { csv_content: state.csv_text.clone(), dry_run: true },
                        ) {
                            Ok(res) => state.csv_result = Some(res),
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }

                    let b_imp = ui.button(egui::RichText::new("⬆ Importálás (Upsert)").strong().color(p.green));
                    if attach_tooltip(b_imp, "Végleges CSV Import", "Beszúrja az új és frissíti a meglévő rekordokat.", None, tip_mode, p).clicked() {
                        match api.post::<_, CsvImportResult>(
                            &format!("/api/v1/admin/csv/import/{}", state.csv_selected_entity),
                            &CsvImportRequest { csv_content: state.csv_text.clone(), dry_run: false },
                        ) {
                            Ok(res) => {
                                state.csv_result = Some(res);
                                let _ = state.refresh(api);
                            }
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }
                });

                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::multiline(&mut state.csv_text)
                        .desired_rows(10)
                        .desired_width(f32::INFINITY)
                        .code_editor(),
                );

                if let Some(res) = &state.csv_result {
                    ui.add_space(6.0);
                    let col = if res.errors.is_empty() { p.green } else { p.red };
                    ui.colored_label(
                        col,
                        format!(
                            "Eredmény ({}) — Összes sor: {} | Érvényes: {} | Beszúrt: {} | Frissített: {} | Hibák: {}",
                            if res.dry_run { "DRY-RUN" } else { "VÉGREHAJTVA" },
                            res.total_rows, res.valid_rows, res.inserted, res.updated, res.errors.len()
                        ),
                    );
                    for err in &res.errors {
                        ui.colored_label(p.red, format!("  Sor {}: {}", err.line, err.message));
                    }
                }
            });

            ui.add_space(8.0);
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("🏭 QAD / ERP ÖSSZEVONT IMPORT (Cikk + GYR + Művelet egyetlen CSV/TSV fájlból)").strong().size(13.0).color(p.accent));
                ui.label(egui::RichText::new("Támogatja a ; / TAB / , elválasztást, UTF-8 és Windows-1250 kódolást, valamint a QAD oszlopneveket (wo_lot, wo_nbr, wo_part, pt_desc1, wo_qty_ord, wo_due_date, wr_op, wr_desc, wr_wkctr, wr_run, wr_setup).").size(11.0).color(p.text_secondary));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("📋 QAD Minta betöltése").clicked() {
                        state.qad_text = "wo_lot;wo_nbr;wo_part;pt_desc1;pt_um;wo_qty_ord;wo_due_date;wr_op;wr_desc;wr_wkctr;wr_mch;wr_run;wr_setup;surgos\n4109910;VS-2026-9910;VSZ-KSZ-600A;IP54 Ipari Kapcsolószekrény 600x800;db;45;2026-12-24;30;Főkapcsoló & érintkezőpár bekötés;SZS;SZS-SZ-02;115;300;1\n".into();
                    }
                    if ui.button("📂 QAD Fájl megnyitása").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("QAD CSV/TSV", &["csv", "tsv", "txt"]).pick_file() {
                            if let Ok(bytes) = std::fs::read(&path) {
                                state.qad_text = String::from_utf8_lossy(&bytes).to_string();
                            }
                        }
                    }
                    if ui.button("🔍 QAD Próbafuttatás").clicked() {
                        match api.post::<_, QadImportResultDto>(
                            "/api/v1/admin/qad/import",
                            &CsvImportRequest { csv_content: state.qad_text.clone(), dry_run: true },
                        ) {
                            Ok(r) => state.qad_result = Some(r),
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }
                    if ui.button(egui::RichText::new("⬆ QAD Végleges Import").strong().color(p.green)).clicked() {
                        match api.post::<_, QadImportResultDto>(
                            "/api/v1/admin/qad/import",
                            &CsvImportRequest { csv_content: state.qad_text.clone(), dry_run: false },
                        ) {
                            Ok(r) => {
                                state.qad_result = Some(r);
                                let _ = state.refresh(api);
                                action = AdminAction::Toast("QAD gyártási adatok sikeresen importálva!".into(), false);
                            }
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }
                });
                ui.add(
                    egui::TextEdit::multiline(&mut state.qad_text)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .code_editor(),
                );
                if let Some(qr) = &state.qad_result {
                    let col = if qr.errors.is_empty() { p.green } else { p.amber };
                    ui.colored_label(
                        col,
                        format!(
                            "QAD Eredmény ({} | {}) — Sorok: {}/{} | Cikk: +{} | GYR: +{} | Művelet: +{} | Hibák: {}",
                            if qr.dry_run { "ELŐNÉZET" } else { "BEÍRVA" },
                            qr.delimiter_detected, qr.valid_rows, qr.total_rows,
                            qr.items_upserted, qr.work_orders_upserted, qr.operations_upserted, qr.errors.len()
                        ),
                    );
                    for err in &qr.errors {
                        ui.colored_label(p.red, format!("  Sor {}: {}", err.line, err.message));
                    }
                }
            });
        }

        // === 6. AUDIT LOG + LIVE SERVER LOG FILE VIEWER ===
        AdminSubTab::AuditLog => {
            card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("MEGMÁSÍTHATATLAN AUDIT NAPLÓ (SHA-256 LÁNC)").strong().color(p.accent));
                    if ui.button("🔒 Lánc integritás ellenőrzése").clicked() {
                        match api.get::<AuditVerifyResponse>("/api/v1/admin/audit/verify") {
                            Ok(v) => state.audit_verify = Some(v),
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }
                    if let Some(v) = &state.audit_verify {
                        if v.valid {
                            ui.colored_label(p.green, format!("✓ LÁNC ÉRINTETLEN ({} sor ellenőrizve)", v.checked_rows));
                        } else {
                            ui.colored_label(p.red, format!("⚠ MANIPULÁCIÓ ÉSZLELVE (Első hibás ID: {:?})", v.first_corrupted_id));
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::both().id_salt("audit_tbl_scroll").max_height(240.0).show(ui, |ui| {
                    egui::Grid::new("audit_grid").striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
                        let w = resizable_table_header(
                            ui,
                            "audit_grid",
                            &[
                                ("ID", 55.0),
                                ("Ki", 95.0),
                                ("Művelet", 130.0),
                                ("Entitás", 110.0),
                                ("Azonosító", 110.0),
                                ("Adat", 260.0),
                                ("Row Hash (SHA-256)", 150.0),
                            ],
                            p,
                        );
                        for a in state.audit_logs.iter().take(120) {
                            col_cell(ui, w[0], |ui| {
                                ui.label(egui::RichText::new(format!("#{}", a.id)).monospace().size(11.0));
                            });
                            col_cell(ui, w[1], |ui| {
                                ui.label(a.actor_code.as_deref().unwrap_or("-"));
                            });
                            col_cell(ui, w[2], |ui| {
                                ui.label(egui::RichText::new(&a.action).monospace().size(11.0).color(p.accent));
                            });
                            col_cell(ui, w[3], |ui| {
                                ui.label(&a.entity_type);
                            });
                            col_cell(ui, w[4], |ui| {
                                ui.label(&a.entity_id);
                            });
                            col_cell(ui, w[5], |ui| {
                                ui.label(a.new_json.as_deref().unwrap_or("-"));
                            });
                            col_cell(ui, w[6], |ui| {
                                let short_hash: String = a.row_hash.chars().take(16).collect();
                                ui.label(egui::RichText::new(format!("{short_hash}…")).monospace().size(11.0).color(p.text_secondary));
                            });
                            ui.end_row();
                        }
                    });
                });
            });

            ui.add_space(8.0);
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("SZERVER NAPLÓFÁJL (logs/mes_server.log — minden kérés, belépés/kilépés, WebSocket, audit)").strong().color(p.accent));
                ui.separator();
                egui::ScrollArea::vertical().id_salt("srv_log_scroll").max_height(200.0).show(ui, |ui| {
                    for line in state.server_log_lines.iter().rev() {
                        ui.label(egui::RichText::new(line).monospace().size(11.0));
                    }
                });
            });
        }

        // === TERMINÁLOK & IP-CÍMEK ===
        AdminSubTab::Terminals => {
            let online_cnt = state.terminals.iter().filter(|t| t.online).count();
            let named_cnt = state.terminals.iter().filter(|t| t.custom_name.is_some()).count();
            ui.horizontal_wrapped(|ui| {
                kpi_tile(ui, "Összes terminál", &state.terminals.len().to_string(), Some("Csatlakozott IP-k"), p.accent, p);
                kpi_tile(ui, "Online terminálok", &online_cnt.to_string(), Some("Élő WebSocket"), p.green, p);
                kpi_tile(ui, "Elnevezett terminál", &named_cnt.to_string(), Some("Admin által kiosztott név"), p.secondary_accent, p);
            });
            ui.add_space(8.0);

            card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("CSATLAKOZOTT TERMINÁLOK, IP-CÍMEK ÉS ELNEVEZÉS").strong().color(p.accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("⟳ Lista frissítése").clicked() {
                            state.terminals = api.get("/api/v1/admin/terminals").unwrap_or_default();
                        }
                    });
                });
                ui.label(
                    egui::RichText::new("Az admin által megadott nevet a terminál azonnal átveszi a saját ablakán, fejlécében és belépőképernyőjén.")
                        .size(11.5)
                        .color(p.text_secondary),
                );
                ui.add_space(6.0);

                egui::ScrollArea::horizontal().id_salt("terminals_hscroll").show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("terminals_vscroll").max_height(290.0).show(ui, |ui| {
                        egui::Grid::new("terminals_grid").striped(true).spacing([6.0, 6.0]).show(ui, |ui| {
                            let w = resizable_table_header(
                                ui,
                                "terminals_grid",
                                &[
                                    ("Állapot", 80.0),
                                    ("Terminál neve", 185.0),
                                    ("IP-cím", 125.0),
                                    ("Munkahely", 110.0),
                                    ("Utolsó dolgozó", 170.0),
                                    ("Utoljára látva", 140.0),
                                    ("Kliens ID", 150.0),
                                    ("Művelet", 120.0),
                                ],
                                p,
                            );
                            for t in state.terminals.clone() {
                                col_cell(ui, w[0], |ui| {
                                    pill_badge(
                                        ui,
                                        if t.online { "Online" } else { "Offline" },
                                        if t.online { p.green } else { p.slate },
                                        p,
                                    );
                                });
                                col_cell(ui, w[1], |ui| {
                                    if let Some(cn) = &t.custom_name {
                                        ui.label(egui::RichText::new(cn).strong().color(p.accent));
                                    } else {
                                        ui.label(egui::RichText::new("(Nincs elnevezve)").color(p.text_secondary));
                                    }
                                });
                                col_cell(ui, w[2], |ui| {
                                    ui.label(egui::RichText::new(&t.ip_address).monospace().strong());
                                });
                                col_cell(ui, w[3], |ui| {
                                    ui.label(egui::RichText::new(t.workstation_code.as_deref().unwrap_or("-")).monospace());
                                });
                                col_cell(ui, w[4], |ui| {
                                    let op_txt = match (&t.last_operator_name, &t.last_operator_code) {
                                        (Some(n), Some(c)) => format!("{n} ({c})"),
                                        (_, Some(c)) => c.clone(),
                                        _ => "-".into(),
                                    };
                                    ui.label(op_txt);
                                });
                                col_cell(ui, w[5], |ui| {
                                    let short_ts: String = t.last_seen_at.chars().take(19).collect();
                                    ui.label(egui::RichText::new(short_ts.replace('T', " ")).monospace().size(11.0));
                                });
                                col_cell(ui, w[6], |ui| {
                                    ui.label(egui::RichText::new(&t.client_instance_id).monospace().size(11.0).color(p.text_secondary));
                                });
                                col_cell(ui, w[7], |ui| {
                                    if ui.small_button("✏ Elnevezés").clicked() {
                                        state.term_edit_id = t.client_instance_id.clone();
                                        state.term_edit_name = t.custom_name.clone().unwrap_or_default();
                                        state.term_edit_ws = t.workstation_code.clone().unwrap_or_default();
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                });
            });

            ui.add_space(8.0);
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("KIVÁLASZTOTT TERMINÁL ELNEVEZÉSE").strong().color(p.accent));
                ui.separator();
                if state.term_edit_id.trim().is_empty() {
                    ui.label(egui::RichText::new("Kattints a táblázatban egy terminál mellett az '✏ Elnevezés' gombra!").color(p.text_secondary));
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Kliens ID:");
                        ui.label(egui::RichText::new(&state.term_edit_id).monospace().strong().color(p.accent));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Terminál új neve:");
                        ui.add_sized(
                            [260.0, 24.0],
                            egui::TextEdit::singleline(&mut state.term_edit_name)
                                .hint_text("pl. Szekrényszerelő Sor #1 vagy AE Teszt PC-02"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Alap munkahely (opcionális):");
                        ui.add_sized([150.0, 24.0], egui::TextEdit::singleline(&mut state.term_edit_ws).hint_text("pl. SZS"));
                        egui::ComboBox::from_id_salt("term_ws_pick")
                            .width(180.0)
                            .selected_text(if state.term_edit_ws.is_empty() { "Válassz..." } else { &state.term_edit_ws })
                            .show_ui(ui, |ui| {
                                for ws in &state.workstations {
                                    ui.selectable_value(&mut state.term_edit_ws, ws.code.clone(), &ws.name);
                                }
                            });
                    });
                    ui.add_space(6.0);
                    if can_edit_users_roles {
                        if ui.button(egui::RichText::new("💾 Terminál név mentése & Kiküldése").strong().color(p.green)).clicked() {
                            let req = RenameTerminalRequest {
                                custom_name: state.term_edit_name.trim().to_string(),
                                workstation_code: if state.term_edit_ws.trim().is_empty() {
                                    None
                                } else {
                                    Some(state.term_edit_ws.trim().to_string())
                                },
                            };
                            match api.post::<_, serde_json::Value>(
                                &format!("/api/v1/admin/terminals/{}", urlencoding::encode(&state.term_edit_id)),
                                &req,
                            ) {
                                Ok(_) => {
                                    state.terminals = api.get("/api/v1/admin/terminals").unwrap_or_default();
                                    action = AdminAction::Toast(format!("Terminál '{}' névvel mentve és kiküldve!", state.term_edit_name.trim()), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    }
                }
            });
        }

        // === 7. KOMPETENCIA MÁTRIX & SZERSZÁMKALIBRÁCIÓ ===
        AdminSubTab::QualityAndComp => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("🛡 GÉPKEZELŐI KOMPETENCIA MÁTRIX").strong().color(p.accent));
                    ui.label(egui::RichText::new("Ha egy gépcsoportnál be van pipálva a 'Komp. kötelező', csak jogosítvánnyal vehető fel rá munka.").size(11.0).color(p.text_secondary));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let sel_op_lbl = state
                            .directory
                            .iter()
                            .find(|o| o.id == state.comp_op_id)
                            .map(|o| format!("{} — {}", o.code, o.full_name))
                            .unwrap_or_else(|| "Válassz operátort".into());
                        egui::ComboBox::from_id_salt("comp_op_combo")
                            .selected_text(sel_op_lbl)
                            .show_ui(ui, |ui| {
                                for o in &state.directory {
                                    ui.selectable_value(&mut state.comp_op_id, o.id, format!("{} — {}", o.code, o.full_name));
                                }
                            });
                        egui::ComboBox::from_id_salt("comp_ws_combo")
                            .selected_text(&state.comp_ws)
                            .show_ui(ui, |ui| {
                                for w in &state.workstations {
                                    ui.selectable_value(&mut state.comp_ws, w.code.clone(), format!("{} — {}", w.code, w.name));
                                }
                            });
                        ui.add_sized([80.0, 22.0], egui::TextEdit::singleline(&mut state.comp_level).hint_text("Szint"));
                        ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut state.comp_until).hint_text("YYYY-MM-DD"));
                        if ui.button("💾 Kompetencia mentése").clicked() && state.comp_op_id > 0 {
                            let req = UpsertCompetencyRequest {
                                operator_id: state.comp_op_id,
                                workstation_code: state.comp_ws.clone(),
                                level_name: state.comp_level.clone(),
                                certified_until: if state.comp_until.trim().is_empty() { None } else { Some(state.comp_until.trim().to_string()) },
                                notes: None,
                            };
                            match api.post::<_, serde_json::Value>("/api/v1/admin/competencies", &req) {
                                Ok(_) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast("Kompetencia elmentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });
                    ui.separator();
                    for c in state.competencies.clone() {
                        ui.horizontal(|ui| {
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                let _ = api.delete::<serde_json::Value>(&format!("/api/v1/admin/competencies/{}", c.id));
                                let _ = state.refresh(api);
                            }
                            ui.label(egui::RichText::new(format!(
                                "{} ({}) -> {} | {} | Lejárat: {}",
                                c.operator_code,
                                c.operator_name,
                                c.workstation_code,
                                c.level_name,
                                c.certified_until.as_deref().unwrap_or("Korlátlan")
                            )).size(11.5));
                        });
                    }
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("🛠 SZERSZÁMOK & MÉRŐESZKÖZÖK KALIBRÁCIÓJA").strong().color(p.accent));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([80.0, 22.0], egui::TextEdit::singleline(&mut state.tl_code).hint_text("Eszköz kód"));
                        ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.tl_name).hint_text("Megnevezés"));
                        ui.add_sized([85.0, 22.0], egui::TextEdit::singleline(&mut state.tl_ws).hint_text("Gép (opc.)"));
                        ui.add_sized([85.0, 22.0], egui::TextEdit::singleline(&mut state.tl_due).hint_text("YYYY-MM-DD"));
                        ui.add_sized([70.0, 22.0], egui::TextEdit::singleline(&mut state.tl_max_cycles).hint_text("Max ciklus"));
                        if ui.button("💾 Eszköz mentése").clicked() && !state.tl_code.trim().is_empty() {
                            let item = ToolingItemDto {
                                id: 0,
                                tool_code: state.tl_code.clone(),
                                name: state.tl_name.clone(),
                                workstation_code: if state.tl_ws.trim().is_empty() { None } else { Some(state.tl_ws.trim().to_string()) },
                                calibration_due: if state.tl_due.trim().is_empty() { None } else { Some(state.tl_due.trim().to_string()) },
                                max_cycles: state.tl_max_cycles.parse().unwrap_or(0),
                                current_cycles: 0,
                                status: "OK".into(),
                                active: true,
                            };
                            match api.post::<_, serde_json::Value>("/api/v1/admin/tooling", &item) {
                                Ok(_) => {
                                    let _ = state.refresh(api);
                                    action = AdminAction::Toast("Szerszám/mérőeszköz mentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });
                    ui.separator();
                    for tl in state.tooling.clone() {
                        ui.horizontal(|ui| {
                            if ui.small_button(egui::RichText::new("🗑").color(p.red)).clicked() {
                                let _ = api.delete::<serde_json::Value>(&format!("/api/v1/admin/tooling/{}", tl.id));
                                let _ = state.refresh(api);
                            }
                            let col = if tl.status == "OK" { p.green } else { p.red };
                            ui.colored_label(col, format!("[{}]", hu_tool_status(&tl.status)));
                            ui.label(egui::RichText::new(format!(
                                "{} — {} | Gép: {} | Lejárat: {} | {}/{}",
                                tl.tool_code,
                                tl.name,
                                tl.workstation_code.as_deref().unwrap_or("-"),
                                tl.calibration_due.as_deref().unwrap_or("-"),
                                tl.current_cycles,
                                tl.max_cycles
                            )).size(11.5));
                        });
                    }
                });
            });
        }

        // === 8. BACKUP, ERP WATCH FOLDER & LAN AUTO-UPDATER ===
        AdminSubTab::BackupAndUpdater => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("💾 AUTOMATIKUS BIZTONSÁGI MENTÉS & ERP MAPPAFIGYELŐ").strong().color(p.accent));
                    ui.add_space(6.0);
                    if ui.button("💾 Biztonsági mentés készítése MOST").clicked() {
                        match api.post::<_, BackupInfoDto>("/api/v1/admin/backups/run", &json!({})) {
                            Ok(b) => {
                                let _ = state.refresh(api);
                                action = AdminAction::Toast(format!("Biztonsági mentés elkészült: {} ({} bájt)", b.file_name, b.size_bytes), false);
                            }
                            Err(e) => action = AdminAction::Toast(e, true),
                        }
                    }
                    ui.add_space(4.0);
                    for b in &state.backups {
                        ui.label(egui::RichText::new(format!("• {} ({} KB) — {}", b.file_name, b.size_bytes / 1024, b.created_at)).monospace().size(11.0));
                    }

                    ui.separator();
                    ui.label(egui::RichText::new("🔄 QAD / ERP AUTOMATIKUS MAPPAFIGYELŐ").strong().color(p.accent));
                    ui.checkbox(&mut state.erp_watch_toggle, "Automatikus ERP mappafigyelés engedélyezve");
                    ui.horizontal(|ui| {
                        ui.label("Bejövő CSV mappa:");
                        ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut state.erp_inbox_input));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Kimenő CSV mappa:");
                        ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut state.erp_outbox_input));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("💾 ERP figyelő mentése").clicked() {
                            match api.put::<_, ErpSyncStatusDto>(
                                "/api/v1/admin/erp-sync",
                                &json!({
                                    "watch_enabled": state.erp_watch_toggle,
                                    "inbox_dir": state.erp_inbox_input,
                                    "outbox_dir": state.erp_outbox_input,
                                }),
                            ) {
                                Ok(es) => {
                                    state.erp_sync = Some(es);
                                    action = AdminAction::Toast("ERP mappafigyelő beállítása elmentve!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                        if ui.button("▶ ERP Szinkron MOST").clicked() {
                            match api.post::<_, ErpSyncStatusDto>("/api/v1/admin/erp-sync/run", &json!({})) {
                                Ok(es) => {
                                    let note = es.last_sync_note.clone().unwrap_or_default();
                                    state.erp_sync = Some(es);
                                    action = AdminAction::Toast(format!("ERP szinkron kész: {note}"), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });
                    if let Some(es) = &state.erp_sync {
                        ui.label(egui::RichText::new(format!("Függő bejövő: {:?} | Kimenő fájlok: {} | Utolsó: {}", es.pending_inbox_files, es.outbox_files_count, es.last_sync_note.as_deref().unwrap_or("-"))).size(11.0).color(p.text_secondary));
                    }
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("🚀 HELYI HÁLÓZATI (LAN) KLIENS FRISSÍTŐ").strong().color(p.accent));
                    ui.add_space(6.0);
                    if let Some(m) = &state.update_manifest {
                        ui.label(egui::RichText::new(format!(
                            "Publikált kliens: {} | Verzió: {} | Méret: {} KB",
                            if m.available { "ELÉRHETŐ" } else { "Nincs" },
                            m.version,
                            m.size_bytes / 1024
                        )).strong());
                        if !m.sha256.is_empty() {
                            ui.label(egui::RichText::new(format!("SHA-256: {}", m.sha256)).monospace().size(10.5).color(p.text_secondary));
                        }
                        ui.label(egui::RichText::new(&m.release_notes).size(11.5));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Verzió:");
                        ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(&mut state.pub_version));
                        ui.label("Megj.:");
                        ui.add_sized([170.0, 22.0], egui::TextEdit::singleline(&mut state.pub_notes));
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("📂 Új nexus-client.exe publikálása...").clicked() {
                            if let Some(path) = rfd::FileDialog::new().add_filter("EXE", &["exe"]).pick_file() {
                                match api.post::<_, ClientUpdateManifestDto>(
                                    "/api/v1/admin/updates/publish",
                                    &json!({
                                        "exe_path": path.to_string_lossy().to_string(),
                                        "version": state.pub_version,
                                        "release_notes": state.pub_notes,
                                    }),
                                ) {
                                    Ok(m) => {
                                        state.update_manifest = Some(m);
                                        action = AdminAction::Toast("Kliens frissítés publikálva a LAN szerverre!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                        }
                        if ui.button("🚀 Szerver melletti release kliens publikálása").clicked() {
                            match api.post::<_, ClientUpdateManifestDto>(
                                "/api/v1/admin/updates/publish",
                                &json!({
                                    "version": state.pub_version,
                                    "release_notes": state.pub_notes,
                                }),
                            ) {
                                Ok(m) => {
                                    state.update_manifest = Some(m);
                                    action = AdminAction::Toast("Release kliens publikálva minden LAN klienshez!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                        if ui.button(egui::RichText::new("↺ Visszaállás az előző kliensverzióra").color(p.amber)).clicked() {
                            match api.post::<_, ClientUpdateManifestDto>("/api/v1/admin/updates/rollback", &json!({})) {
                                Ok(m) => {
                                    state.update_manifest = Some(m);
                                    action = AdminAction::Toast("Visszaállítva az előző kliensverzióra!".into(), false);
                                }
                                Err(e) => action = AdminAction::Toast(e, true),
                            }
                        }
                    });
                });
            });
        }

        // === 9. SZÍNSÉMA & MEGJELENÉS STÚDIÓ ===
        AdminSubTab::ThemesAndUi => {
            card_frame(p).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("SZÍNSÉMA & MEGJELENÉS STÚDIÓ (45 választható téma)").strong().size(14.5).color(p.accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let def_name = find_theme_preset(&state.server_default_theme).name;
                        pill_badge(ui, &format!("Szerver alapértelmezett: {def_name}"), p.green, p);
                        if ui.button("Visszaállítás szerver alapértelmezettre").clicked() {
                            action = AdminAction::PreviewTheme(state.server_default_theme.clone());
                        }
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Bármely téma azonnal kipróbálható helyben; Adminként az 'Alapértelmezettként ment' gombbal minden bejelentkező kliens számára rögzíthető.")
                        .size(12.0)
                        .color(p.text_secondary),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized([220.0, 26.0], egui::TextEdit::singleline(&mut state.theme_search).hint_text("Séma keresése (pl. tokyo, linear)..."));
                    for (cat_key, cat_lbl) in [
                        ("ALL", "Mind (45)"),
                        ("Sötét stílusok", "Sötét stílusok (14)"),
                        ("Világos & Retro", "Világos & Retro (12)"),
                        ("Fejlesztői témák", "Fejlesztői témák (8)"),
                        ("Weboldal paletták", "Weboldal paletták (11)"),
                    ] {
                        ui.selectable_value(&mut state.theme_category, cat_key.to_string(), cat_lbl);
                    }
                });
            });
            ui.add_space(8.0);

            let q = state.theme_search.trim().to_lowercase();
            let filtered: Vec<_> = UI_THEME_CATALOG
                .iter()
                .filter(|t| {
                    (state.theme_category == "ALL" || t.category == state.theme_category)
                        && (q.is_empty()
                            || t.name.to_lowercase().contains(&q)
                            || t.key.to_lowercase().contains(&q)
                            || t.philosophy.to_lowercase().contains(&q))
                })
                .collect();

            let chunks = filtered.chunks(3);
            for row in chunks {
                ui.columns(3, |cols| {
                    for (idx, preset) in row.iter().enumerate() {
                        let is_active = state.active_theme_key == preset.key;
                        let is_default = state.server_default_theme == preset.key;
                        let frame = if is_active {
                            egui::Frame::none()
                                .fill(p.bg_surface)
                                .stroke(egui::Stroke::new(2.0_f32, p.accent))
                                .rounding(egui::Rounding::same(p.rounding))
                                .inner_margin(14.0)
                        } else {
                            card_frame(p)
                        };
                        frame.show(&mut cols[idx], |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(preset.name).strong().size(13.0).color(if is_active { p.accent } else { p.text_primary }));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if is_default {
                                        pill_badge(ui, "ALAP", p.green, p);
                                    } else if is_active {
                                        pill_badge(ui, "AKTÍV", p.accent, p);
                                    }
                                });
                            });
                            ui.label(egui::RichText::new(format!("{} · {}", preset.category, preset.key)).monospace().size(10.5).color(p.text_secondary));
                            ui.add_space(4.0);
                            // Élő színminta sáv (4 swatch + kártya előnézet)
                            let (swatch_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(160.0), 26.0), egui::Sense::hover());
                            let ptr = ui.painter_at(swatch_rect);
                            let bg_c = egui::Color32::from_rgb(preset.bg_app[0], preset.bg_app[1], preset.bg_app[2]);
                            let sf_c = egui::Color32::from_rgb(preset.bg_surface[0], preset.bg_surface[1], preset.bg_surface[2]);
                            let ac_c = egui::Color32::from_rgb(preset.accent[0], preset.accent[1], preset.accent[2]);
                            let sc_c = egui::Color32::from_rgb(preset.secondary_accent[0], preset.secondary_accent[1], preset.secondary_accent[2]);
                            let tx_c = egui::Color32::from_rgb(preset.text_primary[0], preset.text_primary[1], preset.text_primary[2]);
                            ptr.rect_filled(swatch_rect, 6.0, bg_c);
                            let w_unit = swatch_rect.width() / 5.0;
                            for (si, col) in [bg_c, sf_c, ac_c, sc_c, tx_c].iter().enumerate() {
                                let sub = egui::Rect::from_min_size(
                                    egui::pos2(swatch_rect.left() + si as f32 * w_unit + 4.0, swatch_rect.top() + 4.0),
                                    egui::vec2((w_unit - 8.0).max(8.0), 18.0),
                                );
                                ptr.rect_filled(sub, 4.0, *col);
                            }
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(preset.philosophy).size(11.0).color(p.text_secondary));
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button("Kipróbál (Előnézet)").clicked() {
                                    action = AdminAction::PreviewTheme(preset.key.to_string());
                                }
                                if can_full_admin && !is_default {
                                    if ui.button(egui::RichText::new("Alapértelmezettként ment").color(p.green)).clicked() {
                                        action = AdminAction::SaveDefaultTheme(preset.key.to_string());
                                    }
                                }
                            });
                        });
                    }
                });
                ui.add_space(6.0);
            }
        }

        // === 10. AI ASSZISZTENS & DEV-AI KONZOL ===
        AdminSubTab::AiConsole => {
            action = render_ai_console_section(ui, state, api, can_full_admin, p);
        }
            });
        });

    if let Some(card) = state.qr_modal_card.clone() {
        let mut open = true;
        egui::Window::new(format!("📱 QR Belépőkártya — {} ({})", card.operator_code, card.full_name))
            .open(&mut open)
            .default_width(380.0)
            .show(ui.ctx(), |ui| {
                ui.label(egui::RichText::new(format!("{} — {}", card.operator_code, card.full_name)).strong().size(14.5));
                ui.label(egui::RichText::new(format!("Szerepkör: {}", card.role_code)).size(11.5).color(p.text_secondary));
                ui.add_space(6.0);

                match nexus_core::qr::encode_qr(&card.qr_payload) {
                    Ok(mat) => {
                        let quiet = 3usize;
                        let total = mat.size + quiet * 2;
                        let mod_px = 7.0f32;
                        let side = total as f32 * mod_px;
                        ui.vertical_centered(|ui| {
                            let (qr_rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                            let painter = ui.painter_at(qr_rect);
                            painter.rect_filled(qr_rect, 4.0, egui::Color32::WHITE);
                            for r in 0..mat.size {
                                for c in 0..mat.size {
                                    if mat.get(r, c) {
                                        let min = egui::pos2(
                                            qr_rect.left() + (c + quiet) as f32 * mod_px,
                                            qr_rect.top() + (r + quiet) as f32 * mod_px,
                                        );
                                        let sq = egui::Rect::from_min_size(min, egui::vec2(mod_px, mod_px));
                                        painter.rect_filled(sq, 0.0, egui::Color32::BLACK);
                                    }
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("QR Kód:");
                            let mut payload_ro = card.qr_payload.clone();
                            ui.add_sized([235.0, 22.0], egui::TextEdit::singleline(&mut payload_ro));
                            if ui.small_button("📋").clicked() {
                                ui.output_mut(|o| o.copied_text = card.qr_payload.clone());
                                action = AdminAction::Toast("QR payload vágólapra másolva!".into(), false);
                            }
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.label(
                            egui::RichText::new("🖨 AZONNALI NYOMTATÁS HÁLÓZATI NYOMTATÓRA (Elveszett / otthon hagyott kártya pótlása):")
                                .strong()
                                .size(11.5)
                                .color(p.accent),
                        );
                        if state.printers.is_empty() {
                            ui.colored_label(p.amber, "Még nincs felvett hálózati nyomtató (Admin -> Üzemek & Gépcsoportok).");
                        } else {
                            let cur_p_lbl = state
                                .printers
                                .iter()
                                .find(|pr| pr.id == state.qr_printer_id)
                                .map(|pr| format!("{} ({}:{}) [{}]", pr.name, pr.ip_address, pr.port, if pr.online { "Online" } else { "Offline" }))
                                .unwrap_or_else(|| "Válassz nyomtatót...".into());
                            ui.horizontal_wrapped(|ui| {
                                egui::ComboBox::from_id_salt("qr_print_pr_combo")
                                    .width(230.0)
                                    .selected_text(cur_p_lbl)
                                    .show_ui(ui, |ui| {
                                        for pr in &state.printers {
                                            ui.selectable_value(
                                                &mut state.qr_printer_id,
                                                pr.id,
                                                format!("{} ({}:{}) [{}]", pr.name, pr.ip_address, pr.port, if pr.online { "Online" } else { "Offline" }),
                                            );
                                        }
                                    });
                                ui.add(egui::DragValue::new(&mut state.qr_print_copies).range(1..=10).prefix("Példány: "));
                                if ui.button(egui::RichText::new("🖨 QR kártya azonnali nyomtatása").strong().color(p.green)).clicked() {
                                    let req = PrintOperatorQrRequest {
                                        printer_id: state.qr_printer_id,
                                        copies: state.qr_print_copies.max(1),
                                    };
                                    match api.post::<_, serde_json::Value>(
                                        &format!("/api/v1/admin/operators/{}/print-qr", urlencoding::encode(&card.operator_code)),
                                        &req,
                                    ) {
                                        Ok(val) => {
                                            let sent = val.get("sent").and_then(|v| v.as_bool()).unwrap_or(false);
                                            let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or("Kész").to_string();
                                            action = AdminAction::Toast(msg, !sent);
                                        }
                                        Err(e) => action = AdminAction::Toast(e, true),
                                    }
                                }
                            });
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("💾 Kártya mentése (PNG)").clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name(format!("qr_belepo_{}.png", card.operator_code))
                                    .save_file()
                                {
                                    let scale = 10u32;
                                    let img_side = (total as u32) * scale;
                                    let mut img = image::RgbImage::from_pixel(img_side, img_side, image::Rgb([255, 255, 255]));
                                    for r in 0..mat.size {
                                        for c in 0..mat.size {
                                            if mat.get(r, c) {
                                                let x0 = ((c + quiet) as u32) * scale;
                                                let y0 = ((r + quiet) as u32) * scale;
                                                for dy in 0..scale {
                                                    for dx in 0..scale {
                                                        img.put_pixel(x0 + dx, y0 + dy, image::Rgb([0, 0, 0]));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    match img.save(&path) {
                                        Ok(_) => action = AdminAction::Toast(format!("QR kártya elmentve: {}", path.display()), false),
                                        Err(e) => action = AdminAction::Toast(format!("PNG mentési hiba: {e}"), true),
                                    }
                                }
                            }
                            if ui.button("🖨 ZPL másolása").clicked() {
                                ui.output_mut(|o| o.copied_text = card.zpl_label.clone());
                                action = AdminAction::Toast("Zebra ZPL QR címke kódja vágólapra másolva!".into(), false);
                            }
                            if can_edit_users_roles && ui.button("🔄 Új QR token (Régi tiltása)").clicked() {
                                match api.post::<_, OperatorQrCardDto>(
                                    &format!("/api/v1/admin/operators/{}/qr-token", urlencoding::encode(&card.operator_code)),
                                    &json!({}),
                                ) {
                                    Ok(new_card) => {
                                        state.qr_modal_card = Some(new_card);
                                        action = AdminAction::Toast("Új QR belépőkód generálva (a régi tiltva)!".into(), false);
                                    }
                                    Err(e) => action = AdminAction::Toast(e, true),
                                }
                            }
                        });
                    }
                    Err(e) => {
                        ui.colored_label(p.red, e);
                    }
                }
            });
        if !open {
            state.qr_modal_card = None;
        }
    }

    action
}

pub fn render_ai_console_section(
    ui: &mut egui::Ui,
    state: &mut AdminViewState,
    api: &ApiClient,
    can_full_admin: bool,
    p: &ThemePalette,
) -> AdminAction {
    let mut action = AdminAction::None;

    if can_full_admin {
        card_frame(p).show(ui, |ui| {
            ui.label(egui::RichText::new("⚙ AI MOTOR BEÁLLÍTÁSOK (LOKÁLIS GGUF & OPCIONÁLIS OPENROUTER)").strong().size(13.0).color(p.accent));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut state.ai_config.enabled, "AI Asszisztens bekapcsolva");
                ui.checkbox(&mut state.ai_config.allow_shift_lead, "Műszakvezetők is kérdezhetnek (saját üzemükről)");
                ui.checkbox(&mut state.ai_config.allow_dev_code_mode, "Dev-AI Kódmódosító mód ('B')");
            });
            ui.horizontal(|ui| {
                ui.label("AI Szolgáltató:");
                egui::ComboBox::from_id_salt("ai_prov_combo")
                    .selected_text(hu_ai_provider(&state.ai_config.provider))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.ai_config.provider, "LOCAL_GGUF".into(), "Helyi offline modell (GGUF)");
                        ui.selectable_value(&mut state.ai_config.provider, "OPENROUTER".into(), "OpenRouter felhő API (kulccsal)");
                    });
            });

            if state.ai_config.provider == "LOCAL_GGUF" {
                ui.horizontal(|ui| {
                    ui.label("GGUF modell fájl:");
                    ui.add_sized([300.0, 22.0], egui::TextEdit::singleline(&mut state.ai_config.gguf_path).hint_text("pl. C:\\Models\\qwen2.5-coder-7b.gguf"));
                    if ui.button("📂 .gguf betallózása").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("GGUF LLM", &["gguf"]).pick_file() {
                            state.ai_config.gguf_path = path.to_string_lossy().to_string();
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Helyi llama-server URL:");
                    ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut state.ai_config.local_url));
                    ui.label("llama-cli.exe:");
                    ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut state.ai_config.llama_cli_path));
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label("OpenRouter API kulcs:");
                    ui.add_sized(
                        [220.0, 22.0],
                        egui::TextEdit::singleline(&mut state.ai_config.openrouter_api_key)
                            .password(!state.ai_show_or_key)
                            .hint_text("sk-or-v1-..."),
                    );
                    if ui.small_button(if state.ai_show_or_key { "🙈" } else { "👁" }).clicked() {
                        state.ai_show_or_key = !state.ai_show_or_key;
                    }
                    ui.label("Modell:");
                    ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut state.ai_config.openrouter_model));
                });
            }

            ui.horizontal(|ui| {
                ui.label("Forráskód mappa (Dev-AI buildhez):");
                ui.add_sized([260.0, 22.0], egui::TextEdit::singleline(&mut state.ai_config.source_workspace_dir));
                if ui.button("💾 AI Beállítások mentése").clicked() {
                    match api.put::<_, serde_json::Value>("/api/v1/ai/config", &state.ai_config) {
                        Ok(_) => action = AdminAction::Toast("AI beállítások elmentve!".into(), false),
                        Err(e) => action = AdminAction::Toast(e, true),
                    }
                }
            });
        });
        ui.add_space(6.0);
    }

    ui.columns(2, |cols| {
        card_frame(p).show(&mut cols[0], |ui| {
            ui.label(egui::RichText::new("💬 AI ÜZEMI KONZOL (Mindent lát a szerveren)").strong().size(13.0).color(p.accent));
            ui.add_space(4.0);
            if can_full_admin && state.ai_config.allow_dev_code_mode {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.ai_dev_mode, "🛠 Dev-AI mód (kódmódosítási javaslat)");
                    if state.ai_dev_mode {
                        ui.add_sized([230.0, 22.0], egui::TextEdit::singleline(&mut state.ai_target_file).hint_text("Célfájl (relatív út)"));
                    }
                });
            } else {
                state.ai_dev_mode = false;
            }
            ui.add_sized([ui.available_width(), 64.0], egui::TextEdit::multiline(&mut state.ai_prompt_input).hint_text("Kérdezz a mai termelésről, állásidőkről, selejtekről vagy kérj javaslatot..."));
            ui.add_space(4.0);
            if ui.button("▶ Kérdés küldése az AI-nak").clicked() && !state.ai_prompt_input.trim().is_empty() {
                let req = AiChatRequest {
                    prompt: state.ai_prompt_input.trim().to_string(),
                    mode: if state.ai_dev_mode { "DEV_PATCH".into() } else { "ASK".into() },
                    target_file: if state.ai_dev_mode && !state.ai_target_file.trim().is_empty() {
                        Some(state.ai_target_file.trim().to_string())
                    } else {
                        None
                    },
                };
                match api.post_long::<_, AiChatResponse>("/api/v1/ai/chat", &req, 65) {
                    Ok(resp) => {
                        state.ai_prompt_input.clear();
                        let _ = state.refresh(api);
                        action = AdminAction::Toast(format!("AI válasz érkezett ({}).", resp.provider_used), false);
                    }
                    Err(e) => action = AdminAction::Toast(e, true),
                }
            }
            ui.separator();
            egui::ScrollArea::vertical().id_salt("ai_hist_scroll").max_height(280.0).show(ui, |ui| {
                for item in &state.ai_chat_history {
                    let actor = item.get("actor_code").and_then(|v| v.as_str()).unwrap_or("-");
                    let prov = item.get("provider").and_then(|v| v.as_str()).unwrap_or("-");
                    let pr = item.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
                    let re = item.get("response").and_then(|v| v.as_str()).unwrap_or("");
                    subtle_frame(p).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            pill_badge(ui, actor, p.accent, p);
                            pill_badge(ui, hu_ai_provider(prov), p.secondary_accent, p);
                        });
                        ui.add_space(3.0);
                        ui.label(egui::RichText::new(pr).strong().size(12.0).color(p.text_primary));
                        ui.add_space(2.0);
                        ui.label(egui::RichText::new(re).size(11.5).color(p.text_secondary));
                    });
                    ui.add_space(5.0);
                }
            });
        });

        card_frame(p).show(&mut cols[1], |ui| {
            ui.label(egui::RichText::new("🛠 FEJLESZTŐI AI JAVASLATOK & TESZT-KAPU (ADMIN JÓVÁHAGYÁS)").strong().size(12.5).color(p.accent));
            ui.separator();
            if !can_full_admin {
                ui.label("A Dev-AI kliens-fordítás és frissítés kiküldése kizárólag Rendszer Admin jogosultsággal érhető el.");
            } else if state.ai_proposals.is_empty() {
                ui.label("Még nincs fejlesztői AI javaslat. Kapcsold be bal oldalon a Dev-AI módot egy kéréshez.");
            } else {
                egui::ScrollArea::vertical().id_salt("ai_prop_scroll").max_height(350.0).show(ui, |ui| {
                    for prop in state.ai_proposals.clone() {
                        card_frame(p).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new(format!("#{} [{}]", prop.id, hu_proposal_status(&prop.status))).strong().monospace().color(p.accent));
                                ui.label(&prop.request_text);
                            });
                            ui.label(egui::RichText::new(prop.patch_preview.chars().take(300).collect::<String>()).monospace().size(10.5));
                            ui.horizontal(|ui| {
                                if ui.button("🧪 Teszt & Kliens Fordítás").clicked() {
                                    match api.post_long::<_, AiPatchProposalDto>(
                                        &format!("/api/v1/ai/proposals/{}/build", prop.id),
                                        &json!({}),
                                        180,
                                    ) {
                                        Ok(res) => {
                                            let _ = state.refresh(api);
                                            action = AdminAction::Toast(format!("Javaslat #{} állapot: {}", res.id, hu_proposal_status(&res.status)), res.status != "READY_TO_DEPLOY");
                                        }
                                        Err(e) => action = AdminAction::Toast(e, true),
                                    }
                                }
                                if ui.button(egui::RichText::new("🚀 Jóváhagy & Kiküld LAN klienseknek").color(p.green)).clicked() {
                                    match api.post::<_, ClientUpdateManifestDto>(
                                        &format!("/api/v1/ai/proposals/{}/deploy", prop.id),
                                        &json!({}),
                                    ) {
                                        Ok(m) => {
                                            state.update_manifest = Some(m);
                                            let _ = state.refresh(api);
                                            action = AdminAction::Toast("Jóváhagyott kliens verzió kiküldve a LAN szerverre!".into(), false);
                                        }
                                        Err(e) => action = AdminAction::Toast(e, true),
                                    }
                                }
                            });
                            if let Some(bo) = &prop.build_output {
                                ui.label(egui::RichText::new(bo.chars().take(240).collect::<String>()).monospace().size(10.0).color(p.text_secondary));
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
            }
        });
    });

    action
}
