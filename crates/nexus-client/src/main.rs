mod api_client;
mod floor_map;
mod offline_queue;
mod table_helper;
mod theme;
mod tutorial;
mod views;

use crate::api_client::ApiClient;
use crate::offline_queue::{OfflineCache, OfflineQueue};
use crate::theme::{
    apply_theme_key, attach_tooltip, card_frame, contrast_text_on, format_duration,
    hu_ticket_priority, hu_ticket_status, pill_badge, ThemePalette,
};
use crate::tutorial::{help_categories, offline_help_articles, tour_steps_for_role};
use crate::views::admin_view::{
    render_admin_view, render_ai_console_section, AdminAction, AdminViewState,
};
use crate::views::dashboard_view::{render_dashboard_view, DashboardAction, DashboardViewState};
use crate::views::meo_view::{render_meo_view, MeoAction, MeoSubTab, MeoViewState};
use crate::views::operations_view::{render_operations_view, OperationsViewState, OpsAction, OpsSubTab};
use crate::views::operator_view::{render_operator_view, OperatorAction, OperatorViewState};
use chrono::{Local, Utc};
use nexus_core::models::*;
use nexus_core::permissions::{
    PERM_ADMIN_FULL_SYSTEM, PERM_ADMIN_USERS_ROLES, PERM_ERP_MANAGE_WORKORDERS,
    PERM_INV_NEGATIVE_STOCK, PERM_MAP_EDIT, PERM_MAP_VIEW, PERM_MEO_INSPECT, PERM_MEO_QUARANTINE,
    PERM_OLM_FORCE_CHECKOUT, PERM_STATS_VIEW_PLANT, PERM_TAKT_APPROVE, PERM_TICKET_MANAGE,
    PERM_USERS_VIEW,
};
use nexus_core::themes::{find_theme_preset, normalize_theme_key, DEFAULT_UI_THEME_KEY, UI_THEME_CATALOG};
use serde_json::json;
use std::sync::mpsc::{Receiver, Sender};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../icon.png");

fn compute_self_exe_sha256() -> String {
    use sha2::Digest;
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(bytes) = std::fs::read(exe) {
            let mut hasher = sha2::Sha256::new();
            hasher.update(&bytes);
            return hex::encode(hasher.finalize());
        }
    }
    String::new()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Operator,
    Dashboard,
    Meo,
    Operations,
    Admin,
    Ai,
}

struct ToastMsg {
    text: String,
    is_error: bool,
    created_at: std::time::Instant,
}

struct NexusClientApp {
    api: ApiClient,
    theme_key: String,
    server_default_theme: String,
    compact_mode: bool,
    theme_picker_open: bool,
    theme_picker_search: String,
    tip_mode: bool,
    server_online: bool,

    // Login state
    server_url_input: String,
    workstation_input: String,
    username_input: String,
    password_input: String,
    qr_scanner_input: String,
    auto_olm_clock_in: bool,
    public_workstations: Vec<WorkstationDto>,
    login_error: Option<String>,

    // Authenticated Session
    session: Option<LoginResponse>,
    ws_rx: Option<Receiver<WsEvent>>,
    hb_stop_tx: Option<Sender<()>>,
    ws_connected: bool,
    active_tab: ActiveTab,

    offline_queue: OfflineQueue,
    offline_cache: OfflineCache,
    is_offline_session: bool,
    offline_credentials: Option<(String, String)>,
    terminal_display_name: Option<String>,
    session_kicked_notice: Option<String>,
    last_sync_attempt: std::time::Instant,
    ai_config: nexus_core::models::AiConfigDto,
    update_manifest: Option<nexus_core::models::ClientUpdateManifestDto>,
    current_exe_sha256: String,
    // Sub-views
    operator_state: OperatorViewState,
    dashboard_state: DashboardViewState,
    meo_state: MeoViewState,
    ops_state: OperationsViewState,
    admin_state: AdminViewState,

    // Tutorial & Help Overlay
    tour_active: bool,
    tour_step_idx: usize,
    help_modal_open: bool,
    help_search: String,
    help_category: String,

    // MEO Behívás / Ellenőrzési kérés élő figyelés & globális küldő ablak
    open_meo_calls: Vec<MeoCallDto>,
    meo_call_modal_open: bool,
    meo_call_scope: String,
    meo_call_gyr_id: String,
    meo_call_op_id: Option<i64>,
    meo_call_priority: String,
    meo_call_reason: String,
    meo_call_ws: String,
    meo_call_ops_cache: Vec<OperationQueueDto>,

    // OLM Blocked Modal
    olm_blocked_jobs: Option<Vec<i64>>,

    toast: Option<ToastMsg>,
    last_refresh: std::time::Instant,
    app_icon_tex: Option<egui::TextureHandle>,
}

impl NexusClientApp {
    fn new(server_url: String, default_ws: String, instance_name: String) -> Self {
        let mut api = ApiClient::new(server_url.clone(), instance_name.clone());
        let _ = &mut api;
        let server_online = api.check_health();
        let mut offline_cache = OfflineCache::load();
        let mut public_workstations: Vec<WorkstationDto> = if server_online {
            api.get("/api/v1/workstations/public").unwrap_or_default()
        } else {
            offline_cache.workstations.clone()
        };
        if server_online && !public_workstations.is_empty() {
            offline_cache.workstations = public_workstations.clone();
            offline_cache.save();
        } else if public_workstations.is_empty() {
            public_workstations = offline_cache.workstations.clone();
        }
        let mut resolved_ws = if !public_workstations.is_empty()
            && !public_workstations.iter().any(|w| w.code == default_ws)
        {
            public_workstations[0].code.clone()
        } else {
            default_ws
        };
        let mut terminal_display_name = std::fs::read_to_string("mes_terminal_name.txt")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| offline_cache.terminal_name.clone());

        if server_online {
            let me_url = format!(
                "/api/v1/terminals/me?client_id={}&workstation={}&device_info={}",
                urlencoding::encode(&api.client_instance_id),
                urlencoding::encode(&resolved_ws),
                urlencoding::encode(&format!("Windows Desktop ({})", api.client_instance_id)),
            );
            if let Ok(ident) = api.get::<TerminalIdentityDto>(&me_url) {
                if let Some(cn) = ident.custom_name.filter(|s| !s.trim().is_empty()) {
                    let _ = std::fs::write("mes_terminal_name.txt", &cn);
                    terminal_display_name = Some(cn.clone());
                    offline_cache.terminal_name = Some(cn);
                    offline_cache.save();
                }
                if let Some(aws) = ident.workstation_code.filter(|s| !s.trim().is_empty()) {
                    if public_workstations.iter().any(|w| w.code == aws) {
                        resolved_ws = aws;
                    }
                }
            }
        }
        let server_default_theme = if server_online {
            api.get::<UiThemeConfigDto>("/api/v1/ui-theme/default")
                .map(|c| normalize_theme_key(&c.default_theme_key).to_string())
                .unwrap_or_else(|_| DEFAULT_UI_THEME_KEY.to_string())
        } else {
            DEFAULT_UI_THEME_KEY.to_string()
        };
        let local_theme_override = std::fs::read_to_string("mes_ui_theme.txt")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let theme_key = local_theme_override
            .as_deref()
            .map(|k| normalize_theme_key(k).to_string())
            .unwrap_or_else(|| server_default_theme.clone());

        let mut admin_state = AdminViewState::default();
        admin_state.active_theme_key = theme_key.clone();
        admin_state.server_default_theme = server_default_theme.clone();

        Self {
            api,
            theme_key,
            server_default_theme,
            compact_mode: false,
            theme_picker_open: false,
            theme_picker_search: String::new(),
            tip_mode: false,
            server_online,
            server_url_input: server_url,
            workstation_input: resolved_ws,
            username_input: "kg-78".into(),
            password_input: "1234".into(),
            qr_scanner_input: String::new(),
            auto_olm_clock_in: true,
            public_workstations,
            login_error: None,
            session: None,
            ws_rx: None,
            hb_stop_tx: None,
            ws_connected: false,
            active_tab: ActiveTab::Operator,
            operator_state: OperatorViewState::default(),
            dashboard_state: DashboardViewState::default(),
            meo_state: MeoViewState::default(),
            ops_state: OperationsViewState::default(),
            admin_state,
            tour_active: false,
            tour_step_idx: 0,
            help_modal_open: false,
            help_search: String::new(),
            help_category: "Összes".into(),
            open_meo_calls: Vec::new(),
            meo_call_modal_open: false,
            meo_call_scope: "OPERATION".into(),
            meo_call_gyr_id: String::new(),
            meo_call_op_id: None,
            meo_call_priority: "NORMAL".into(),
            meo_call_reason: String::new(),
            meo_call_ws: String::new(),
            meo_call_ops_cache: Vec::new(),
            offline_queue: OfflineQueue::load(),
            offline_cache,
            is_offline_session: false,
            offline_credentials: None,
            terminal_display_name,
            session_kicked_notice: None,
            last_sync_attempt: std::time::Instant::now(),
            ai_config: nexus_core::models::AiConfigDto {
                enabled: false,
                provider: "LOCAL_GGUF".into(),
                gguf_path: String::new(),
                llama_cli_path: String::new(),
                local_url: "http://127.0.0.1:8080/v1/chat/completions".into(),
                openrouter_api_key: String::new(),
                openrouter_model: "openai/gpt-4o-mini".into(),
                allow_shift_lead: true,
                allow_dev_code_mode: true,
                source_workspace_dir: String::new(),
            },
            update_manifest: None,
            current_exe_sha256: compute_self_exe_sha256(),
            olm_blocked_jobs: None,
            toast: None,
            last_refresh: std::time::Instant::now(),
            app_icon_tex: None,
        }
    }

    fn ensure_app_icon_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        if self.app_icon_tex.is_none() {
            if let Ok(img) = image::load_from_memory(APP_ICON_PNG) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.app_icon_tex = Some(ctx.load_texture(
                    "mes_app_icon",
                    color_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        self.app_icon_tex.clone()
    }

    fn show_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(ToastMsg {
            text: msg.into(),
            is_error,
            created_at: std::time::Instant::now(),
        });
    }

    fn terminal_label(&self) -> String {
        self.terminal_display_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.api.client_instance_id.clone())
    }

    fn update_window_title(&self, ctx: &egui::Context) {
        let title = format!(
            "MES — {} ({}) | Készítette: Titusz&AG",
            self.terminal_label(),
            self.workstation_input
        );
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    fn fetch_terminal_identity(&mut self, ctx: &egui::Context) {
        let me_url = format!(
            "/api/v1/terminals/me?client_id={}&workstation={}&device_info={}",
            urlencoding::encode(&self.api.client_instance_id),
            urlencoding::encode(&self.workstation_input),
            urlencoding::encode(&format!("Windows Desktop ({})", self.api.client_instance_id)),
        );
        if let Ok(ident) = self.api.get::<TerminalIdentityDto>(&me_url) {
            if let Some(cn) = ident.custom_name.filter(|s| !s.trim().is_empty()) {
                let _ = std::fs::write("mes_terminal_name.txt", &cn);
                self.terminal_display_name = Some(cn.clone());
                self.offline_cache.terminal_name = Some(cn);
                self.offline_cache.save();
                self.update_window_title(ctx);
            }
        }
    }

    fn perform_login(&mut self, ctx: &egui::Context) {
        self.api.set_base_url(&self.server_url_input);
        self.server_online = self.api.check_health();
        self.session_kicked_notice = None;
        if !self.server_online {
            if let Some(cached_resp) = self
                .offline_cache
                .verify_offline_login(&self.username_input, &self.password_input)
            {
                self.api.token = None;
                self.ws_rx = None;
                self.hb_stop_tx = None;
                self.ws_connected = false;
                self.is_offline_session = true;
                self.offline_credentials =
                    Some((self.username_input.clone(), self.password_input.clone()));
                self.login_error = None;
                self.active_tab = ActiveTab::Operator;
                self.operator_state.operations = self.offline_cache.operations.clone();
                self.operator_state.active_jobs = self.offline_cache.active_jobs.clone();
                self.operator_state.downtime_reasons = self.offline_cache.downtime_reasons.clone();
                self.operator_state.scrap_reasons = self.offline_cache.scrap_reasons.clone();
                self.operator_state.last_ws = self.workstation_input.clone();
                self.session = Some(cached_resp);
                self.update_window_title(ctx);
                self.show_toast(
                    "OFFLINE MÓD: Belépés helyi gyorsítótárból — amint visszatér a szerver, az adatok szinkronizálódnak.",
                    true,
                );
                return;
            }
            self.login_error = Some(
                "A központi szerver nem érhető el (és ehhez a fiókhoz még nincs mentett offline gyorsítótár)!"
                    .into(),
            );
            return;
        }

        let req = LoginRequest {
            username_or_code: self.username_input.clone(),
            password_or_pin: self.password_input.clone(),
            workstation_code: Some(self.workstation_input.clone()),
            client_instance_id: Some(self.api.client_instance_id.clone()),
            device_info: Some(format!("Windows Desktop ({})", self.api.client_instance_id)),
            auto_olm_clock_in: Some(self.auto_olm_clock_in),
        };

        match self.api.post::<_, LoginResponse>("/api/v1/auth/login", &req) {
            Ok(resp) => {
                self.api.token = Some(resp.token.clone());
                self.is_offline_session = false;
                self.offline_credentials =
                    Some((self.username_input.clone(), self.password_input.clone()));
                self.offline_cache
                    .remember_login(&self.username_input, &self.password_input, &resp);
                if let Some(tn) = resp.terminal_name.clone().filter(|s| !s.trim().is_empty()) {
                    let _ = std::fs::write("mes_terminal_name.txt", &tn);
                    self.terminal_display_name = Some(tn);
                }
                let (rx, stop_tx) = self.api.start_ws_and_heartbeat(
                    resp.operator.id,
                    self.workstation_input.clone(),
                    ctx.clone(),
                );
                self.ws_rx = Some(rx);
                self.hb_stop_tx = Some(stop_tx);
                self.login_error = None;
                self.active_tab = if resp.operator.role_code == "ADMIN" || resp.operator.role_code == "SHIFT_LEAD" {
                    ActiveTab::Dashboard
                } else if resp.operator.role_code == "MEO" {
                    ActiveTab::Meo
                } else {
                    ActiveTab::Operator
                };
                self.session = Some(resp);
                self.update_window_title(ctx);
                let _ = std::fs::write("mes_server_url.txt", self.server_url_input.trim());
                if self.public_workstations.is_empty() {
                    self.public_workstations = self.api.get("/api/v1/workstations/public").unwrap_or_default();
                }
                self.operator_state.dept_scope = "WS".into();
                self.operator_state.last_ws = self.workstation_input.clone();
                self.refresh_ai_config();
                self.check_lan_update();
                if !self.offline_queue.items.is_empty() {
                    let (sent, err) = self.offline_queue.flush(&self.api);
                    if sent > 0 {
                        self.show_toast(
                            format!("{sent} offline várólistás művelet egyeztetve és szinkronizálva."),
                            false,
                        );
                    } else if let Some(e) = err {
                        self.show_toast(format!("Offline szinkron hiba: {e}"), true);
                    }
                }
                self.refresh_active_tab();
            }
            Err(e) => {
                self.login_error = Some(e);
            }
        }
    }

    fn logout_local(&mut self, reason: Option<String>) {
        if let Some(tx) = self.hb_stop_tx.take() {
            let _ = tx.send(());
        }
        self.ws_rx = None;
        self.ws_connected = false;
        self.is_offline_session = false;
        self.offline_credentials = None;
        self.api.token = None;
        self.session = None;
        self.olm_blocked_jobs = None;
        if let Some(r) = reason {
            self.login_error = Some(r);
        }
    }

    fn apply_local_theme(&mut self, key: &str, persist_local: bool) {
        let norm = normalize_theme_key(key).to_string();
        self.theme_key = norm.clone();
        self.admin_state.active_theme_key = norm.clone();
        if persist_local {
            let _ = std::fs::write("mes_ui_theme.txt", &norm);
        }
    }

    fn save_server_default_theme(&mut self, key: &str) {
        let norm = normalize_theme_key(key).to_string();
        match self.api.put::<_, UiThemeConfigDto>(
            "/api/v1/admin/ui-theme",
            &UiThemeConfigDto {
                default_theme_key: norm.clone(),
            },
        ) {
            Ok(res) => {
                self.server_default_theme = res.default_theme_key.clone();
                self.admin_state.server_default_theme = res.default_theme_key.clone();
                self.apply_local_theme(&res.default_theme_key, true);
                self.show_toast(
                    format!(
                        "Alapértelmezett gyári téma mentve: {}",
                        find_theme_preset(&res.default_theme_key).name
                    ),
                    false,
                );
            }
            Err(e) => self.show_toast(e, true),
        }
    }

    fn render_theme_picker_window(&mut self, ctx: &egui::Context, p: &ThemePalette) {
        if !self.theme_picker_open {
            return;
        }
        let mut open = true;
        let is_admin = self.has_perm(PERM_ADMIN_FULL_SYSTEM);
        let mut clicked_preview: Option<String> = None;
        let mut clicked_save_default: Option<String> = None;
        let mut clicked_reset_default = false;

        egui::Window::new("Színséma & Téma Választó (45 választható stílus)")
            .open(&mut open)
            .default_width(520.0)
            .default_height(460.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                    ui.add_sized(
                        [220.0, 24.0],
                        egui::TextEdit::singleline(&mut self.theme_picker_search)
                            .hint_text("Keresés (pl. tokyo, linear, dracula)..."),
                    );
                    if ui.button("Szerver alapértelmezett").clicked() {
                        clicked_reset_default = true;
                    }
                });
                ui.add_space(4.0);
                let q = self.theme_picker_search.trim().to_lowercase();
                egui::ScrollArea::vertical().max_height(370.0).show(ui, |ui| {
                    for preset in UI_THEME_CATALOG.iter().filter(|t| {
                        q.is_empty()
                            || t.name.to_lowercase().contains(&q)
                            || t.key.to_lowercase().contains(&q)
                            || t.category.to_lowercase().contains(&q)
                    }) {
                        let is_act = self.theme_key == preset.key;
                        let is_def = self.server_default_theme == preset.key;
                        card_frame(p).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (sw, _) = ui.allocate_exact_size(egui::vec2(54.0, 18.0), egui::Sense::hover());
                                let ptr = ui.painter_at(sw);
                                let cols = [
                                    egui::Color32::from_rgb(preset.bg_app[0], preset.bg_app[1], preset.bg_app[2]),
                                    egui::Color32::from_rgb(preset.bg_surface[0], preset.bg_surface[1], preset.bg_surface[2]),
                                    egui::Color32::from_rgb(preset.accent[0], preset.accent[1], preset.accent[2]),
                                ];
                                for (i, c) in cols.iter().enumerate() {
                                    ptr.rect_filled(
                                        egui::Rect::from_min_size(
                                            egui::pos2(sw.left() + i as f32 * 18.0, sw.top()),
                                            egui::vec2(16.0, 18.0),
                                        ),
                                        4.0,
                                        *c,
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(preset.name)
                                        .strong()
                                        .color(if is_act { p.accent } else { p.text_primary }),
                                );
                                if is_def {
                                    pill_badge(ui, "ALAP", p.green, p);
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if is_admin && self.session.is_some() && !is_def {
                                        if ui.small_button("Alapértelmezett").clicked() {
                                            clicked_save_default = Some(preset.key.to_string());
                                        }
                                    }
                                    if ui.selectable_label(is_act, if is_act { "Aktív" } else { "Aktivál" }).clicked() {
                                        clicked_preview = Some(preset.key.to_string());
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            });

        if !open {
            self.theme_picker_open = false;
        }
        if clicked_reset_default {
            let _ = std::fs::remove_file("mes_ui_theme.txt");
            let def_k = self.server_default_theme.clone();
            self.apply_local_theme(&def_k, false);
        } else if let Some(k) = clicked_save_default {
            self.save_server_default_theme(&k);
        } else if let Some(k) = clicked_preview {
            self.apply_local_theme(&k, true);
        }
    }

    fn refresh_ai_config(&mut self) {
        if let Ok(cfg) = self.api.get::<nexus_core::models::AiConfigDto>("/api/v1/ai/config") {
            self.ai_config = cfg;
        }
        if let Ok(tc) = self.api.get::<UiThemeConfigDto>("/api/v1/ui-theme/default") {
            let def_k = normalize_theme_key(&tc.default_theme_key).to_string();
            self.server_default_theme = def_k.clone();
            self.admin_state.server_default_theme = def_k;
        }
    }

    fn check_lan_update(&mut self) {
        if let Ok(m) = self
            .api
            .get::<nexus_core::models::ClientUpdateManifestDto>("/api/v1/updates/manifest")
        {
            self.update_manifest = Some(m);
        }
    }

    fn apply_lan_update_and_restart(&mut self) {
        use sha2::Digest;
        let expected_sha = self
            .update_manifest
            .as_ref()
            .map(|m| m.sha256.clone())
            .unwrap_or_default();
        let bytes = match self.api.get_bytes("/api/v1/updates/client.exe") {
            Ok(b) => b,
            Err(e) => {
                self.show_toast(format!("Kliens frissítés letöltési hiba: {e}"), true);
                return;
            }
        };
        if bytes.is_empty() {
            self.show_toast("Üres frissítési csomag érkezett.", true);
            return;
        }
        let mut hasher = sha2::Sha256::new();
        hasher.update(&bytes);
        let actual_sha = hex::encode(hasher.finalize());
        if !expected_sha.is_empty() && !expected_sha.eq_ignore_ascii_case(&actual_sha) {
            self.show_toast(
                "SHA-256 ellenőrzési hiba a letöltött kliensnél (megszakítva).",
                true,
            );
            return;
        }

        let cur_exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                self.show_toast(format!("Aktuális exe útvonal hiba: {e}"), true);
                return;
            }
        };
        let parent = cur_exe.parent().unwrap_or_else(|| std::path::Path::new("."));
        let new_exe = parent.join("nexus-client.new.exe");
        if let Err(e) = std::fs::write(&new_exe, &bytes) {
            self.show_toast(format!("Ideiglenes frissítési fájl írási hiba: {e}"), true);
            return;
        }
        let bat_path = parent.join("apply_update.bat");
        let bat = format!(
            "@echo off\r\ntimeout /t 2 /nobreak >nul\r\nmove /y \"{}\" \"{}\"\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\n",
            new_exe.display(),
            cur_exe.display(),
            cur_exe.display()
        );
        if let Err(e) = std::fs::write(&bat_path, bat) {
            self.show_toast(format!("Frissítő script írási hiba: {e}"), true);
            return;
        }
        if let Err(e) = std::process::Command::new("cmd")
            .args(["/C", &bat_path.to_string_lossy()])
            .spawn()
        {
            self.show_toast(format!("Frissítő indítási hiba: {e}"), true);
            return;
        }
        std::process::exit(0);
    }

    fn refresh_active_tab(&mut self) {
        if self.is_offline_session {
            return;
        }
        if let Ok(calls) = self.api.get::<Vec<MeoCallDto>>("/api/v1/meo/calls?status=ACTIVE") {
            self.open_meo_calls = calls;
        }
        match self.active_tab {
            ActiveTab::Operator => {
                if self.operator_state.refresh_for_ws(&self.api, &self.workstation_input).is_ok() {
                    self.offline_cache.operations = self.operator_state.operations.clone();
                    self.offline_cache.active_jobs = self.operator_state.active_jobs.clone();
                    self.offline_cache.downtime_reasons = self.operator_state.downtime_reasons.clone();
                    self.offline_cache.scrap_reasons = self.operator_state.scrap_reasons.clone();
                    self.offline_cache.updated_at = Utc::now().to_rfc3339();
                    self.offline_cache.save();
                }
            }
            ActiveTab::Dashboard => {
                let _ = self.dashboard_state.refresh(&self.api);
            }
            ActiveTab::Meo => {
                let _ = self.meo_state.refresh(&self.api);
            }
            ActiveTab::Operations => {
                let _ = self.ops_state.refresh(&self.api);
            }
            ActiveTab::Admin | ActiveTab::Ai => {
                self.refresh_ai_config();
                let _ = self.admin_state.refresh(&self.api);
            }
        }
        self.last_refresh = std::time::Instant::now();
    }

    fn try_auto_reconnect_and_sync(&mut self, ctx: &egui::Context) {
        let online = self.api.check_health();
        self.server_online = online;
        if !online {
            return;
        }

        // Ha offline sessionben dolgozott, szerezzünk érvényes tokent automatikusan
        if self.is_offline_session {
            if let Some((u, pw)) = self.offline_credentials.clone() {
                let req = LoginRequest {
                    username_or_code: u,
                    password_or_pin: pw,
                    workstation_code: Some(self.workstation_input.clone()),
                    client_instance_id: Some(self.api.client_instance_id.clone()),
                    device_info: Some(format!("Windows Desktop ({})", self.api.client_instance_id)),
                    auto_olm_clock_in: Some(self.auto_olm_clock_in),
                };
                if let Ok(resp) = self.api.post::<_, LoginResponse>("/api/v1/auth/login", &req) {
                    self.api.token = Some(resp.token.clone());
                    self.is_offline_session = false;
                    let (rx, stop_tx) = self.api.start_ws_and_heartbeat(
                        resp.operator.id,
                        self.workstation_input.clone(),
                        ctx.clone(),
                    );
                    self.ws_rx = Some(rx);
                    self.hb_stop_tx = Some(stop_tx);
                    if let Some(tn) = resp.terminal_name.clone() {
                        let _ = std::fs::write("mes_terminal_name.txt", &tn);
                        self.terminal_display_name = Some(tn);
                    }
                    self.session = Some(resp);
                    self.update_window_title(ctx);
                }
            }
        }

        if !self.offline_queue.items.is_empty() && !self.is_offline_session {
            let (sent, err) = self.offline_queue.flush(&self.api);
            if sent > 0 && err.is_none() {
                self.show_toast(
                    format!("Kapcsolat helyreállt — {sent} offline művelet sikeresen egyeztetve és szinkronizálva!"),
                    false,
                );
                self.refresh_active_tab();
            } else if let Some(e) = err {
                self.show_toast(format!("Offline szinkron részleges ({sent} ok): {e}"), true);
            }
        }
    }

    fn has_perm(&self, perm: &str) -> bool {
        self.session
            .as_ref()
            .map(|s| {
                s.permissions
                    .iter()
                    .any(|p| p == PERM_ADMIN_FULL_SYSTEM || p == perm)
            })
            .unwrap_or(false)
    }

    fn poll_websocket(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(rx) = &self.ws_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }

        let my_op_id = self.session.as_ref().map(|s| s.operator.id);
        for ev in events {
            match ev {
                WsEvent::Connected { .. } => {
                    self.ws_connected = true;
                    self.server_online = true;
                    if !self.offline_queue.items.is_empty() || self.is_offline_session {
                        self.try_auto_reconnect_and_sync(ctx);
                    }
                }
                WsEvent::ConnectionLost { .. } => {
                    self.ws_connected = false;
                }
                WsEvent::TerminalRenamed {
                    client_instance_id,
                    custom_name,
                    workstation_code,
                } => {
                    if client_instance_id == self.api.client_instance_id {
                        let norm = custom_name.filter(|s| !s.trim().is_empty());
                        if self.terminal_display_name != norm {
                            self.terminal_display_name = norm.clone();
                            if let Some(n) = &norm {
                                let _ = std::fs::write("mes_terminal_name.txt", n);
                                self.offline_cache.terminal_name = Some(n.clone());
                                self.offline_cache.save();
                                self.show_toast(format!("Admin elnevezte ezt a terminált: {n}"), false);
                            } else {
                                let _ = std::fs::remove_file("mes_terminal_name.txt");
                            }
                            self.update_window_title(ctx);
                        }
                        if let Some(ws) = workstation_code.filter(|s| !s.trim().is_empty()) {
                            if self.workstation_input != ws && self.session.is_none() {
                                self.workstation_input = ws;
                            }
                        }
                    }
                }
                WsEvent::SessionSuperseded {
                    operator_id,
                    new_client_instance_id,
                    reason,
                    ..
                } => {
                    if my_op_id == Some(operator_id) && new_client_instance_id != self.api.client_instance_id {
                        self.session_kicked_notice = Some(reason.clone());
                        self.logout_local(Some(reason));
                        return;
                    }
                }
                WsEvent::ForceLogout {
                    operator_id,
                    reason,
                } => {
                    if my_op_id == Some(operator_id) {
                        if reason.contains("Másik terminálon") {
                            self.session_kicked_notice = Some(reason.clone());
                        }
                        self.logout_local(Some(format!("Kiléptetve: {reason}")));
                        return;
                    }
                }
                WsEvent::MesUpdated { action, .. } => {
                    if action == "CLIENT_UPDATE_AVAILABLE" {
                        self.check_lan_update();
                        self.show_toast("Új kliens verzió érhető el a helyi hálózaton!", false);
                    } else if let Some(new_def) = action.strip_prefix("UI_THEME_CHANGED:") {
                        let norm = normalize_theme_key(new_def).to_string();
                        self.server_default_theme = norm.clone();
                        self.admin_state.server_default_theme = norm.clone();
                        if !std::path::Path::new("mes_ui_theme.txt").exists() {
                            self.apply_local_theme(&norm, false);
                        }
                        self.show_toast(
                            format!("Admin frissítette az alapértelmezett témát: {}", find_theme_preset(&norm).name),
                            false,
                        );
                    }
                    self.refresh_active_tab();
                }
                WsEvent::OlmClockOut { .. } => {
                    self.refresh_active_tab();
                }
                WsEvent::TaktProposalCreated {
                    key,
                    deviation_pct,
                    ..
                } => {
                    self.show_toast(
                        format!("Új taktidő javaslat: {key} ({deviation_pct:+.1}%)"),
                        false,
                    );
                    self.refresh_active_tab();
                }
                WsEvent::TicketUpdated {
                    ticket_id,
                    priority,
                    status,
                } => {
                    self.show_toast(
                        format!(
                            "Hibabejelentés #{ticket_id} [{}] -> {}",
                            hu_ticket_priority(&priority),
                            hu_ticket_status(&status)
                        ),
                        priority == "PRODUCTION_STOPPED",
                    );
                    self.refresh_active_tab();
                }
                WsEvent::CommentAdded {
                    entity_type,
                    entity_id,
                    is_pinned_warning,
                } => {
                    if is_pinned_warning {
                        self.show_toast(
                            format!("⚠ Új kiemelt megjegyzés ({entity_type} #{entity_id})!"),
                            true,
                        );
                    }
                }
                WsEvent::MeoCallUpdated {
                    action,
                    gyr_number,
                    workstation_code,
                    priority,
                    actor_name,
                    ..
                } => {
                    if let Ok(calls) = self.api.get::<Vec<MeoCallDto>>("/api/v1/meo/calls?status=ACTIVE") {
                        self.open_meo_calls = calls;
                    }
                    let is_meo = self.has_perm(PERM_MEO_INSPECT) || self.has_perm(PERM_MEO_QUARANTINE);
                    match action.as_str() {
                        "CREATED" if is_meo => {
                            self.show_toast(
                                format!("📞 ÚJ MEO KÉRÉS [{priority}]: GYR {gyr_number} @ {workstation_code} — {actor_name}"),
                                priority != "NORMAL",
                            );
                        }
                        "CLAIMED" => {
                            self.show_toast(
                                format!("🔵 MEO ({actor_name}) felvette a kérést: GYR {gyr_number}"),
                                false,
                            );
                        }
                        "COMPLETED" => {
                            self.show_toast(
                                format!("🟢 MEO jegyzőkönyvezte ({actor_name}): GYR {gyr_number}"),
                                false,
                            );
                        }
                        _ => {}
                    }
                    self.refresh_active_tab();
                }
                WsEvent::DailyTasksUpdated { operator_id, .. } => {
                    if my_op_id == Some(operator_id) {
                        self.show_toast("📋 A műszakvezető frissítette a napi feladattervedet!", false);
                    }
                    self.refresh_active_tab();
                }
                WsEvent::StocktakeUpdated { .. } => {
                    self.refresh_active_tab();
                }
                _ => {}
            }
        }
    }
}

fn rail_nav_button(
    ui: &mut egui::Ui,
    active: bool,
    code_badge: &str,
    label: &str,
    p: &ThemePalette,
) -> egui::Response {
    let fill = if active {
        p.accent
    } else {
        p.bg_elevated.gamma_multiply(0.55)
    };
    let active_fg = contrast_text_on(p.accent);
    let sub_col = if active { active_fg } else { p.text_primary };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(94.0, 48.0), egui::Sense::click());
    let hovered = resp.hovered();
    let ptr = ui.painter();
    let bg = if active {
        fill
    } else if hovered {
        p.accent.gamma_multiply(0.18)
    } else {
        egui::Color32::TRANSPARENT
    };
    let stroke = if active {
        egui::Stroke::new(1.0_f32, p.accent)
    } else if hovered {
        egui::Stroke::new(1.0_f32, p.accent.gamma_multiply(0.5))
    } else {
        egui::Stroke::NONE
    };
    ptr.rect(rect, egui::Rounding::same(10.0), bg, stroke);
    if active {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() - 5.0, rect.top() + 9.0),
            egui::vec2(3.0, rect.height() - 18.0),
        );
        ptr.rect_filled(bar, 2.0, p.accent);
    }
    ptr.text(
        egui::pos2(rect.center().x, rect.top() + 16.0),
        egui::Align2::CENTER_CENTER,
        code_badge,
        egui::FontId::monospace(13.0),
        if active { active_fg } else { p.accent },
    );
    ptr.text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        sub_col,
    );
    resp
}

impl eframe::App for NexusClientApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        apply_theme_key(ctx, &self.theme_key, self.compact_mode);
        self.poll_websocket(ctx);

        // Háttér kapcsolatfigyelő, offline szinkronizáció és 5 másodperces valós idejű frissítés
        if self.last_sync_attempt.elapsed().as_secs() >= 5 {
            self.last_sync_attempt = std::time::Instant::now();
            if self.session.is_some() {
                if !self.ws_connected || self.is_offline_session || !self.offline_queue.items.is_empty() {
                    self.try_auto_reconnect_and_sync(ctx);
                } else if self.last_refresh.elapsed().as_secs() >= 5 {
                    self.refresh_active_tab();
                }
            } else {
                let was_online = self.server_online;
                self.server_online = self.api.check_health();
                if self.server_online && !was_online {
                    self.public_workstations = self.api.get("/api/v1/workstations/public").unwrap_or_default();
                    self.fetch_terminal_identity(ctx);
                }
            }
        }

        // Keep live stoppers ticking every second
        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        // Handle 'F1' shortcut for Help
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.help_modal_open = !self.help_modal_open;
        }

        let p = ThemePalette::from_key(&self.theme_key);
        let icon_tex = self.ensure_app_icon_texture(ctx);
        self.render_theme_picker_window(ctx, &p);

        // === NOT LOGGED IN: LOGIN SCREEN ===
        if self.session.is_none() {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(36.0);
                    let frame = card_frame(&p);
                    frame.show(ui, |ui| {
                        ui.set_width(470.0);
                        ui.horizontal(|ui| {
                            if let Some(tex) = &icon_tex {
                                ui.add(
                                    egui::Image::new(tex)
                                        .max_size(egui::vec2(38.0, 38.0))
                                        .rounding(egui::Rounding::same(6.0)),
                                );
                                ui.add_space(6.0);
                            }
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("MES")
                                            .strong()
                                            .size(23.0)
                                            .color(p.accent),
                                    );
                                    ui.label(
                                        egui::RichText::new("Készítette: Titusz&AG")
                                            .monospace()
                                            .size(12.0)
                                            .color(p.text_secondary),
                                    );
                                });
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Kliens terminál: {}  ({})",
                                        self.terminal_label(),
                                        self.api.client_instance_id
                                    ))
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_secondary),
                                );
                            });
                        });
                        ui.separator();

                        ui.horizontal(|ui| {
                            ui.label("Szerver URL:");
                            ui.add_sized(
                                [230.0, 24.0],
                                egui::TextEdit::singleline(&mut self.server_url_input),
                            );
                            if ui.button("Teszt").clicked() {
                                self.api.set_base_url(&self.server_url_input);
                                self.server_online = self.api.check_health();
                                if self.server_online {
                                    self.public_workstations = self
                                        .api
                                        .get("/api/v1/workstations/public")
                                        .unwrap_or_default();
                                    if !self.public_workstations.is_empty()
                                        && !self.public_workstations.iter().any(|w| w.code == self.workstation_input)
                                    {
                                        self.workstation_input = self.public_workstations[0].code.clone();
                                    }
                                    self.refresh_ai_config();
                                    self.fetch_terminal_identity(ctx);
                                }
                            }
                            ui.colored_label(
                                if self.server_online { p.green } else { p.red },
                                if self.server_online { "● Elérhető" } else { "● Nem elérhető" },
                            );
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Munkahely / Üzemrész:");
                            let ws_display = self
                                .public_workstations
                                .iter()
                                .find(|w| w.code == self.workstation_input)
                                .map(|w| {
                                    if w.name.eq_ignore_ascii_case(&w.code) {
                                        w.name.clone()
                                    } else {
                                        format!("{} ({})", w.name, w.code)
                                    }
                                })
                                .unwrap_or_else(|| self.workstation_input.clone());
                            egui::ComboBox::from_id_salt("login_ws_combo")
                                .width(270.0)
                                .selected_text(ws_display)
                                .show_ui(ui, |ui| {
                                    for w in &self.public_workstations {
                                        let lbl = if w.name.eq_ignore_ascii_case(&w.code) {
                                            w.name.clone()
                                        } else {
                                            format!("{} ({})", w.name, w.code)
                                        };
                                        ui.selectable_value(
                                            &mut self.workstation_input,
                                            w.code.clone(),
                                            lbl,
                                        );
                                    }
                                });
                        });

                        ui.horizontal(|ui| {
                            ui.label("Felhasználó:");
                            ui.add_sized(
                                [270.0, 24.0],
                                egui::TextEdit::singleline(&mut self.username_input)
                                    .hint_text("pl. kg-78, admin, vagy RFID UID"),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("Jelszó/PIN: ");
                            let pass_resp = ui.add_sized(
                                [270.0, 24.0],
                                egui::TextEdit::singleline(&mut self.password_input).password(true),
                            );
                            if pass_resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                self.perform_login(ctx);
                            }
                        });

                        ui.checkbox(
                            &mut self.auto_olm_clock_in,
                            "Automatikus OLM belépés a műszakba",
                        );

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui
                                .button(
                                    egui::RichText::new("  ✓ Bejelentkezés  ")
                                        .strong()
                                        .size(14.0)
                                        .color(p.accent),
                                )
                                .clicked()
                            {
                                self.perform_login(ctx);
                            }
                        });

                        if let Some(err) = &self.login_error {
                            ui.add_space(6.0);
                            ui.colored_label(p.red, err);
                        }

                        ui.separator();
                        ui.label(
                            egui::RichText::new("📷 Gyors belépés QR-kóddal / RFID olvasóval (jelszó nélkül):")
                                .strong()
                                .size(11.5)
                                .color(p.accent),
                        );
                        ui.horizontal(|ui| {
                            let qr_resp = ui.add_sized(
                                [315.0, 24.0],
                                egui::TextEdit::singleline(&mut self.qr_scanner_input)
                                    .hint_text("QR kártya (MESQR:...) vagy RFID beolvasása"),
                            );
                            let enter_qr = qr_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (enter_qr || ui.button("⚡ QR Belépés").clicked())
                                && !self.qr_scanner_input.trim().is_empty()
                            {
                                self.username_input = self.qr_scanner_input.trim().to_string();
                                self.password_input.clear();
                                self.qr_scanner_input.clear();
                                self.perform_login(ctx);
                            }
                        });

                        ui.separator();
                        ui.label(
                            egui::RichText::new("Gyors próba fiókok:")
                                .size(11.0)
                                .color(p.text_secondary),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for (u, pw, lbl) in [
                                ("kg-78", "1234", "Operátor (kg-78)"),
                                ("kg-51", "1234", "Operátor (kg-51)"),
                                ("vezeto", "vezeto123", "Műszakvezető"),
                                ("tmk-01", "tmk123", "TMK Karbantartó"),
                                ("meo-01", "meo123", "MEO Ellenőr (Iroda)"),
                                ("iroda-01", "iroda123", "Irodai Dolgozó"),
                                ("admin", "admin123", "Rendszer Admin"),
                            ] {
                                if ui.small_button(lbl).clicked() {
                                    self.username_input = u.into();
                                    self.password_input = pw.into();
                                }
                            }
                        });
                    });
                });
            });

            if let Some(kick_msg) = self.session_kicked_notice.clone() {
                egui::Window::new("⚠ Kijelentkeztetve — Új belépés más terminálon")
                    .collapsible(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .default_width(440.0)
                    .show(ctx, |ui| {
                        ui.colored_label(p.red, egui::RichText::new(&kick_msg).strong().size(13.5));
                        ui.add_space(6.0);
                        ui.label("A rendszer nem engedi a felhasználó beragadását: amint beléptél egy másik terminálon, a korábbi munkamenet automatikusan lezárult.");
                        ui.add_space(8.0);
                        if ui.button("Rendben, tudomásul vettem").clicked() {
                            self.session_kicked_notice = None;
                        }
                    });
            }
            return;
        }

        // === AUTHENTICATED SHELL: LEFT NAVIGATION RAIL + SINGLE-ROW TOP HEADER ===
        let sess = self.session.clone().unwrap();

        // F12 OLM Clock-out shortcut
        if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
            self.trigger_olm_clock_out(false);
        }

        let can_view_dash = self.has_perm(PERM_STATS_VIEW_PLANT)
            || self.has_perm(PERM_TAKT_APPROVE)
            || self.has_perm(PERM_MAP_VIEW)
            || self.has_perm(PERM_MAP_EDIT);
        let can_view_meo = self.has_perm(PERM_MEO_INSPECT)
            || self.has_perm(PERM_MEO_QUARANTINE)
            || self.has_perm(PERM_ADMIN_FULL_SYSTEM);
        let can_meo_inspect = self.has_perm(PERM_MEO_INSPECT) || self.has_perm(PERM_ADMIN_FULL_SYSTEM);
        let can_meo_quarantine = self.has_perm(PERM_MEO_QUARANTINE) || self.has_perm(PERM_ADMIN_FULL_SYSTEM);
        let can_edit_map = self.has_perm(PERM_MAP_EDIT) || self.has_perm(PERM_ADMIN_FULL_SYSTEM);
        let can_view_admin = self.has_perm(PERM_ADMIN_FULL_SYSTEM)
            || self.has_perm(PERM_ADMIN_USERS_ROLES)
            || self.has_perm(PERM_USERS_VIEW)
            || self.has_perm(PERM_ERP_MANAGE_WORKORDERS);
        let is_shift_lead = self
            .session
            .as_ref()
            .map(|s| s.operator.role_code == "SHIFT_LEAD")
            .unwrap_or(false);
        let can_view_ai = self.has_perm(PERM_ADMIN_FULL_SYSTEM)
            || (self.ai_config.enabled && self.ai_config.allow_shift_lead && is_shift_lead);

        // 1. Bal oldali keskeny főmenü sáv (110px) - garantáltan nem csúszik ki alul a Kilépés!
        egui::SidePanel::left("primary_nav_rail")
            .exact_width(110.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(p.bg_surface)
                    .stroke(egui::Stroke::new(p.border_width, p.border))
                    .inner_margin(egui::Margin::symmetric(8.0, 10.0)),
            )
            .show(ctx, |ui| {
                // Alsó segédeszközök külön alsó panelben (mindig látszik!)
                let mut do_logout = false;
                egui::TopBottomPanel::bottom("primary_nav_footer")
                    .frame(egui::Frame::none().fill(p.bg_surface).inner_margin(egui::Margin::symmetric(0.0, 4.0)))
                    .show_inside(ui, |ui| {
                        ui.separator();
                        ui.add_space(4.0);
                        ui.vertical_centered(|ui| {
                            if ui
                                .add_sized([92.0, 25.0], egui::Button::new("Színséma"))
                                .on_hover_text(format!("Aktív színséma: {} [{}]", p.preset_name, p.preset_key))
                                .clicked()
                            {
                                self.theme_picker_open = !self.theme_picker_open;
                            }
                            ui.add_space(3.0);
                            if ui
                                .add_sized([92.0, 25.0], egui::SelectableLabel::new(self.compact_mode, "Kompakt"))
                                .on_hover_text("Sűrűbb vagy szellősebb elrendezés váltása")
                                .clicked()
                            {
                                self.compact_mode = !self.compact_mode;
                            }
                            ui.add_space(3.0);
                            if ui.add_sized([92.0, 25.0], egui::Button::new("Súgó (F1)")).clicked() {
                                self.help_modal_open = true;
                            }
                            ui.add_space(3.0);
                            let b_out = ui.add_sized(
                                [92.0, 27.0],
                                egui::Button::new(egui::RichText::new("Kilépés").color(p.red).strong().size(11.5)),
                            );
                            if attach_tooltip(
                                b_out,
                                "Kijelentkezés a terminálból",
                                "Lezárja a kliens munkamenetet (az OLM jelenlétet nem szünteti meg).",
                                None,
                                self.tip_mode,
                                &p,
                            )
                            .clicked()
                            {
                                do_logout = true;
                            }
                        });
                    });

                if do_logout {
                    let _ = self.api.post::<_, serde_json::Value>("/api/v1/auth/logout", &json!({}));
                    self.logout_local(None);
                    return;
                }

                // Felső logó + főmenü gombok görgethető központi területen
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(p.bg_surface))
                    .show_inside(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("primary_nav_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    if let Some(tex) = &icon_tex {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .max_size(egui::vec2(32.0, 32.0))
                                                .rounding(egui::Rounding::same(8.0)),
                                        );
                                        ui.add_space(3.0);
                                    }
                                    ui.label(egui::RichText::new("MES").strong().size(14.5).color(p.accent));
                                    ui.label(egui::RichText::new("Titusz&AG").size(9.5).color(p.text_secondary));
                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.add_space(6.0);

                                    if rail_nav_button(ui, self.active_tab == ActiveTab::Operator, "[MUNKA]", "Terminál", &p)
                                        .on_hover_text("Lejelentő Terminál — aktív munkák és darabszám rögzítés")
                                        .clicked()
                                    {
                                        self.active_tab = ActiveTab::Operator;
                                        self.refresh_active_tab();
                                    }
                                    ui.add_space(4.0);

                                    if can_view_dash {
                                        if rail_nav_button(ui, self.active_tab == ActiveTab::Dashboard, "[TÉRKÉP]", "Üzemtérkép", &p)
                                            .on_hover_text("Élő SCADA Üzemtérkép, Műszakvezetői felügyelet és OEE")
                                            .clicked()
                                        {
                                            self.active_tab = ActiveTab::Dashboard;
                                            self.refresh_active_tab();
                                        }
                                        ui.add_space(4.0);
                                    }

                                    if rail_nav_button(ui, self.active_tab == ActiveTab::Operations, "[RAJZ]", "Rajz/Raktár", &p)
                                        .on_hover_text("Rajztár, MEO/Szerszámok, Sarzs nyomon követés, Hibabejelentés és OLM")
                                        .clicked()
                                    {
                                        self.active_tab = ActiveTab::Operations;
                                        self.refresh_active_tab();
                                    }
                                    ui.add_space(4.0);

                                    if can_view_meo {
                                        let open_meo_cnt = self.open_meo_calls.iter().filter(|c| c.status == "OPEN").count();
                                        let meo_badge = if open_meo_cnt > 0 {
                                            format!("[MEO] • {open_meo_cnt}")
                                        } else {
                                            "[MEO]".to_string()
                                        };
                                        if rail_nav_button(ui, self.active_tab == ActiveTab::Meo, &meo_badge, "MEO / Minőség", &p)
                                            .on_hover_text("Beérkező MEO kérések, próbaszerű bevizsgálás, tűrésjegyzőkönyv és zárolás")
                                            .clicked()
                                        {
                                            self.active_tab = ActiveTab::Meo;
                                            self.refresh_active_tab();
                                        }
                                        ui.add_space(4.0);
                                    }

                                    if can_view_admin {
                                        if rail_nav_button(ui, self.active_tab == ActiveTab::Admin, "[ADMIN]", "Admin", &p)
                                            .on_hover_text("Felhasználók, Törzsadatok, Színsémák és Rendszerbeállítás")
                                            .clicked()
                                        {
                                            self.active_tab = ActiveTab::Admin;
                                            self.refresh_active_tab();
                                        }
                                        ui.add_space(4.0);
                                    }

                                    if can_view_ai {
                                        if rail_nav_button(ui, self.active_tab == ActiveTab::Ai, "[AI]", "AI Konzol", &p)
                                            .on_hover_text("AI Üzemi Asszisztens és Dev-AI")
                                            .clicked()
                                        {
                                            self.active_tab = ActiveTab::Ai;
                                            self.refresh_active_tab();
                                        }
                                    }
                                });
                            });
                    });
            });

        // 2. Egysoros, tiszta felső állapotsor (zéró átfedés!)
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::none()
                    .fill(p.bg_surface)
                    .stroke(egui::Stroke::new(p.border_width, p.border))
                    .inner_margin(egui::Margin::symmetric(14.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                    let view_title = match self.active_tab {
                        ActiveTab::Operator => "Lejelentő Terminál",
                        ActiveTab::Dashboard => "Élő Üzemtérkép & Felügyelet",
                        ActiveTab::Meo => "MEO Minőségellenőrzés & Zárolás",
                        ActiveTab::Operations => "Műveletek, MEO, LOT & Raktár",
                        ActiveTab::Admin => "Adminisztráció & Törzsadat Központ",
                        ActiveTab::Ai => "AI Üzemi Asszisztens",
                    };
                    ui.label(egui::RichText::new(view_title).strong().size(15.0).color(p.text_primary));
                    ui.separator();

                    ui.label(
                        egui::RichText::new(format!("{} ({})", sess.operator.full_name, sess.operator.code))
                            .size(12.5)
                            .color(p.text_secondary),
                    );

                    let mut switched_ws: Option<String> = None;
                    let ws_list = self.public_workstations.clone();
                    let ws_cur_lbl = ws_list
                        .iter()
                        .find(|w| w.code == self.workstation_input)
                        .map(|w| {
                            if w.name.eq_ignore_ascii_case(&w.code) {
                                w.name.clone()
                            } else {
                                format!("{} ({})", w.name, w.code)
                            }
                        })
                        .unwrap_or_else(|| self.workstation_input.clone());
                    egui::ComboBox::from_id_salt("top_ws_switcher")
                        .width(185.0)
                        .selected_text(ws_cur_lbl)
                        .show_ui(ui, |ui| {
                            for w in &ws_list {
                                let lbl = if w.name.eq_ignore_ascii_case(&w.code) {
                                    w.name.clone()
                                } else {
                                    format!("{} ({})", w.name, w.code)
                                };
                                if ui.selectable_label(self.workstation_input == w.code, lbl).clicked() {
                                    switched_ws = Some(w.code.clone());
                                }
                            }
                        });
                    if let Some(new_ws) = switched_ws {
                        if new_ws != self.workstation_input {
                            match self.api.post::<_, serde_json::Value>(
                                "/api/v1/auth/switch-workstation",
                                &SwitchWorkstationRequest { workstation_code: new_ws.clone() },
                            ) {
                                Ok(_) => {
                                    self.workstation_input = new_ws.clone();
                                    self.refresh_active_tab();
                                    self.show_toast(format!("Átváltva: {new_ws}"), false);
                                }
                                Err(e) => self.show_toast(e, true),
                            }
                        }
                    }

                    // Jobb oldali rendezett státusz elemek (tördelhető elrendezéssel, zéró átfedéssel)
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                        if ui
                            .button(egui::RichText::new("📞 MEO Hívás").strong().color(p.accent))
                            .on_hover_text("MEO ellenőrzési kérés küldése gyártási rendeléshez (GYR) vagy művelethez")
                            .clicked()
                        {
                            self.open_global_meo_call_modal(None, None, None, None, &self.workstation_input.clone());
                        }

                        if ui
                            .selectable_label(self.tip_mode, "Tipp")
                            .on_hover_text("Részletes egérmutató-tippek")
                            .clicked()
                        {
                            self.tip_mode = !self.tip_mode;
                        }

                        if sess.olm_mode != OlmMode::Disabled {
                            if let Some(att) = &sess.olm_active_attendance {
                                let elapsed_olm = (Utc::now() - att.clock_in_at).num_seconds().max(0);
                                let olm_btn = ui.button(
                                    egui::RichText::new(format!(
                                        "OLM Bent · {} (Kicsekkol)",
                                        format_duration(elapsed_olm)
                                    ))
                                    .color(p.green)
                                    .strong(),
                                );
                                if attach_tooltip(
                                    olm_btn,
                                    "OLM Munkaügyi Kicsekkolás",
                                    "Lezárja a műszakjelenlétet. Szigorú módban automatikusan lezárja a nyitott munkákat is.",
                                    Some("F12"),
                                    self.tip_mode,
                                    &p,
                                )
                                .clicked()
                                {
                                    self.trigger_olm_clock_out(false);
                                }
                            } else {
                                if ui
                                    .button(egui::RichText::new("OLM Belépés").color(p.amber).strong())
                                    .clicked()
                                {
                                    if let Ok(att) = self
                                        .api
                                        .post::<_, AttendanceDto>("/api/v1/olm/clock-in", &json!({ "shift_code": "DE" }))
                                    {
                                        if let Some(s) = &mut self.session {
                                            s.olm_active_attendance = Some(att);
                                        }
                                        self.show_toast("OLM belépés rögzítve!", false);
                                    }
                                }
                            }
                        }

                        if let Some(m) = self.update_manifest.clone() {
                            if m.available && !m.sha256.is_empty() && !m.sha256.eq_ignore_ascii_case(&self.current_exe_sha256) {
                                if ui
                                    .button(
                                        egui::RichText::new(format!("Frissítés ({})", m.version))
                                            .color(p.green)
                                            .strong(),
                                    )
                                    .on_hover_text(format!("Új LAN kliens letöltése és újraindítás:\n{}", m.release_notes))
                                    .clicked()
                                {
                                    self.apply_lan_update_and_restart();
                                }
                            }
                        }

                        if !self.offline_queue.items.is_empty() {
                            let q_cnt = self.offline_queue.items.len();
                            if ui
                                .button(
                                    egui::RichText::new(format!("🔄 Szinkron ({q_cnt})"))
                                        .color(p.amber)
                                        .strong(),
                                )
                                .on_hover_text("Hálózati kimaradás miatt helyben tárolt műveletek azonnali egyeztetése a szerverrel")
                                .clicked()
                            {
                                self.try_auto_reconnect_and_sync(ctx);
                            }
                        }

                        pill_badge(
                            ui,
                            if self.is_offline_session || !self.server_online {
                                "OFFLINE ÜZEMMÓD"
                            } else if self.ws_connected {
                                "Élő kapcsolat"
                            } else {
                                "Kapcsolódás..."
                            },
                            if self.is_offline_session || !self.server_online {
                                p.red
                            } else if self.ws_connected {
                                p.green
                            } else {
                                p.amber
                            },
                            &p,
                        );

                        pill_badge(
                            ui,
                            &format!("💻 {}", self.terminal_label()),
                            p.secondary_accent,
                            &p,
                        );

                        ui.label(
                            egui::RichText::new(Local::now().format("%H:%M:%S").to_string())
                                .monospace()
                                .strong()
                                .size(13.0)
                                .color(p.text_primary),
                        );
                    });
                });
            });

        // Toast notification bar
        if let Some(t) = &self.toast {
            if t.created_at.elapsed().as_secs() < 6 {
                egui::TopBottomPanel::bottom("toast_bar").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let col = if t.is_error { p.red } else { p.green };
                        ui.colored_label(col, egui::RichText::new(&t.text).strong());
                    });
                });
            } else {
                self.toast = None;
            }
        }

        // Élő riasztó sáv MINDEN MEO-s felhasználónak, ha nyitott ellenőrzési kérés várakozik
        let pending_meo: Vec<MeoCallDto> = self
            .open_meo_calls
            .iter()
            .filter(|c| c.status == "OPEN")
            .cloned()
            .collect();
        if can_view_meo && !pending_meo.is_empty() {
            egui::TopBottomPanel::top("meo_alert_banner")
                .frame(
                    egui::Frame::none()
                        .fill(p.bg_surface)
                        .stroke(egui::Stroke::new(1.5_f32, p.amber))
                        .inner_margin(egui::Margin::symmetric(14.0, 6.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pill_badge(ui, &format!("🔔 {} ÚJ MEO KÉRÉS VÁRAKOZIK", pending_meo.len()), p.red, &p);
                        if let Some(first) = pending_meo.first() {
                            let target = if let (Some(n), Some(nm)) = (first.op_number, &first.op_name) {
                                format!("GYR {} / {}. {}", first.gyr_number, n, nm)
                            } else {
                                format!("TELJES GYR {}", first.gyr_number)
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "Legfrissebb: {} @ {} ({}) — {} ({})",
                                    target, first.workstation_code, first.requested_by_name, first.reason, first.priority
                                ))
                                .strong()
                                .color(p.text_primary),
                            );
                        }
                        if ui
                            .button(egui::RichText::new("👉 Megnyitás & Felvétel a [MEO] fülön").strong().color(p.accent))
                            .clicked()
                        {
                            self.meo_state.sub_tab = MeoSubTab::Calls;
                            self.active_tab = ActiveTab::Meo;
                            self.refresh_active_tab();
                        }
                    });
                });
        }

        // Main Content
        let can_approve_takt = self.has_perm(PERM_TAKT_APPROVE);
        let can_manage_tickets = self.has_perm(PERM_TICKET_MANAGE);
        let can_olm_manage = self.has_perm(PERM_OLM_FORCE_CHECKOUT);
        let can_manage_neg_stock = self.has_perm(PERM_INV_NEGATIVE_STOCK);
        let can_full_admin = self.has_perm(PERM_ADMIN_FULL_SYSTEM);
        let can_edit_users_roles = self.has_perm(PERM_ADMIN_USERS_ROLES) || can_full_admin;
        let can_manage_erp = self.has_perm(PERM_ERP_MANAGE_WORKORDERS) || can_full_admin;
        let my_op_id = sess.operator.id;

        egui::CentralPanel::default().show(ctx, |ui| match self.active_tab {
            ActiveTab::Operator => {
                match render_operator_view(
                    ui,
                    &mut self.operator_state,
                    &self.api,
                    &self.workstation_input,
                    my_op_id,
                    self.tip_mode,
                    &p,
                ) {
                    OperatorAction::None => {}
                    OperatorAction::Toast(m, err) => self.show_toast(m, err),
                    OperatorAction::EnqueueOffline(path, body, label, temp_job_id) => {
                        self.offline_queue.enqueue_with_temp(&path, body, &label, temp_job_id);
                        self.offline_cache.operations = self.operator_state.operations.clone();
                        self.offline_cache.active_jobs = self.operator_state.active_jobs.clone();
                        self.offline_cache.updated_at = Utc::now().to_rfc3339();
                        self.offline_cache.save();
                        self.show_toast(
                            format!(
                                "Offline mód — '{label}' helyben rögzítve ({} várólistás elem).",
                                self.offline_queue.items.len()
                            ),
                            true,
                        );
                    }
                    OperatorAction::OpenDrawingForItem(item) => {
                        self.ops_state.drawing_item_filter = item;
                        self.ops_state.sub_tab = OpsSubTab::Drawings;
                        self.active_tab = ActiveTab::Operations;
                        let _ = self.ops_state.refresh(&self.api);
                        if let Some(first) = self.ops_state.drawings.first().cloned() {
                            let _ = self
                                .ops_state
                                .load_drawing_texture_safe(ctx, &self.api, &first);
                        }
                    }
                    OperatorAction::OpenMeoCallModal {
                        gyr_id,
                        gyr_number,
                        op_id,
                        ws,
                    } => {
                        self.open_global_meo_call_modal(
                            if gyr_id.is_empty() { None } else { Some(gyr_id) },
                            if gyr_number.is_empty() { None } else { Some(gyr_number) },
                            op_id,
                            Some(if op_id.is_some() { "OPERATION".into() } else { "WORK_ORDER".into() }),
                            &ws,
                        );
                    }
                }
            }
            ActiveTab::Dashboard => {
                match render_dashboard_view(
                    ui,
                    &mut self.dashboard_state,
                    &self.api,
                    can_approve_takt,
                    can_edit_map,
                    self.tip_mode,
                    &p,
                ) {
                    DashboardAction::None => {}
                    DashboardAction::Toast(m, err) => self.show_toast(m, err),
                }
            }
            ActiveTab::Meo => {
                match render_meo_view(
                    ui,
                    &mut self.meo_state,
                    &self.api,
                    &sess.operator.code,
                    can_meo_inspect,
                    can_meo_quarantine,
                    can_manage_tickets,
                    &p,
                ) {
                    MeoAction::None => {}
                    MeoAction::Toast(m, err) => self.show_toast(m, err),
                }
            }
            ActiveTab::Operations => {
                match render_operations_view(
                    ui,
                    &mut self.ops_state,
                    &self.api,
                    can_manage_tickets,
                    can_olm_manage,
                    can_manage_neg_stock,
                    can_manage_erp || can_full_admin,
                    self.tip_mode,
                    &p,
                ) {
                    OpsAction::None => {}
                    OpsAction::Toast(m, err) => self.show_toast(m, err),
                }
            }
            ActiveTab::Admin => {
                match render_admin_view(
                    ui,
                    &mut self.admin_state,
                    &self.api,
                    can_full_admin,
                    can_edit_users_roles,
                    can_manage_erp,
                    self.tip_mode,
                    &p,
                ) {
                    AdminAction::None => {}
                    AdminAction::Toast(m, err) => self.show_toast(m, err),
                    AdminAction::PreviewTheme(k) => {
                        self.apply_local_theme(&k, true);
                    }
                    AdminAction::SaveDefaultTheme(k) => {
                        self.save_server_default_theme(&k);
                    }
                }
            }
            ActiveTab::Ai => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    match render_ai_console_section(
                        ui,
                        &mut self.admin_state,
                        &self.api,
                        can_full_admin,
                        &p,
                    ) {
                        AdminAction::None => {}
                        AdminAction::Toast(m, err) => self.show_toast(m, err),
                        AdminAction::PreviewTheme(k) => {
                            self.apply_local_theme(&k, true);
                        }
                        AdminAction::SaveDefaultTheme(k) => {
                            self.save_server_default_theme(&k);
                        }
                    }
                });
            }
        });

        // OLM Blocked Unreported Jobs Confirmation Modal
        if let Some(stuck) = self.olm_blocked_jobs.clone() {
            egui::Window::new("⚠ Figyelem — Le nem jelentett aktív munkák!")
                .collapsible(false)
                .default_width(440.0)
                .show(ctx, |ui| {
                    ui.colored_label(
                        p.amber,
                        format!(
                            "{} db aktív munka még nyitva van rajtad! Jelentsd le először, vagy válaszd a kényszerített kicsekkolást (ezzel a rendszer automatikusan lezárja és elmenti az időt, majd kiléptet).",
                            stuck.len()
                        ),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Vissza a lejelentéshez").clicked() {
                            self.olm_blocked_jobs = None;
                            self.active_tab = ActiveTab::Operator;
                        }
                        if ui
                            .button(egui::RichText::new("Kényszerített OLM Kicsekkolás").color(p.red))
                            .clicked()
                        {
                            self.olm_blocked_jobs = None;
                            self.trigger_olm_clock_out(true);
                        }
                    });
                });
        }

        // MEO Ellenőrzési Kérés / Behívás Küldő Ablak (Bárhonnan elérhető)
        if self.meo_call_modal_open {
            let mut open = true;
            egui::Window::new("📞 MEO Ellenőrzési Kérés / Behívás Küldése")
                .open(&mut open)
                .collapsible(false)
                .default_width(520.0)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("A jelzés valós időben megjelenik MINDEN MEO-s képernyőjén. Amint egy MEO ellenőr felveszi és elindul ellenőrizni, látod a nevét és a végső jegyzőkönyvet.")
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.label("Célpont köre:");
                        ui.radio_value(&mut self.meo_call_scope, "OPERATION".into(), "Konkrét művelet a GYR-en belül");
                        ui.radio_value(&mut self.meo_call_scope, "WORK_ORDER".into(), "Teljes Gyártási Rendelés (GYR)");
                    });

                    // Egyedi GYR lista összeállítása
                    let mut unique_gyrs: Vec<(String, String, String, String)> = Vec::new();
                    for o in &self.meo_call_ops_cache {
                        if !unique_gyrs.iter().any(|g| g.0 == o.gyr_id) {
                            unique_gyrs.push((o.gyr_id.clone(), o.gyr_number.clone(), o.item_code.clone(), o.item_name.clone()));
                        }
                    }
                    if self.meo_call_gyr_id.is_empty() {
                        if let Some(first) = unique_gyrs.first() {
                            self.meo_call_gyr_id = first.0.clone();
                        }
                    }
                    let sel_gyr_lbl = unique_gyrs
                        .iter()
                        .find(|g| g.0 == self.meo_call_gyr_id)
                        .map(|g| format!("GYR {} — {} ({})", g.1, g.2, g.3))
                        .unwrap_or_else(|| "Válassz GYR számot...".into());

                    ui.horizontal(|ui| {
                        ui.label("Gyártási rendelés (GYR):");
                        egui::ComboBox::from_id_salt("meo_call_gyr_combo")
                            .width(340.0)
                            .selected_text(sel_gyr_lbl)
                            .show_ui(ui, |ui| {
                                for (gid, gnum, icode, iname) in &unique_gyrs {
                                    if ui
                                        .selectable_label(self.meo_call_gyr_id == *gid, format!("GYR {gnum} — {icode} ({iname})"))
                                        .clicked()
                                    {
                                        self.meo_call_gyr_id = gid.clone();
                                        self.meo_call_op_id = self
                                            .meo_call_ops_cache
                                            .iter()
                                            .find(|o| o.gyr_id == *gid)
                                            .map(|o| o.id);
                                    }
                                }
                            });
                    });

                    if self.meo_call_scope == "OPERATION" {
                        let ops_in_gyr: Vec<OperationQueueDto> = self
                            .meo_call_ops_cache
                            .iter()
                            .filter(|o| o.gyr_id == self.meo_call_gyr_id)
                            .cloned()
                            .collect();
                        if self.meo_call_op_id.map(|id| !ops_in_gyr.iter().any(|o| o.id == id)).unwrap_or(true) {
                            self.meo_call_op_id = ops_in_gyr.first().map(|o| o.id);
                        }
                        let sel_op_lbl = ops_in_gyr
                            .iter()
                            .find(|o| Some(o.id) == self.meo_call_op_id)
                            .map(|o| format!("{}. {} @ {}", o.op_number, o.op_name, o.workstation_code))
                            .unwrap_or_else(|| "Válassz műveletet...".into());
                        ui.horizontal(|ui| {
                            ui.label("Művelet a GYR-en belül:");
                            egui::ComboBox::from_id_salt("meo_call_op_combo")
                                .width(340.0)
                                .selected_text(sel_op_lbl)
                                .show_ui(ui, |ui| {
                                    for o in &ops_in_gyr {
                                        if ui
                                            .selectable_label(
                                                self.meo_call_op_id == Some(o.id),
                                                format!("{}. {} @ {} (Nyitott: {:.0})", o.op_number, o.op_name, o.workstation_code, o.open_qty),
                                            )
                                            .clicked()
                                        {
                                            self.meo_call_op_id = Some(o.id);
                                            self.meo_call_ws = o.workstation_code.clone();
                                        }
                                    }
                                });
                        });
                    }

                    ui.horizontal(|ui| {
                        ui.label("Sürgősség:");
                        ui.radio_value(&mut self.meo_call_priority, "NORMAL".into(), "● Normál");
                        ui.radio_value(&mut self.meo_call_priority, "URGENT".into(), "⚡ Sürgős");
                        ui.radio_value(&mut self.meo_call_priority, "CRITICAL".into(), "🔥 Kritikus (Állás)");
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.label("Gyors ok:");
                        for preset in [
                            "Első darab kész — ellenőrzést kérek",
                            "Folyamatközi szúrópróba",
                            "Méreteltérés / tűrés gyanú",
                            "Felületi / anyag hiba gyanú",
                        ] {
                            if ui.small_button(preset).clicked() {
                                self.meo_call_reason = preset.into();
                            }
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Kérés oka / Megjegyzés:");
                        ui.add_sized([340.0, 22.0], egui::TextEdit::singleline(&mut self.meo_call_reason));
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(egui::RichText::new("📤 Jelzés küldése az összes MEO-snak").strong().color(p.accent))
                            .clicked()
                        {
                            let req = CreateMeoCallRequest {
                                scope_type: self.meo_call_scope.clone(),
                                gyr_id: self.meo_call_gyr_id.clone(),
                                operation_id: if self.meo_call_scope == "OPERATION" {
                                    self.meo_call_op_id
                                } else {
                                    None
                                },
                                workstation_code: if self.meo_call_ws.trim().is_empty() {
                                    Some(self.workstation_input.clone())
                                } else {
                                    Some(self.meo_call_ws.clone())
                                },
                                terminal_name: Some(self.terminal_label()),
                                priority: self.meo_call_priority.clone(),
                                reason: if self.meo_call_reason.trim().is_empty() {
                                    "MEO ellenőrzés kérése".into()
                                } else {
                                    self.meo_call_reason.clone()
                                },
                            };
                            match self.api.post::<_, MeoCallDto>("/api/v1/meo/calls", &req) {
                                Ok(created) => {
                                    self.meo_call_modal_open = false;
                                    self.meo_call_reason.clear();
                                    self.refresh_active_tab();
                                    self.show_toast(
                                        format!("MEO jelzés #{} elküldve minden MEO ellenőrnek (GYR {})!", created.id, created.gyr_number),
                                        false,
                                    );
                                }
                                Err(e) => self.show_toast(e, true),
                            }
                        }
                        if ui.button("Mégse").clicked() {
                            self.meo_call_modal_open = false;
                        }
                    });
                });
            if !open {
                self.meo_call_modal_open = false;
            }
        }

        // Interactive Help & Tutorial Center Modal
        if self.help_modal_open {
            let mut open = true;
            let role = sess.operator.role_code.clone();
            egui::Window::new("MES Súgó & Interaktív Tutorial Központ (Készítette: Titusz&AG)")
                .open(&mut open)
                .default_width(680.0)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(egui::RichText::new("▶ Interaktív Lépésről-Lépésre Túra indítása").strong().color(p.accent))
                            .clicked()
                        {
                            self.tour_active = true;
                            self.tour_step_idx = 0;
                            self.help_modal_open = false;
                        }
                        ui.label("Keresés:");
                        ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut self.help_search).hint_text("pl. meo, qad, offline, qr..."));
                        if !self.help_search.is_empty() && ui.small_button("✖").clicked() {
                            self.help_search.clear();
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for cat in help_categories() {
                            if ui
                                .selectable_label(self.help_category == *cat, *cat)
                                .clicked()
                            {
                                self.help_category = (*cat).to_string();
                            }
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("Aktív szerepköröd: {role} • Billentyűparancsok: F1 Súgó | F2 Munka felvétel | F4 Átszerelés | F5 Állásidő | F9 Lejelentés | F12 OLM"))
                            .size(11.0)
                            .color(p.text_secondary),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(390.0).show(ui, |ui| {
                        let q = self.help_search.to_lowercase();
                        for art in offline_help_articles() {
                            if self.help_category != "Összes" && art.category != self.help_category {
                                continue;
                            }
                            if !q.is_empty()
                                && !art.title.to_lowercase().contains(&q)
                                && !art.keywords.to_lowercase().contains(&q)
                                && !art.content.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            card_frame(&p).show(ui, |ui| {
                                ui.label(egui::RichText::new(art.category).size(11.0).color(p.accent));
                                ui.label(egui::RichText::new(art.title).strong().size(13.5));
                                ui.label(egui::RichText::new(art.content).size(12.0).color(p.text_secondary));
                            });
                            ui.add_space(4.0);
                        }
                    });
                });
            if !open {
                self.help_modal_open = false;
            }
        }

        // Active Guided Tour Spotlight Card
        if self.tour_active {
            let steps = tour_steps_for_role(&sess.operator.role_code);
            if let Some(step) = steps.get(self.tour_step_idx) {
                egui::Window::new(format!("Interaktív Túra — {}", step.title))
                    .collapsible(false)
                    .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -40.0))
                    .default_width(380.0)
                    .show(ctx, |ui| {
                        ui.colored_label(p.accent, egui::RichText::new(step.target_hint).strong());
                        ui.add_space(4.0);
                        ui.label(step.body);
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if self.tour_step_idx > 0 && ui.button("← Előző").clicked() {
                                self.tour_step_idx -= 1;
                            }
                            if self.tour_step_idx + 1 < steps.len() {
                                if ui.button("Következő →").clicked() {
                                    self.tour_step_idx += 1;
                                }
                            } else if ui.button("✓ Túra befejezése").clicked() {
                                self.tour_active = false;
                            }
                            if ui.button("Bezárás").clicked() {
                                self.tour_active = false;
                            }
                        });
                    });
            } else {
                self.tour_active = false;
            }
        }
    }
}

impl NexusClientApp {
    fn open_global_meo_call_modal(
        &mut self,
        gyr_id: Option<String>,
        _gyr_number: Option<String>,
        op_id: Option<i64>,
        scope: Option<String>,
        ws: &str,
    ) {
        self.meo_call_ops_cache = self
            .api
            .get("/api/v1/mes/operations?workstation_code=ALL")
            .unwrap_or_else(|_| self.operator_state.operations.clone());
        self.meo_call_scope = scope.unwrap_or_else(|| {
            if op_id.is_some() {
                "OPERATION".into()
            } else {
                "WORK_ORDER".into()
            }
        });
        if let Some(gid) = gyr_id {
            self.meo_call_gyr_id = gid;
        } else if let Some(first) = self.meo_call_ops_cache.first() {
            self.meo_call_gyr_id = first.gyr_id.clone();
        }
        self.meo_call_op_id = op_id.or_else(|| {
            self.meo_call_ops_cache
                .iter()
                .find(|o| o.gyr_id == self.meo_call_gyr_id)
                .map(|o| o.id)
        });
        self.meo_call_ws = ws.to_string();
        if self.meo_call_reason.trim().is_empty() {
            self.meo_call_reason = "Első darab kész — ellenőrzést kérek".into();
        }
        self.meo_call_priority = "NORMAL".into();
        self.meo_call_modal_open = true;
    }

    fn trigger_olm_clock_out(&mut self, force: bool) {
        match self.api.post::<_, OlmClockOutResponse>(
            "/api/v1/olm/clock-out",
            &OlmClockOutRequest {
                operator_id: None,
                reason: Some("USER_CLOCKOUT".into()),
                force,
            },
        ) {
            Ok(resp) => {
                if resp.status == "BLOCKED_UNREPORTED_JOBS" {
                    self.olm_blocked_jobs = Some(resp.kicked_job_ids);
                } else {
                    self.logout_local(Some(resp.message));
                }
            }
            Err(e) => self.show_toast(e, true),
        }
    }
}

fn main() -> eframe::Result<()> {
    let _ = std::fs::create_dir_all("logs");
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("[{}] CLIENT PANIC: {info}\n", Utc::now().to_rfc3339());
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("logs/client_crash.log")
            .and_then(|mut f| std::io::Write::write_all(&mut f, msg.as_bytes()));
    }));
    let args: Vec<String> = std::env::args().collect();
    let mut server_url = std::fs::read_to_string("mes_server_url.txt")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8080".to_string());
    let mut default_ws = "SZS".to_string();
    let mut instance_name = std::fs::read_to_string("mes_client_id.txt")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".to_string());
            let rnd = format!("{:04X}", std::process::id() & 0xFFFF);
            let gen = format!("TERM-{host}-{rnd}");
            let _ = std::fs::write("mes_client_id.txt", &gen);
            gen
        });

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--server" if i + 1 < args.len() => {
                server_url = args[i + 1].clone();
                i += 2;
            }
            "--workstation" if i + 1 < args.len() => {
                default_ws = args[i + 1].clone();
                i += 2;
            }
            "--instance" if i + 1 < args.len() => {
                instance_name = args[i + 1].clone();
                i += 2;
            }
            _ => i += 1,
        }
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1360.0, 820.0])
        .with_min_inner_size([960.0, 620.0])
        .with_title(format!("MES — {instance_name} ({default_ws}) | Készítette: Titusz&AG"));

    if let Ok(icon_data) = eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon_data));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "MES",
        options,
        Box::new(move |_cc| Ok(Box::new(NexusClientApp::new(server_url, default_ws, instance_name)))),
    )
}
