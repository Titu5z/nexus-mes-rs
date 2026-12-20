use crate::api_client::ApiClient;
use crate::floor_map::{
    render_blueprint_editor_panel, render_floor_blueprint_layer, MapViewport, MAP_ZOOM_MAX,
    MAP_ZOOM_MIN,
};
use crate::table_helper::{col_cell, resizable_table_header};
use crate::theme::{attach_tooltip, card_frame, format_duration, pill_badge, ThemePalette};
use chrono::{Local, Utc};
use nexus_core::models::*;
use serde_json::json;

#[derive(Default)]
pub struct DashboardViewState {
    pub live_workstations: Vec<WorkstationLiveStatusDto>,
    pub flow_map: Option<FlowMapSnapshotDto>,
    pub halls: Vec<HallDto>,
    pub operators: Vec<OperatorDirectoryDto>,
    pub analytics: Option<AnalyticsOverviewDto>,
    pub takt_proposals: Vec<TaktProposalDto>,
    pub selected_ws_code: Option<String>,
    /// ("CENTER" | "PLANT" | "HALL" | "WORKSTATION", code)
    pub selected_node: Option<(String, String)>,
    pub edit_layout: bool,
    pub dirty_layout: bool,
    pub filter_plant: Option<String>,
    pub filter_ws: Option<String>,
    pub filter_hall: Option<String>,
    pub filter_operator_id: Option<i64>,
    pub decision_note: String,
    pub plant_supervision: Option<PlantSupervisionDto>,
    pub sup_subtab: usize,
    pub sup_search: String,

    // Alaprajz & Térkép Tervező (Floor Plan Blueprint Editor) + Nézet zoom/pan
    pub floor_elements: Vec<FloorMapElementDto>,
    pub terminals: Vec<TerminalInfoDto>,
    pub blueprint_mode: bool,
    pub hide_blueprint_layer: bool,
    pub free_snap_off: bool,
    pub active_tool: String,
    pub selected_floor_idx: Option<usize>,
    pub line_draw_start: Option<(f32, f32)>,
    pub floor_dirty: bool,
    pub map_zoom: f32,
    pub map_pan: [f32; 2],

    // Kapacitás, Műszakátadás & Minimumkészlet riasztás
    pub capacities: Vec<WorkstationCapacityDto>,
    pub handovers: Vec<ShiftHandoverDto>,
    pub low_stock_alerts: Vec<LowStockAlertDto>,
    pub ho_shift: String,
    pub ho_notes: String,

    // Opcionális Napi Műszakvezetői Feladatterv
    pub daily_tasks_enabled: bool,
    pub daily_tasks: Vec<DailyOperatorTaskDto>,
    pub area_ops: Vec<OperationQueueDto>,
    pub dt_date: String,
    pub dt_operator_id: i64,
    pub dt_operation_id: Option<i64>,
    pub dt_title: String,
    pub dt_target_qty: String,
    pub dt_notes: String,
}

impl DashboardViewState {
    pub fn refresh(&mut self, api: &ApiClient) -> Result<(), String> {
        let new_flow: FlowMapSnapshotDto = api.get("/api/v1/analytics/flow-map")?;
        if self.edit_layout && self.dirty_layout {
            if let Some(existing) = &mut self.flow_map {
                existing.live_processes = new_flow.live_processes;
                existing.lan_urls = new_flow.lan_urls;
                // Keep dragged x/y while user is actively editing layout
                let old_ws_coords: std::collections::HashMap<String, (i32, i32)> = existing
                    .workstations
                    .iter()
                    .map(|w| (w.workstation_code.clone(), (w.flow_x, w.flow_y)))
                    .collect();
                let mut merged_ws = new_flow.workstations;
                for w in &mut merged_ws {
                    if let Some(&(fx, fy)) = old_ws_coords.get(&w.workstation_code) {
                        w.flow_x = fx;
                        w.flow_y = fy;
                    }
                }
                existing.workstations = merged_ws;
            } else {
                self.flow_map = Some(new_flow);
            }
        } else {
            self.flow_map = Some(new_flow);
        }

        if let Some(fm) = &self.flow_map {
            self.live_workstations = fm.workstations.clone();
            self.halls = fm.halls.clone();
        } else {
            self.live_workstations = api.get("/api/v1/analytics/workstations-live")?;
            self.halls = api.get("/api/v1/admin/halls").unwrap_or_default();
        }
        self.operators = api.get("/api/v1/users/directory").unwrap_or_default();
        self.terminals = api.get("/api/v1/admin/terminals").unwrap_or_default();
        if !(self.blueprint_mode && self.floor_dirty) {
            if let Ok(elems) = api.get::<Vec<FloorMapElementDto>>("/api/v1/floor-map") {
                self.floor_elements = elems;
            }
        }
        if self.active_tool.is_empty() {
            self.active_tool = "SELECT".into();
        }

        let mut params = Vec::new();
        if let Some(ws) = &self.filter_ws {
            params.push(format!("workstation={}", urlencoding::encode(ws)));
        }
        if let Some(h) = &self.filter_hall {
            params.push(format!("hall={}", urlencoding::encode(h)));
        }
        if let Some(oid) = self.filter_operator_id {
            params.push(format!("operator_id={oid}"));
        }
        let path = if params.is_empty() {
            "/api/v1/analytics/overview".to_string()
        } else {
            format!("/api/v1/analytics/overview?{}", params.join("&"))
        };
        self.analytics = api.get(&path).ok();
        self.takt_proposals = api.get("/api/v1/takt/proposals").unwrap_or_default();
        self.capacities = api.get("/api/v1/analytics/capacity").unwrap_or_default();
        self.handovers = api.get("/api/v1/mes/shift-handover").unwrap_or_default();
        self.low_stock_alerts = api.get("/api/v1/inventory/alerts").unwrap_or_default();
        if self.ho_shift.is_empty() {
            self.ho_shift = "DE".into();
        }
        let sup_url = if let Some(fp) = &self.filter_plant {
            format!("/api/v1/analytics/plant-supervision?plant={}", urlencoding::encode(fp))
        } else {
            "/api/v1/analytics/plant-supervision".to_string()
        };
        self.plant_supervision = api.get(&sup_url).ok();

        if self.dt_date.trim().is_empty() {
            self.dt_date = Local::now().format("%Y-%m-%d").to_string();
        }
        let dt_url = if let Some(fp) = &self.filter_plant {
            format!(
                "/api/v1/mes/daily-tasks?date={}&plant_code={}",
                urlencoding::encode(&self.dt_date),
                urlencoding::encode(fp)
            )
        } else {
            format!("/api/v1/mes/daily-tasks?date={}", urlencoding::encode(&self.dt_date))
        };
        if let Ok(dt) = api.get::<DailyTasksOverviewDto>(&dt_url) {
            self.daily_tasks_enabled = dt.enabled;
            self.daily_tasks = dt.tasks;
        }
        self.area_ops = api.get("/api/v1/mes/operations?workstation_code=ALL").unwrap_or_default();
        Ok(())
    }

    pub fn save_floor_map(&mut self, api: &ApiClient) -> Result<(), String> {
        let _: serde_json::Value = api.put(
            "/api/v1/floor-map",
            &SaveFloorMapElementsRequest {
                elements: self.floor_elements.clone(),
            },
        )?;
        self.floor_dirty = false;
        Ok(())
    }

    pub fn auto_arrange_by_plant_and_hall(&mut self) {
        let Some(fm) = &mut self.flow_map else { return };
        fm.center_x = 500;
        fm.center_y = 245;

        let active_plants: Vec<String> = fm.plants.iter().map(|p| p.code.clone()).collect();
        let p_count = active_plants.len().max(1);

        for (pi, plant) in fm.plants.iter_mut().enumerate() {
            let angle = -std::f32::consts::FRAC_PI_2
                + (pi as f32) * (std::f32::consts::TAU / p_count as f32);
            let px = (500.0 + angle.cos() * 255.0).round() as i32;
            let py = (245.0 + angle.sin() * 145.0).round() as i32;
            plant.flow_x = px.clamp(95, 905);
            plant.flow_y = py.clamp(60, 440);

            // Arrange halls belonging to this plant radially slightly inward/around it
            let matching_hall_idxs: Vec<usize> = fm
                .halls
                .iter()
                .enumerate()
                .filter(|(_, h)| h.plant_code == plant.code)
                .map(|(i, _)| i)
                .collect();
            let h_len = matching_hall_idxs.len().max(1);
            for (hi_idx, h_idx) in matching_hall_idxs.into_iter().enumerate() {
                let h_angle = angle + ((hi_idx as f32) - (h_len as f32 - 1.0) * 0.5) * 0.55;
                let hx = (plant.flow_x as f32 + h_angle.cos() * 95.0).round() as i32;
                let hy = (plant.flow_y as f32 + h_angle.sin() * 68.0).round() as i32;
                let h_code = fm.halls[h_idx].code.clone();
                fm.halls[h_idx].flow_x = hx.clamp(80, 920);
                fm.halls[h_idx].flow_y = hy.clamp(55, 445);

                // Arrange workstations of this hall
                let ws_idxs: Vec<usize> = fm
                    .workstations
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| w.hall_code.as_deref() == Some(h_code.as_str()))
                    .map(|(i, _)| i)
                    .collect();
                let w_len = ws_idxs.len().max(1);
                for (wi, w_idx) in ws_idxs.into_iter().enumerate() {
                    let spread = (wi as f32) - (w_len as f32 - 1.0) * 0.5;
                    let w_angle = h_angle + spread * 0.52;
                    let wx = (fm.halls[h_idx].flow_x as f32 + w_angle.cos() * 110.0).round() as i32;
                    let wy = (fm.halls[h_idx].flow_y as f32 + w_angle.sin() * 76.0).round() as i32;
                    fm.workstations[w_idx].flow_x = wx.clamp(65, 935);
                    fm.workstations[w_idx].flow_y = wy.clamp(45, 455);
                }
            }
        }

        // Workstations without matching hall: place near their plant
        for w in &mut fm.workstations {
            let has_hall = w
                .hall_code
                .as_ref()
                .map(|hc| fm.halls.iter().any(|h| &h.code == hc))
                .unwrap_or(false);
            if !has_hall {
                if let Some(pl) = fm.plants.iter().find(|p| p.code == w.plant_code) {
                    w.flow_x = (pl.flow_x + 90).clamp(65, 935);
                    w.flow_y = (pl.flow_y + 55).clamp(45, 455);
                }
            }
        }
        self.live_workstations = fm.workstations.clone();
        self.dirty_layout = true;
    }

    pub fn save_layout(&mut self, api: &ApiClient) -> Result<(), String> {
        let Some(fm) = &self.flow_map else {
            return Err("Nincs betöltött folyamattérkép.".into());
        };
        let mut nodes = vec![FlowNodePosDto {
            kind: "CENTER".into(),
            code: "MES".into(),
            flow_x: fm.center_x,
            flow_y: fm.center_y,
        }];
        for pl in &fm.plants {
            nodes.push(FlowNodePosDto {
                kind: "PLANT".into(),
                code: pl.code.clone(),
                flow_x: pl.flow_x,
                flow_y: pl.flow_y,
            });
        }
        for h in &fm.halls {
            nodes.push(FlowNodePosDto {
                kind: "HALL".into(),
                code: h.code.clone(),
                flow_x: h.flow_x,
                flow_y: h.flow_y,
            });
        }
        for ws in &fm.workstations {
            nodes.push(FlowNodePosDto {
                kind: "WORKSTATION".into(),
                code: ws.workstation_code.clone(),
                flow_x: ws.flow_x,
                flow_y: ws.flow_y,
            });
        }
        let _: serde_json::Value =
            api.put("/api/v1/analytics/flow-layout", &SaveFlowLayoutRequest { nodes })?;
        self.dirty_layout = false;
        Ok(())
    }
}

pub enum DashboardAction {
    None,
    Toast(String, bool),
}

pub fn render_dashboard_view(
    ui: &mut egui::Ui,
    state: &mut DashboardViewState,
    api: &ApiClient,
    can_approve_takt: bool,
    can_edit_map: bool,
    tip_mode: bool,
    p: &ThemePalette,
) -> DashboardAction {
    let mut action = DashboardAction::None;

    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new("ÜZEMI FOLYAMATTÉRKÉP, RÉSZLEG / MUNKATERÜLET & KOLLÉGA STATISZTIKÁK")
                .strong()
                .size(13.5),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("⟳ Frissítés").clicked() {
                if let Err(e) = state.refresh(api) {
                    action = DashboardAction::Toast(e, true);
                }
            }

            // Operator Filter
            let op_lbl = state
                .filter_operator_id
                .and_then(|id| state.operators.iter().find(|o| o.id == id))
                .map(|o| format!("{} ({})", o.code, o.full_name))
                .unwrap_or_else(|| "Összes kollega".into());
            egui::ComboBox::from_id_salt("analytics_op_filter")
                .selected_text(op_lbl)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(state.filter_operator_id.is_none(), "Összes kollega").clicked() {
                        state.filter_operator_id = None;
                        let _ = state.refresh(api);
                    }
                    for o in state.operators.clone() {
                        let sel = state.filter_operator_id == Some(o.id);
                        if ui.selectable_label(sel, format!("{} - {}", o.code, o.full_name)).clicked() {
                            state.filter_operator_id = Some(o.id);
                            let _ = state.refresh(api);
                        }
                    }
                });

            // Hall Filter
            let hall_lbl = state.filter_hall.clone().unwrap_or_else(|| "Összes csarnok/részleg".into());
            egui::ComboBox::from_id_salt("analytics_hall_filter")
                .selected_text(hall_lbl)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(state.filter_hall.is_none(), "Összes csarnok/részleg").clicked() {
                        state.filter_hall = None;
                        let _ = state.refresh(api);
                    }
                    for h in state.halls.clone() {
                        let sel = state.filter_hall.as_deref() == Some(&h.code);
                        if ui.selectable_label(sel, format!("{} - {}", h.code, h.name)).clicked() {
                            state.filter_hall = Some(h.code);
                            let _ = state.refresh(api);
                        }
                    }
                });

            // Workstation Filter
            let cur_f = state
                .filter_ws
                .clone()
                .unwrap_or_else(|| "Összes munkaterület".into());
            egui::ComboBox::from_id_salt("analytics_ws_filter")
                .selected_text(cur_f)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(state.filter_ws.is_none(), "Összes munkaterület")
                        .clicked()
                    {
                        state.filter_ws = None;
                        let _ = state.refresh(api);
                    }
                    for ws in state.live_workstations.clone() {
                        let sel = state.filter_ws.as_deref() == Some(&ws.workstation_code);
                        if ui
                            .selectable_label(sel, format!("{} - {}", ws.workstation_code, ws.workstation_name))
                            .clicked()
                        {
                            state.filter_ws = Some(ws.workstation_code);
                            let _ = state.refresh(api);
                        }
                    }
                });
        });
    });

    ui.add_space(6.0);

    egui::ScrollArea::vertical()
        .id_salt("dash_main_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
        // === 1. ANIMATED INTERACTIVE PROCESS FLOW TOPOLOGY ===
        card_frame(p).show(ui, |ui| {
            // Request continuous smooth animation frames on the flow map
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(45));
            let t = ui.input(|i| i.time) as f32;

            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("ANIMÁLT ÜZEMI FOLYAMATTÉRKÉP (Üzemek → Csarnokok → Gépek → MES Központ)")
                        .strong()
                        .size(13.0)
                        .color(p.accent),
                );
                if let Some(fm) = &state.flow_map {
                    if !fm.lan_urls.is_empty() {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("🌐 LAN Szerver (net nélkül): {}", fm.lan_urls.join(" | ")))
                                .monospace()
                                .size(11.0)
                                .color(p.green),
                        );
                    }
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                // Plant focus selector
                let plant_lbl = state.filter_plant.clone().unwrap_or_else(|| "Összes üzem".into());
                let mut changed_pl = false;
                egui::ComboBox::from_id_salt("map_plant_focus")
                    .selected_text(plant_lbl)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(state.filter_plant.is_none(), "Összes üzem").clicked() {
                            state.filter_plant = None;
                            changed_pl = true;
                        }
                        if let Some(fm) = &state.flow_map {
                            for pl in &fm.plants {
                                if ui.selectable_label(state.filter_plant.as_deref() == Some(&pl.code), format!("{} — {}", pl.code, pl.name)).clicked() {
                                    state.filter_plant = Some(pl.code.clone());
                                    changed_pl = true;
                                }
                            }
                        }
                    });
                if changed_pl {
                    let _ = state.refresh(api);
                }

                if can_edit_map {
                    ui.checkbox(&mut state.edit_layout, "✏ Üzemi csomópontok mozgatása");
                    if ui.button("📐 Szétpakolás Üzem & Csarnok szerint").clicked() {
                        state.auto_arrange_by_plant_and_hall();
                        state.edit_layout = true;
                        action = DashboardAction::Toast("Csomópontok szétpakolva üzem és csarnok szerint! Mentsd el a pozíciót.".into(), false);
                    }
                    let save_lbl = if state.dirty_layout {
                        egui::RichText::new("💾 Csomópont-pozíció mentése *").strong().color(p.green)
                    } else {
                        egui::RichText::new("💾 Csomópont-pozíció mentése")
                    };
                    if ui.button(save_lbl).clicked() {
                        match state.save_layout(api) {
                            Ok(_) => action = DashboardAction::Toast("Folyamattérkép elrendezése véglegesítve és elmentve!".into(), false),
                            Err(e) => action = DashboardAction::Toast(e, true),
                        }
                    }
                    if ui.selectable_label(state.blueprint_mode, "🏗 Alaprajz & Térkép Tervező").clicked() {
                        state.blueprint_mode = !state.blueprint_mode;
                        if state.blueprint_mode {
                            state.edit_layout = false;
                            state.hide_blueprint_layer = false;
                        }
                    }
                }
                let mut show_bp = !state.hide_blueprint_layer;
                if ui.checkbox(&mut show_bp, "📐 Alaprajz réteg").changed() {
                    state.hide_blueprint_layer = !show_bp;
                }

                // Korlátolt nagyítás (55% - 260%) & középre igazítás
                if state.map_zoom < 0.1 {
                    state.map_zoom = 1.0;
                }
                ui.separator();
                if ui
                    .button("🔍 -")
                    .on_hover_text("Kicsinyítés (minimum 55%)")
                    .clicked()
                {
                    state.map_zoom = (state.map_zoom - 0.15).clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
                }
                let zoom_pct = (state.map_zoom * 100.0).round() as i32;
                if ui
                    .button(format!("{}% ⌖", zoom_pct))
                    .on_hover_text("Alaphelyzetbe állítás (100%, középre)")
                    .clicked()
                {
                    state.map_zoom = 1.0;
                    state.map_pan = [0.0, 0.0];
                }
                if ui
                    .button("🔍 +")
                    .on_hover_text("Nagyítás (maximum 260%)")
                    .clicked()
                {
                    state.map_zoom = (state.map_zoom + 0.15).clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
                }
                ui.label(
                    egui::RichText::new("Bal egérgomb húzás: mozgatás | Ctrl+Görgő: zoom")
                        .size(10.5)
                        .color(p.text_secondary),
                );
            });

            if can_edit_map && state.blueprint_mode {
                ui.add_space(4.0);
                let mut snap_on = !state.free_snap_off;
                if render_blueprint_editor_panel(
                    ui,
                    &mut state.floor_elements,
                    &mut state.selected_floor_idx,
                    &mut state.active_tool,
                    &mut state.line_draw_start,
                    &mut state.floor_dirty,
                    &mut snap_on,
                    &state.live_workstations,
                    &state.terminals,
                    p,
                ) {
                    match state.save_floor_map(api) {
                        Ok(_) => action = DashboardAction::Toast("Gyári alaprajz elmentve és kiküldve minden kliensre!".into(), false),
                        Err(e) => action = DashboardAction::Toast(e, true),
                    }
                }
                state.free_snap_off = !snap_on;
            }

            ui.horizontal_wrapped(|ui| {
                for (dot_col, lbl) in [
                    (p.green, "Aktív munka"),
                    (egui::Color32::from_rgb(6, 182, 212), "Többen egy folyamaton"),
                    (p.amber, "Átszerelés / Improduktív"),
                    (p.red, "Állás / Riasztás"),
                    (p.slate, "Szabad"),
                ] {
                    pill_badge(ui, lbl, dot_col, p);
                }
            });

            ui.add_space(4.0);

            let desired = egui::vec2(ui.available_width().max(640.0), 460.0);
            let pan_allowed = !state.blueprint_mode || state.active_tool == "SELECT";
            let (rect, bg_pan_resp) = ui.allocate_exact_size(
                desired,
                if pan_allowed {
                    egui::Sense::drag()
                } else {
                    egui::Sense::hover()
                },
            );

            // Ctrl + görgő vagy érintőpad pinch -> korlátolt nagyítás (55% - 260%)
            let hovered_canvas = ui
                .ctx()
                .input(|i| i.pointer.hover_pos().map(|pos| rect.contains(pos)).unwrap_or(false));
            if hovered_canvas {
                let (ctrl_scroll, pinch_delta) = ui.ctx().input(|i| {
                    let cs = if i.modifiers.ctrl {
                        i.raw_scroll_delta.y
                    } else {
                        0.0
                    };
                    (cs, i.zoom_delta())
                });
                if ctrl_scroll.abs() > 0.1 {
                    let factor = (1.0 + ctrl_scroll * 0.0018).clamp(0.8, 1.25);
                    state.map_zoom = (state.map_zoom * factor).clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
                    ui.ctx().input_mut(|i| i.raw_scroll_delta.y = 0.0);
                } else if (pinch_delta - 1.0).abs() > 0.001 {
                    state.map_zoom = (state.map_zoom * pinch_delta).clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
                }
            }

            // Bal egérgomb hosszan nyomva + húzás -> alaprajz/folyamattérkép mozgatása
            if pan_allowed && bg_pan_resp.dragged_by(egui::PointerButton::Primary) {
                let d = bg_pan_resp.drag_delta();
                state.map_pan[0] += d.x;
                state.map_pan[1] += d.y;
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if pan_allowed && bg_pan_resp.hovered() && !state.edit_layout {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }

            let vp = MapViewport::new(rect, state.map_zoom, state.map_pan);
            state.map_zoom = vp.zoom;
            state.map_pan = [vp.pan_x, vp.pan_y];

            let painter = ui.painter_at(rect);

            // Background & architectural dot-grid (mozog/skálázódik a zoom+pan-nal)
            painter.rect_filled(rect, p.rounding, p.bg_app);
            painter.rect_stroke(rect, p.rounding, egui::Stroke::new(p.border_width, p.border));
            let dot_col = p.border.gamma_multiply(0.55);
            let step = (28.0_f32 * vp.zoom).clamp(14.0, 68.0);
            let ox = vp.pan_x.rem_euclid(step);
            let oy = vp.pan_y.rem_euclid(step);
            let mut y = rect.top() + oy;
            while y < rect.bottom() - 4.0 {
                let mut x = rect.left() + ox;
                while x < rect.right() - 4.0 {
                    painter.circle_filled(egui::pos2(x, y), 1.1_f32, dot_col);
                    x += step;
                }
                y += step;
            }

            let scale_x = vp.scale_x;
            let scale_y = vp.scale_y;
            let ns = vp.zoom.clamp(0.72, 1.45);
            let to_screen = |fx: i32, fy: i32| -> egui::Pos2 { vp.to_screen(fx as f32, fy as f32) };

            if !state.hide_blueprint_layer {
                render_floor_blueprint_layer(
                    ui,
                    &painter,
                    vp,
                    &mut state.floor_elements,
                    &mut state.selected_floor_idx,
                    &mut state.active_tool,
                    &mut state.line_draw_start,
                    &mut state.floor_dirty,
                    !state.free_snap_off,
                    can_edit_map && state.blueprint_mode,
                    &state.live_workstations,
                    &state.terminals,
                    p,
                );
            }

            if let Some(fm) = &mut state.flow_map {
                let center_pos = to_screen(fm.center_x, fm.center_y);

                // Filter helpers for optional plant/hall zoom
                let plant_visible = |pcode: &str| -> bool {
                    state.filter_plant.as_deref().map(|fp| fp == pcode).unwrap_or(true)
                };
                let hall_visible = |h: &HallDto| -> bool {
                    plant_visible(&h.plant_code)
                        && state.filter_hall.as_deref().map(|fh| fh == h.code).unwrap_or(true)
                };
                let ws_visible = |w: &WorkstationLiveStatusDto| -> bool {
                    plant_visible(&w.plant_code)
                        && state
                            .filter_hall
                            .as_deref()
                            .map(|fh| w.hall_code.as_deref() == Some(fh))
                            .unwrap_or(true)
                };

                // Status aggregator per Hall & Plant
                let total_running_ops = fm.live_processes.len();
                let mut total_workers: usize = 0;
                for w in &fm.workstations {
                    total_workers += w.active_operators.len();
                }

                // 1) Animated Edges: Plant -> Center
                for pl in &fm.plants {
                    if !plant_visible(&pl.code) {
                        continue;
                    }
                    let p_pos = to_screen(pl.flow_x, pl.flow_y);
                    let agg = aggregate_status_for_plant(&pl.code, &fm.workstations);
                    draw_animated_flow_line(&painter, p_pos, center_pos, &agg, t, 3.0, p);
                }

                // 2) Animated Edges: Hall -> Plant (or Center if plant missing)
                for h in &fm.halls {
                    if !hall_visible(h) {
                        continue;
                    }
                    let h_pos = to_screen(h.flow_x, h.flow_y);
                    let target = fm
                        .plants
                        .iter()
                        .find(|pl| pl.code == h.plant_code)
                        .map(|pl| to_screen(pl.flow_x, pl.flow_y))
                        .unwrap_or(center_pos);
                    let agg = aggregate_status_for_hall(&h.code, &fm.workstations);
                    draw_animated_flow_line(&painter, h_pos, target, &agg, t, 2.4, p);
                }

                // 3) Animated Edges: Workstation -> Hall (or Plant -> Center)
                for ws in &fm.workstations {
                    if !ws_visible(ws) {
                        continue;
                    }
                    let w_pos = to_screen(ws.flow_x, ws.flow_y);
                    let target = ws
                        .hall_code
                        .as_deref()
                        .and_then(|hc| fm.halls.iter().find(|h| h.code == hc))
                        .map(|h| to_screen(h.flow_x, h.flow_y))
                        .or_else(|| {
                            fm.plants
                                .iter()
                                .find(|pl| pl.code == ws.plant_code)
                                .map(|pl| to_screen(pl.flow_x, pl.flow_y))
                        })
                        .unwrap_or(center_pos);

                    let status_key = if ws.state == "RUNNING" && ws.active_operators.len() >= 2 {
                        "TEAM_RUNNING"
                    } else {
                        ws.state.as_str()
                    };
                    draw_animated_flow_line(&painter, w_pos, target, status_key, t, 2.0, p);
                }

                // 4) Central MES HUB node with expanding radar waves
                {
                    let hub_col = if total_running_ops > 0 { p.green } else { p.accent };
                    for wave in 0..3 {
                        let phase = (t * 0.45 + wave as f32 * 0.333).fract();
                        let rad = 32.0 + phase * 34.0;
                        let alpha = (1.0 - phase) * 0.42;
                        painter.circle_stroke(center_pos, rad, egui::Stroke::new(2.0_f32, hub_col.gamma_multiply(alpha)));
                    }
                    let hub_rect = egui::Rect::from_center_size(center_pos, egui::vec2(138.0 * ns, 56.0 * ns));
                    let sense = if state.edit_layout { egui::Sense::click_and_drag() } else { egui::Sense::click() };
                    let hub_resp = ui.interact(hub_rect, ui.id().with("flow_hub_node"), sense);
                    if hub_resp.clicked() {
                        state.selected_node = Some(("CENTER".into(), "MES".into()));
                    }
                    if state.edit_layout && hub_resp.dragged() {
                        let d = hub_resp.drag_delta();
                        fm.center_x = (fm.center_x + (d.x / scale_x).round() as i32).clamp(80, 920);
                        fm.center_y = (fm.center_y + (d.y / scale_y).round() as i32).clamp(45, 455);
                        state.dirty_layout = true;
                    }
                    let is_sel = state.selected_node.as_ref().map(|(k, _)| k == "CENTER").unwrap_or(false);
                    painter.rect_filled(hub_rect, 12.0, p.bg_surface);
                    painter.rect_stroke(hub_rect, 12.0, egui::Stroke::new(if is_sel { 2.8_f32 } else { 2.0_f32 }, hub_col));
                    painter.text(
                        egui::pos2(hub_rect.center().x, hub_rect.top() + 10.0),
                        egui::Align2::CENTER_TOP,
                        "⚙ MES KÖZPONT",
                        egui::FontId::proportional(12.5),
                        p.text_primary,
                    );
                    painter.text(
                        egui::pos2(hub_rect.center().x, hub_rect.top() + 30.0),
                        egui::Align2::CENTER_TOP,
                        format!("▶ {} folyamat | 👥 {} fő", total_running_ops, total_workers),
                        egui::FontId::monospace(10.5),
                        hub_col,
                    );
                }

                // 5) Plant Nodes (Üzemek)
                for pl in &mut fm.plants {
                    if !plant_visible(&pl.code) {
                        continue;
                    }
                    let pos = to_screen(pl.flow_x, pl.flow_y);
                    let agg = aggregate_status_for_plant(&pl.code, &fm.workstations);
                    let (col, pulse) = flow_status_color(&agg, t, p);
                    let active_cnt: usize = fm
                        .live_processes
                        .iter()
                        .filter(|lp| lp.plant_code == pl.code)
                        .count();
                    let worker_cnt: usize = fm
                        .workstations
                        .iter()
                        .filter(|w| w.plant_code == pl.code)
                        .map(|w| w.active_operators.len())
                        .sum();

                    let node_rect = egui::Rect::from_center_size(pos, egui::vec2(142.0 * ns, 48.0 * ns));
                    if agg != "IDLE" {
                        painter.rect_stroke(
                            node_rect.expand(3.0 + pulse * 3.0),
                            10.0,
                            egui::Stroke::new(2.0_f32, col.gamma_multiply(0.35 + pulse * 0.35)),
                        );
                    }
                    let sense = if state.edit_layout { egui::Sense::click_and_drag() } else { egui::Sense::click() };
                    let resp = ui.interact(node_rect, ui.id().with(("flow_plant", &pl.code)), sense);
                    if resp.clicked() {
                        state.selected_node = Some(("PLANT".into(), pl.code.clone()));
                    }
                    if state.edit_layout && resp.dragged() {
                        let d = resp.drag_delta();
                        pl.flow_x = (pl.flow_x + (d.x / scale_x).round() as i32).clamp(75, 925);
                        pl.flow_y = (pl.flow_y + (d.y / scale_y).round() as i32).clamp(40, 460);
                        state.dirty_layout = true;
                    }
                    let is_sel = state.selected_node.as_ref().map(|(k, c)| k == "PLANT" && c == &pl.code).unwrap_or(false);
                    painter.rect_filled(node_rect, 9.0, p.bg_surface);
                    painter.rect_stroke(node_rect, 9.0, egui::Stroke::new(if is_sel { 2.6_f32 } else { 1.6_f32 }, col));
                    painter.circle_filled(egui::pos2(node_rect.left() + 11.0, node_rect.top() + 13.0), 4.5, col);
                    painter.text(
                        egui::pos2(node_rect.left() + 21.0, node_rect.top() + 6.0),
                        egui::Align2::LEFT_TOP,
                        format!("🏭 {}", pl.code),
                        egui::FontId::monospace(11.0),
                        p.text_primary,
                    );
                    painter.text(
                        egui::pos2(node_rect.left() + 8.0, node_rect.top() + 26.0),
                        egui::Align2::LEFT_TOP,
                        format!("▶ {} foly. | 👥 {} fő", active_cnt, worker_cnt),
                        egui::FontId::monospace(10.0),
                        col,
                    );
                }

                // 6) Hall Nodes (Csarnokok)
                for h in &mut fm.halls {
                    if !hall_visible(h) {
                        continue;
                    }
                    let pos = to_screen(h.flow_x, h.flow_y);
                    let agg = aggregate_status_for_hall(&h.code, &fm.workstations);
                    let (col, pulse) = flow_status_color(&agg, t, p);
                    let active_cnt: usize = fm
                        .live_processes
                        .iter()
                        .filter(|lp| lp.hall_code.as_deref() == Some(h.code.as_str()))
                        .count();
                    let worker_cnt: usize = fm
                        .workstations
                        .iter()
                        .filter(|w| w.hall_code.as_deref() == Some(h.code.as_str()))
                        .map(|w| w.active_operators.len())
                        .sum();

                    let node_rect = egui::Rect::from_center_size(pos, egui::vec2(130.0 * ns, 44.0 * ns));
                    if agg != "IDLE" {
                        painter.rect_stroke(
                            node_rect.expand(2.5 + pulse * 2.5),
                            8.0,
                            egui::Stroke::new(1.6_f32, col.gamma_multiply(0.32 + pulse * 0.35)),
                        );
                    }
                    let sense = if state.edit_layout { egui::Sense::click_and_drag() } else { egui::Sense::click() };
                    let resp = ui.interact(node_rect, ui.id().with(("flow_hall", &h.code)), sense);
                    if resp.clicked() {
                        state.selected_node = Some(("HALL".into(), h.code.clone()));
                    }
                    if state.edit_layout && resp.dragged() {
                        let d = resp.drag_delta();
                        h.flow_x = (h.flow_x + (d.x / scale_x).round() as i32).clamp(70, 930);
                        h.flow_y = (h.flow_y + (d.y / scale_y).round() as i32).clamp(40, 460);
                        state.dirty_layout = true;
                    }
                    let is_sel = state.selected_node.as_ref().map(|(k, c)| k == "HALL" && c == &h.code).unwrap_or(false);
                    painter.rect_filled(node_rect, 8.0, p.bg_surface);
                    painter.rect_stroke(node_rect, 8.0, egui::Stroke::new(if is_sel { 2.4_f32 } else { 1.4_f32 }, col));
                    painter.circle_filled(egui::pos2(node_rect.left() + 10.0, node_rect.top() + 12.0), 4.0, col);
                    painter.text(
                        egui::pos2(node_rect.left() + 19.0, node_rect.top() + 6.0),
                        egui::Align2::LEFT_TOP,
                        &h.code,
                        egui::FontId::monospace(10.5),
                        p.text_primary,
                    );
                    painter.text(
                        egui::pos2(node_rect.left() + 8.0, node_rect.top() + 24.0),
                        egui::Align2::LEFT_TOP,
                        format!("▶ {} | 👥 {} fő", active_cnt, worker_cnt),
                        egui::FontId::monospace(10.0),
                        col,
                    );
                }

                // 7) Workstation Nodes (Gépcsoportok / Munkahelyek)
                for ws in &mut fm.workstations {
                    if !ws_visible(ws) {
                        continue;
                    }
                    let pos = to_screen(ws.flow_x, ws.flow_y);
                    let is_team = ws.state == "RUNNING" && ws.active_operators.len() >= 2;
                    let status_key = if is_team { "TEAM_RUNNING" } else { ws.state.as_str() };
                    let (col, pulse) = flow_status_color(status_key, t, p);

                    let node_rect = egui::Rect::from_center_size(pos, egui::vec2(124.0 * ns, 50.0 * ns));
                    if ws.state != "IDLE" {
                        painter.rect_stroke(
                            node_rect.expand(2.5 + pulse * 3.5),
                            8.0,
                            egui::Stroke::new(2.0_f32, col.gamma_multiply(0.35 + pulse * 0.45)),
                        );
                    }
                    let sense = if state.edit_layout { egui::Sense::click_and_drag() } else { egui::Sense::click() };
                    let resp = ui.interact(node_rect, ui.id().with(("flow_ws", &ws.workstation_code)), sense);
                    if resp.clicked() {
                        state.selected_ws_code = Some(ws.workstation_code.clone());
                        state.selected_node = Some(("WORKSTATION".into(), ws.workstation_code.clone()));
                    }
                    if state.edit_layout && resp.dragged() {
                        let d = resp.drag_delta();
                        ws.flow_x = (ws.flow_x + (d.x / scale_x).round() as i32).clamp(65, 935);
                        ws.flow_y = (ws.flow_y + (d.y / scale_y).round() as i32).clamp(35, 465);
                        state.dirty_layout = true;
                    }

                    let is_sel = state.selected_node.as_ref().map(|(k, c)| k == "WORKSTATION" && c == &ws.workstation_code).unwrap_or(false)
                        || state.selected_ws_code.as_deref() == Some(&ws.workstation_code);

                    painter.rect_filled(node_rect, 7.0, p.bg_surface);
                    painter.rect_stroke(
                        node_rect,
                        7.0,
                        egui::Stroke::new(if is_sel { 2.5_f32 } else { 1.4_f32 }, if is_sel { p.accent } else { col }),
                    );
                    if is_team {
                        // Extra gold inner accent to highlight multi-operator collaboration
                        painter.rect_stroke(
                            node_rect.shrink(2.0),
                            5.0,
                            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(250, 204, 21).gamma_multiply(0.65 + pulse * 0.35)),
                        );
                    }

                    let dot_radius = 4.5 + if ws.state != "IDLE" { pulse * 1.6 } else { 0.0 };
                    painter.circle_filled(egui::pos2(node_rect.left() + 10.0, node_rect.top() + 11.0), dot_radius, col);
                    painter.text(
                        egui::pos2(node_rect.left() + 19.0, node_rect.top() + 5.0),
                        egui::Align2::LEFT_TOP,
                        &ws.workstation_code,
                        egui::FontId::monospace(10.5),
                        p.text_primary,
                    );
                    painter.text(
                        egui::pos2(node_rect.left() + 7.0, node_rect.top() + 20.0),
                        egui::Align2::LEFT_TOP,
                        &ws.workstation_name,
                        egui::FontId::proportional(10.0),
                        p.text_secondary,
                    );

                    // Bottom status / operator badge
                    let sub_lbl = if ws.active_operators.is_empty() {
                        if ws.open_tickets_count > 0 {
                            format!("🔧 {} ticket", ws.open_tickets_count)
                        } else {
                            "Szabad".into()
                        }
                    } else {
                        format!(
                            "👥 {} fő | {}",
                            ws.active_operators.len(),
                            ws.active_gyr.as_deref().unwrap_or("")
                        )
                    };
                    painter.text(
                        egui::pos2(node_rect.left() + 7.0, node_rect.top() + 34.0),
                        egui::Align2::LEFT_TOP,
                        sub_lbl,
                        egui::FontId::monospace(9.5),
                        col,
                    );
                }
                if state.dirty_layout {
                    state.live_workstations = fm.workstations.clone();
                }
            } else {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Folyamattérkép betöltése...",
                    egui::FontId::proportional(14.0),
                    p.text_secondary,
                );
            }
            painter.text(
                egui::pos2(rect.right() - 10.0, rect.bottom() - 8.0),
                egui::Align2::RIGHT_BOTTOM,
                format!(
                    "Nagyítás: {}% • Bal gomb húzás: mozgatás",
                    (vp.zoom * 100.0).round() as i32
                ),
                egui::FontId::monospace(10.0),
                p.text_secondary,
            );
        });

        ui.add_space(8.0);

        // === 1/B LIVE PROCESSES MONITOR + NODE DIAGNOSTICS ===
        ui.columns(2, |cols| {
            card_frame(p).show(&mut cols[0], |ui| {
                ui.label(
                    egui::RichText::new("🔴 ÉLŐ FOLYAMATOK & LÉTSZÁM (Ki és hányan dolgoznak rajta)")
                        .strong()
                        .size(12.5)
                        .color(p.accent),
                );
                ui.add_space(6.0);
                let live_list: Vec<LiveProcessItemDto> = state
                    .flow_map
                    .as_ref()
                    .map(|fm| {
                        fm.live_processes
                            .iter()
                            .filter(|lp| {
                                state.filter_plant.as_deref().map(|fp| lp.plant_code == fp).unwrap_or(true)
                                    && state.filter_hall.as_deref().map(|fh| lp.hall_code.as_deref() == Some(fh)).unwrap_or(true)
                            })
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();

                if live_list.is_empty() {
                    ui.label(
                        egui::RichText::new("Jelenleg egyetlen munkafolyamat sem aktív (minden gép várakozik).")
                            .color(p.text_secondary),
                    );
                } else {
                    egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                        for lp in live_list {
                            let status_key = if lp.status == "RUNNING" && lp.workers_count >= 2 {
                                "TEAM_RUNNING"
                            } else {
                                lp.status.as_str()
                            };
                            let (col, _) = flow_status_color(status_key, ui.input(|i| i.time) as f32, p);
                            let elapsed = (Utc::now() - lp.started_at).num_seconds().max(0);
                            card_frame(p).show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(col, egui::RichText::new(format!("● {}", lp.status)).strong().monospace());
                                    ui.label(egui::RichText::new(format!("GYR {} | {}", lp.gyr_number, lp.item_code)).strong());
                                    ui.label(format!("Op {}: {}", lp.op_number, lp.op_name));
                                    ui.colored_label(
                                        if lp.workers_count >= 2 { egui::Color32::from_rgb(6, 182, 212) } else { p.green },
                                        egui::RichText::new(format!("👥 {} fő dolgozik rajta", lp.workers_count)).strong().monospace(),
                                    );
                                    ui.label(egui::RichText::new(format!("⏱ {}", format_duration(elapsed))).monospace().color(p.accent));
                                });
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Üzem: {} | Csarnok: {} | Gép: {} ({}) | Kész: {:.0} | Nyitott: {:.0}",
                                        lp.plant_code,
                                        lp.hall_name.as_deref().unwrap_or("-"),
                                        lp.workstation_code,
                                        lp.workstation_name,
                                        lp.good_qty,
                                        lp.open_qty
                                    ))
                                    .size(11.5)
                                    .color(p.text_secondary),
                                );
                                ui.label(
                                    egui::RichText::new(format!("Kollégák: {}", lp.workers.join(", ")))
                                        .size(11.5)
                                        .strong(),
                                );
                                if let Some(dt) = &lp.downtime_reason {
                                    ui.colored_label(p.red, format!("⚠ Aktív állásidő: {dt}"));
                                }
                            });
                            ui.add_space(4.0);
                        }
                    });
                }
            });

            card_frame(p).show(&mut cols[1], |ui| {
                ui.label(
                    egui::RichText::new("KIJELÖLT EGYSÉG DIAGNOSZTIKA")
                        .strong()
                        .size(12.5)
                        .color(p.text_secondary),
                );
                ui.add_space(6.0);
                let sel_kind_code = state.selected_node.clone().unwrap_or_else(|| {
                    (
                        "WORKSTATION".into(),
                        state.selected_ws_code.clone().unwrap_or_default(),
                    )
                });
                match sel_kind_code.0.as_str() {
                    "PLANT" => {
                        if let Some(fm) = &state.flow_map {
                            if let Some(pl) = fm.plants.iter().find(|x| x.code == sel_kind_code.1) {
                                let ws_in: Vec<_> = fm.workstations.iter().filter(|w| w.plant_code == pl.code).collect();
                                let ops_in = fm.live_processes.iter().filter(|lp| lp.plant_code == pl.code).count();
                                let workers_in: usize = ws_in.iter().map(|w| w.active_operators.len()).sum();
                                ui.label(egui::RichText::new(format!("🏭 {} — {}", pl.code, pl.name)).strong().size(15.0));
                                ui.separator();
                                ui.label(format!("Gépek száma: {} db", ws_in.len()));
                                ui.label(format!("Futó folyamatok: {} db  |  Aktív létszám: {} fő", ops_in, workers_in));
                                ui.label(format!("Térkép koordináta: ({}, {})", pl.flow_x, pl.flow_y));
                            }
                        }
                    }
                    "HALL" => {
                        if let Some(fm) = &state.flow_map {
                            if let Some(h) = fm.halls.iter().find(|x| x.code == sel_kind_code.1) {
                                let ws_in: Vec<_> = fm.workstations.iter().filter(|w| w.hall_code.as_deref() == Some(h.code.as_str())).collect();
                                let ops_in = fm.live_processes.iter().filter(|lp| lp.hall_code.as_deref() == Some(h.code.as_str())).count();
                                let workers_in: usize = ws_in.iter().map(|w| w.active_operators.len()).sum();
                                ui.label(egui::RichText::new(format!("🏢 {} — {}", h.code, h.name)).strong().size(15.0));
                                ui.separator();
                                ui.label(format!("Üzem: {}  |  Gépek: {} db", h.plant_code, ws_in.len()));
                                ui.label(format!("Futó folyamatok: {} db  |  Aktív létszám: {} fő", ops_in, workers_in));
                                ui.label(format!("Térkép koordináta: ({}, {})", h.flow_x, h.flow_y));
                            }
                        }
                    }
                    "CENTER" => {
                        if let Some(fm) = &state.flow_map {
                            ui.label(egui::RichText::new("⚙ MES KÖZPONTI SZERVER").strong().size(15.0));
                            ui.separator();
                            ui.label(format!("Üzemek: {} | Csarnokok: {} | Munkahelyek: {}", fm.plants.len(), fm.halls.len(), fm.workstations.len()));
                            ui.label(format!("Aktív folyamatok összesen: {} db", fm.live_processes.len()));
                            ui.label(format!("Helyi hálózati (LAN) URL-ek: {}", fm.lan_urls.join(", ")));
                        }
                    }
                    _ => {
                        let sel_ws = state
                            .selected_ws_code
                            .as_ref()
                            .and_then(|c| state.live_workstations.iter().find(|w| &w.workstation_code == c))
                            .or_else(|| state.live_workstations.first());

                        if let Some(ws) = sel_ws {
                            let st_col = match ws.state.as_str() {
                                "RUNNING" => p.green,
                                "SETUP" => p.amber,
                                "DOWNTIME" | "ERROR" => p.red,
                                _ => p.slate,
                            };
                            let st_hu = match ws.state.as_str() {
                                "RUNNING" => "FOLYAMATBAN",
                                "SETUP" => "ÁTSZERELÉS",
                                "DOWNTIME" => "ÁLLÁSIDŐ",
                                "ERROR" => "GÉPHIBA",
                                _ => "SZABAD",
                            };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("{} — {}", ws.workstation_code, ws.workstation_name)).strong().size(15.0));
                                ui.colored_label(st_col, egui::RichText::new(format!("[{st_hu}]")).strong().monospace());
                            });
                            ui.separator();
                            ui.label(format!("Üzem: {}  |  Csarnok: {}", ws.plant_code, ws.hall_code.as_deref().unwrap_or("-")));
                            ui.label(format!(
                                "Aktív operátor(ok) ({} fő): {}",
                                ws.active_operators.len(),
                                if ws.active_operators.is_empty() { "-".into() } else { ws.active_operators.join(", ") }
                            ));
                            ui.label(format!(
                                "Futó GYR / Művelet: {} {}",
                                ws.active_gyr.as_deref().unwrap_or("-"),
                                ws.active_op_name.as_deref().unwrap_or("")
                            ));
                            if let Some(dt) = &ws.downtime_reason {
                                ui.colored_label(p.red, format!("Aktív állásidő: {dt}"));
                            }
                            ui.label(format!(
                                "Csatlakozott kliens terminálok: {} db  |  Nyitott hibabejelentések: {} db",
                                ws.connected_clients, ws.open_tickets_count
                            ));
                            ui.label(
                                egui::RichText::new(format!("Napi OEE becslés: {:.1}%  |  Pozíció: ({}, {})", ws.daily_oee, ws.flow_x, ws.flow_y))
                                    .monospace()
                                    .strong()
                                    .color(p.accent),
                            );
                        } else {
                            ui.label("Nincs gépcsoport adat.");
                        }
                    }
                }
            });
        });

        ui.add_space(8.0);

        // === 1/C. SHIFT LEAD PLANT SUPERVISION (WORKERS, ACTIVE & REPORTED JOBS) ===
        if let Some(sup) = state.plant_supervision.clone() {
            card_frame(p).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let scope_lbl = match (&sup.plant_code, &sup.plant_name) {
                        (Some(c), Some(n)) => format!("{c} — {n}"),
                        (Some(c), None) => c.clone(),
                        _ => "Minden üzem (Teljes nézet)".into(),
                    };
                    ui.label(
                        egui::RichText::new(format!("👷 ÜZEMI FELÜGYELET (Műszakvezető & Admin) | Hatókör: {scope_lbl}"))
                            .strong()
                            .size(13.0)
                            .color(p.accent),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut state.sup_search).hint_text("Keresés név, GYR, gép..."));
                    });
                });

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut state.sup_subtab, 0, format!("👥 Üzem dolgozói ({} fő)", sup.workers.len()));
                    ui.selectable_value(&mut state.sup_subtab, 1, format!("▶ Épp felvett aktív munkák ({} db)", sup.active_jobs.len()));
                    ui.selectable_value(&mut state.sup_subtab, 2, format!("✓ Lejelentett munkák naplója ({} db)", sup.reported_jobs.len()));
                    ui.selectable_value(&mut state.sup_subtab, 3, format!("📋 Napi Feladatterv (Opc.) ({} db)", state.daily_tasks.len()));
                });
                ui.separator();

                let q = state.sup_search.trim().to_lowercase();
                match state.sup_subtab {
                    0 => {
                        egui::ScrollArea::horizontal().id_salt("sup_workers_h").show(ui, |ui| {
                            egui::ScrollArea::vertical().id_salt("sup_workers_v").max_height(240.0).show(ui, |ui| {
                                egui::Grid::new("sup_workers_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                                    let cw = resizable_table_header(
                                        ui,
                                        "sup_workers_grid",
                                        &[
                                            ("Kód", 85.0),
                                            ("Név", 150.0),
                                            ("Szerepkör", 90.0),
                                            ("Üzem", 85.0),
                                            ("OLM Jelenlét", 115.0),
                                            ("Gép / Csarnok", 140.0),
                                            ("Aktív munkák", 170.0),
                                            ("Lejel.", 60.0),
                                            ("Jó db", 70.0),
                                            ("Selejt", 65.0),
                                            ("Produktív", 90.0),
                                            ("Állásidő", 85.0),
                                            ("Anom.", 60.0),
                                        ],
                                        p,
                                    );
                                    for w in &sup.workers {
                                        if !q.is_empty()
                                            && !w.code.to_lowercase().contains(&q)
                                            && !w.full_name.to_lowercase().contains(&q)
                                            && !w.current_workstation.as_deref().unwrap_or("").to_lowercase().contains(&q)
                                        {
                                            continue;
                                        }
                                        col_cell(ui, cw[0], |ui| {
                                            ui.label(egui::RichText::new(&w.code).monospace().strong().color(p.accent));
                                        });
                                        col_cell(ui, cw[1], |ui| {
                                            ui.label(&w.full_name);
                                        });
                                        col_cell(ui, cw[2], |ui| {
                                            ui.label(&w.role_code);
                                        });
                                        col_cell(ui, cw[3], |ui| {
                                            ui.label(egui::RichText::new(w.default_plant_code.as_deref().unwrap_or("-")).monospace());
                                        });
                                        col_cell(ui, cw[4], |ui| {
                                            if w.olm_clocked_in {
                                                let dur = w.olm_clock_in_at.map(|c| format_duration((Utc::now() - c).num_seconds().max(0))).unwrap_or_default();
                                                ui.colored_label(p.green, format!("Belépve ({dur})"));
                                            } else {
                                                ui.colored_label(p.text_secondary, "Kint");
                                            }
                                        });
                                        col_cell(ui, cw[5], |ui| {
                                            ui.label(format!(
                                                "{} / {}",
                                                w.current_workstation.as_deref().unwrap_or("-"),
                                                w.current_hall.as_deref().unwrap_or("-")
                                            ));
                                        });
                                        col_cell(ui, cw[6], |ui| {
                                            ui.label(if w.active_jobs_summary.is_empty() {
                                                "-".into()
                                            } else {
                                                w.active_jobs_summary.join(" | ")
                                            });
                                        });
                                        col_cell(ui, cw[7], |ui| {
                                            ui.label(egui::RichText::new(w.reports_count.to_string()).monospace());
                                        });
                                        col_cell(ui, cw[8], |ui| {
                                            ui.label(egui::RichText::new(format!("{:.0}", w.good_qty)).monospace().strong());
                                        });
                                        col_cell(ui, cw[9], |ui| {
                                            ui.label(egui::RichText::new(format!("{:.0}", w.scrap_qty)).monospace().color(if w.scrap_qty > 0.0 { p.red } else { p.text_secondary }));
                                        });
                                        col_cell(ui, cw[10], |ui| {
                                            ui.label(egui::RichText::new(format_duration(w.productive_sec)).monospace());
                                        });
                                        col_cell(ui, cw[11], |ui| {
                                            ui.label(egui::RichText::new(format_duration(w.downtime_sec)).monospace().color(p.amber));
                                        });
                                        col_cell(ui, cw[12], |ui| {
                                            ui.label(egui::RichText::new(w.anomalies_count.to_string()).monospace().color(if w.anomalies_count > 0 { p.red } else { p.text_secondary }));
                                        });
                                        ui.end_row();
                                    }
                                });
                            });
                        });
                    }
                    1 => {
                        if sup.active_jobs.is_empty() {
                            ui.label("Ebben az üzemben jelenleg nincs nyitott felvett munka.");
                        } else {
                            egui::ScrollArea::horizontal().id_salt("sup_active_h").show(ui, |ui| {
                                egui::ScrollArea::vertical().id_salt("sup_active_v").max_height(240.0).show(ui, |ui| {
                                    egui::Grid::new("sup_active_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                                        let cw = resizable_table_header(
                                            ui,
                                            "sup_active_grid",
                                            &[
                                                ("GYR", 95.0),
                                                ("Termék", 190.0),
                                                ("Művelet", 140.0),
                                                ("Üzem / Gép", 95.0),
                                                ("Dolgozó", 145.0),
                                                ("Állapot", 95.0),
                                                ("Időtartam", 85.0),
                                                ("Kész / Nyitott", 95.0),
                                                ("Állás oka", 150.0),
                                            ],
                                            p,
                                        );
                                        for aj in &sup.active_jobs {
                                            let op_full = aj
                                                .crew
                                                .iter()
                                                .find(|c| c.operator_id == aj.operator_id)
                                                .map(|c| c.operator_name.as_str())
                                                .unwrap_or(&aj.operator_code);
                                            if !q.is_empty()
                                                && !aj.gyr_number.to_lowercase().contains(&q)
                                                && !aj.operator_code.to_lowercase().contains(&q)
                                                && !op_full.to_lowercase().contains(&q)
                                                && !aj.workstation_code.to_lowercase().contains(&q)
                                            {
                                                continue;
                                            }
                                            let col = match aj.status.as_str() {
                                                "RUNNING" => p.green,
                                                "SETUP" => p.amber,
                                                "DOWNTIME" => p.red,
                                                _ => p.slate,
                                            };
                                            let el = ((Utc::now() - aj.started_at).num_seconds() - aj.paused_seconds).max(0);
                                            col_cell(ui, cw[0], |ui| {
                                                ui.label(egui::RichText::new(&aj.gyr_number).monospace().strong());
                                            });
                                            col_cell(ui, cw[1], |ui| {
                                                ui.label(format!("{} ({})", aj.item_code, aj.item_name));
                                            });
                                            col_cell(ui, cw[2], |ui| {
                                                ui.label(format!("{} {}", aj.op_number, aj.op_name));
                                            });
                                            col_cell(ui, cw[3], |ui| {
                                                ui.label(egui::RichText::new(&aj.workstation_code).monospace());
                                            });
                                            col_cell(ui, cw[4], |ui| {
                                                ui.label(format!("{} ({})", aj.operator_code, op_full));
                                            });
                                            let st_hu = match aj.status.as_str() {
                                                "RUNNING" => "Folyamatban",
                                                "SETUP" => "Átszerelés",
                                                "DOWNTIME" => "Állásidő",
                                                _ => "Szabad",
                                            };
                                            col_cell(ui, cw[5], |ui| {
                                                ui.colored_label(col, egui::RichText::new(st_hu).strong());
                                            });
                                            col_cell(ui, cw[6], |ui| {
                                                ui.label(egui::RichText::new(format_duration(el)).monospace());
                                            });
                                            col_cell(ui, cw[7], |ui| {
                                                ui.label(egui::RichText::new(format!("{:.0} / {:.0}", aj.completed_qty, aj.open_qty)).monospace());
                                            });
                                            col_cell(ui, cw[8], |ui| {
                                                ui.label(aj.active_downtime_reason.as_deref().unwrap_or("-"));
                                            });
                                            ui.end_row();
                                        }
                                    });
                                });
                            });
                        }
                    }
                    2 => {
                        if sup.reported_jobs.is_empty() {
                            ui.label("Ebben az üzemben még nincs lejelentett munka.");
                        } else {
                            egui::ScrollArea::horizontal().id_salt("sup_rep_h").show(ui, |ui| {
                                egui::ScrollArea::vertical().id_salt("sup_rep_v").max_height(240.0).show(ui, |ui| {
                                    egui::Grid::new("sup_rep_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                                        let cw = resizable_table_header(
                                            ui,
                                            "sup_rep_grid",
                                            &[
                                                ("Időpont", 120.0),
                                                ("Dolgozó", 145.0),
                                                ("GYR", 90.0),
                                                ("Termék", 180.0),
                                                ("Művelet", 135.0),
                                                ("Üzem / Csarnok", 130.0),
                                                ("Jó db", 65.0),
                                                ("Selejt", 65.0),
                                                ("Nettó idő", 85.0),
                                                ("Típus", 80.0),
                                                ("Megjegyzés", 170.0),
                                            ],
                                            p,
                                        );
                                        for rj in &sup.reported_jobs {
                                            if !q.is_empty()
                                                && !rj.gyr_number.to_lowercase().contains(&q)
                                                && !rj.operator_name.to_lowercase().contains(&q)
                                                && !rj.workstation_code.to_lowercase().contains(&q)
                                            {
                                                continue;
                                            }
                                            col_cell(ui, cw[0], |ui| {
                                                ui.label(egui::RichText::new(rj.reported_at.format("%m-%d %H:%M:%S").to_string()).monospace().size(11.0));
                                            });
                                            col_cell(ui, cw[1], |ui| {
                                                ui.label(format!("{} ({})", rj.operator_code, rj.operator_name));
                                            });
                                            col_cell(ui, cw[2], |ui| {
                                                ui.label(egui::RichText::new(&rj.gyr_number).monospace().strong());
                                            });
                                            col_cell(ui, cw[3], |ui| {
                                                ui.label(format!("{} ({})", rj.item_code, rj.item_name));
                                            });
                                            col_cell(ui, cw[4], |ui| {
                                                ui.label(format!("{} {}", rj.op_number, rj.op_name));
                                            });
                                            col_cell(ui, cw[5], |ui| {
                                                ui.label(format!("{} / {}", rj.workstation_code, rj.hall_code.as_deref().unwrap_or("-")));
                                            });
                                            col_cell(ui, cw[6], |ui| {
                                                ui.label(egui::RichText::new(format!("{:.0}", rj.good_qty)).monospace().strong().color(p.green));
                                            });
                                            col_cell(ui, cw[7], |ui| {
                                                ui.label(egui::RichText::new(format!("{:.0}", rj.scrap_qty)).monospace().color(if rj.scrap_qty > 0.0 { p.red } else { p.text_secondary }));
                                            });
                                            col_cell(ui, cw[8], |ui| {
                                                ui.label(egui::RichText::new(format_duration(rj.net_duration_seconds)).monospace());
                                            });
                                            col_cell(ui, cw[9], |ui| {
                                                ui.label(egui::RichText::new(&rj.report_type).monospace().size(11.0));
                                            });
                                            col_cell(ui, cw[10], |ui| {
                                                ui.label(rj.notes.as_deref().unwrap_or("-"));
                                            });
                                            ui.end_row();
                                        }
                                    });
                                });
                            });
                        }
                    }
                    _ => {
                        // === OPCIONÁLIS NAPI MŰSZAKVEZETŐI FELADATTERV ===
                        ui.horizontal_wrapped(|ui| {
                            let mut en = state.daily_tasks_enabled;
                            if ui.checkbox(&mut en, "Napi feladatterv megjelenítése a dolgozói terminálokon (opcionális)").changed() {
                                let _ = api.post::<_, serde_json::Value>("/api/v1/mes/daily-tasks/toggle-enabled", &json!({ "enabled": en }));
                                let _ = state.refresh(api);
                            }
                            ui.label(egui::RichText::new("  |  Ha nincs feladat kiosztva, a dolgozó továbbra is szabadon vehet fel munkát.").size(11.0).color(p.text_secondary));
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Dátum:");
                            ui.add_sized([92.0, 22.0], egui::TextEdit::singleline(&mut state.dt_date));
                            if ui.small_button("Ma").clicked() {
                                state.dt_date = Local::now().format("%Y-%m-%d").to_string();
                                let _ = state.refresh(api);
                            }

                            if state.dt_operator_id == 0 {
                                if let Some(first_w) = sup.workers.first() {
                                    state.dt_operator_id = first_w.operator_id;
                                }
                            }
                            let sel_op_lbl = sup
                                .workers
                                .iter()
                                .find(|w| w.operator_id == state.dt_operator_id)
                                .map(|w| format!("{} — {}", w.code, w.full_name))
                                .unwrap_or_else(|| "Válassz dolgozót".into());
                            ui.label("Dolgozó:");
                            egui::ComboBox::from_id_salt("dt_worker_combo").selected_text(sel_op_lbl).show_ui(ui, |ui| {
                                for w in &sup.workers {
                                    ui.selectable_value(&mut state.dt_operator_id, w.operator_id, format!("{} — {} ({})", w.code, w.full_name, w.default_plant_code.as_deref().unwrap_or("-")));
                                }
                            });

                            let area_ws_codes: std::collections::HashSet<&str> = state
                                .live_workstations
                                .iter()
                                .filter(|w| sup.plant_code.as_deref().map(|pc| w.plant_code == pc).unwrap_or(true))
                                .map(|w| w.workstation_code.as_str())
                                .collect();
                            let filtered_ops: Vec<&OperationQueueDto> = state
                                .area_ops
                                .iter()
                                .filter(|o| area_ws_codes.is_empty() || area_ws_codes.contains(o.workstation_code.as_str()))
                                .collect();

                            let sel_op_txt = state
                                .dt_operation_id
                                .and_then(|oid| state.area_ops.iter().find(|o| o.id == oid))
                                .map(|o| format!("{} / {}. {} ({})", o.gyr_number, o.op_number, o.op_name, o.workstation_code))
                                .unwrap_or_else(|| "(Egyedi / Szöveges feladat)".into());
                            ui.label("Művelet:");
                            egui::ComboBox::from_id_salt("dt_op_combo").selected_text(sel_op_txt).show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.dt_operation_id, None, "(Egyedi / Szöveges feladat)");
                                for o in filtered_ops {
                                    ui.selectable_value(
                                        &mut state.dt_operation_id,
                                        Some(o.id),
                                        format!("{} / {}. {} [{} | Ny:{:.0}]", o.gyr_number, o.op_number, o.op_name, o.workstation_code, o.open_qty),
                                    );
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut state.dt_title).hint_text("Feladat címe (üresen hagyva műveletből jön)"));
                            ui.add_sized([80.0, 22.0], egui::TextEdit::singleline(&mut state.dt_target_qty).hint_text("Cél db (opc.)"));
                            ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut state.dt_notes).hint_text("Műszakvezetői utasítás / megjegyzés..."));
                            if ui.button(egui::RichText::new("➕ Hozzáadás a napi tervhez").strong().color(p.accent)).clicked() && state.dt_operator_id > 0 {
                                let tq = state.dt_target_qty.replace(',', ".").trim().parse::<f64>().ok().filter(|v| *v > 0.0);
                                let req = CreateDailyTaskRequest {
                                    work_date: Some(state.dt_date.clone()),
                                    plant_code: sup.plant_code.clone(),
                                    operator_id: state.dt_operator_id,
                                    operation_id: state.dt_operation_id,
                                    title: if state.dt_title.trim().is_empty() { None } else { Some(state.dt_title.clone()) },
                                    target_qty: tq,
                                    notes: Some(state.dt_notes.clone()),
                                    seq_order: None,
                                };
                                match api.post::<_, DailyOperatorTaskDto>("/api/v1/mes/daily-tasks", &req) {
                                    Ok(_) => {
                                        state.dt_title.clear();
                                        state.dt_target_qty.clear();
                                        state.dt_notes.clear();
                                        let _ = state.refresh(api);
                                        action = DashboardAction::Toast("Napi feladat hozzáadva a tervhez!".into(), false);
                                    }
                                    Err(e) => action = DashboardAction::Toast(e, true),
                                }
                            }
                        });
                        ui.separator();
                        if state.daily_tasks.is_empty() {
                            ui.label("Ehhez a naphoz / területhez még nincs kiosztott napi feladat.");
                        } else {
                            egui::ScrollArea::horizontal().id_salt("sup_daily_h").show(ui, |ui| {
                                egui::ScrollArea::vertical().id_salt("sup_daily_v").max_height(220.0).show(ui, |ui| {
                                    egui::Grid::new("sup_daily_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                                        let cw = resizable_table_header(
                                            ui,
                                            "sup_daily_grid",
                                            &[
                                                ("#", 45.0),
                                                ("Dolgozó", 150.0),
                                                ("Feladat / Művelet", 240.0),
                                                ("Gép/Üzem", 85.0),
                                                ("Cél db", 70.0),
                                                ("Státusz", 105.0),
                                                ("Megjegyzés", 200.0),
                                                ("Műveletek", 160.0),
                                            ],
                                            p,
                                        );
                                        for t in state.daily_tasks.clone() {
                                            if !q.is_empty()
                                                && !t.operator_name.to_lowercase().contains(&q)
                                                && !t.operator_code.to_lowercase().contains(&q)
                                                && !t.title.to_lowercase().contains(&q)
                                            {
                                                continue;
                                            }
                                            col_cell(ui, cw[0], |ui| {
                                                ui.label(egui::RichText::new(format!("#{}", t.seq_order)).monospace().strong());
                                            });
                                            col_cell(ui, cw[1], |ui| {
                                                ui.label(format!("{} ({})", t.operator_code, t.operator_name));
                                            });
                                            col_cell(ui, cw[2], |ui| {
                                                ui.label(egui::RichText::new(&t.title).strong());
                                            });
                                            col_cell(ui, cw[3], |ui| {
                                                ui.label(t.workstation_code.as_deref().unwrap_or(&t.plant_code));
                                            });
                                            col_cell(ui, cw[4], |ui| {
                                                ui.label(t.target_qty.map(|v| format!("{v:.0}")).unwrap_or_else(|| "-".into()));
                                            });
                                            let (scol, slbl) = match t.status.as_str() {
                                                "IN_PROGRESS" => (p.green, "Folyamatban"),
                                                "DONE" => (p.accent, "Kész ✓"),
                                                "SKIPPED" => (p.slate, "Kihagyva"),
                                                _ => (p.amber, "Várakozik"),
                                            };
                                            col_cell(ui, cw[5], |ui| {
                                                ui.colored_label(scol, slbl);
                                            });
                                            col_cell(ui, cw[6], |ui| {
                                                ui.label(&t.notes);
                                            });
                                            col_cell(ui, cw[7], |ui| {
                                                ui.horizontal(|ui| {
                                                    if ui.small_button("▲").clicked() && t.seq_order > 1 {
                                                        let _ = api.patch::<_, serde_json::Value>(&format!("/api/v1/mes/daily-tasks/{}", t.id), &json!({ "seq_order": t.seq_order - 1 }));
                                                        let _ = state.refresh(api);
                                                    }
                                                    if ui.small_button("▼").clicked() {
                                                        let _ = api.patch::<_, serde_json::Value>(&format!("/api/v1/mes/daily-tasks/{}", t.id), &json!({ "seq_order": t.seq_order + 1 }));
                                                        let _ = state.refresh(api);
                                                    }
                                                    if t.status != "DONE" && ui.small_button("✓").clicked() {
                                                        let _ = api.patch::<_, serde_json::Value>(&format!("/api/v1/mes/daily-tasks/{}", t.id), &json!({ "status": "DONE" }));
                                                        let _ = state.refresh(api);
                                                    }
                                                    if ui.small_button("🗑").clicked() {
                                                        let _ = api.delete::<serde_json::Value>(&format!("/api/v1/mes/daily-tasks/{}", t.id));
                                                        let _ = state.refresh(api);
                                                    }
                                                });
                                            });
                                            ui.end_row();
                                        }
                                    });
                                });
                            });
                        }
                    }
                }
            });
            ui.add_space(8.0);
        }

        if !state.low_stock_alerts.is_empty() {
            card_frame(p).show(ui, |ui| {
                let summary: Vec<String> = state
                    .low_stock_alerts
                    .iter()
                    .take(4)
                    .map(|a| format!("{} ({:.0}/{:.0} {})", a.item_code, a.total_free_stock, a.min_stock_qty, a.unit))
                    .collect();
                ui.colored_label(
                    p.red,
                    format!("⚠ ALAPANYAG MINIMUMKÉSZLET ALATT ({} tétel): {}", state.low_stock_alerts.len(), summary.join(" | ")),
                );
            });
            ui.add_space(6.0);
        }

        if let Some(a) = state.analytics.clone() {
            // === 2. OEE GAUGES ===
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("OEE & ÖSSZESÍTETT TERMELÉSI MUTATÓK").strong().size(13.0).color(p.text_secondary));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    draw_semi_gauge(ui, "OEE", a.oee_pct, p.accent, p);
                    draw_semi_gauge(ui, "Rendelkezésre állás", a.availability_pct, p.green, p);
                    draw_semi_gauge(ui, "Teljesítmény", a.performance_pct, p.accent, p);
                    draw_semi_gauge(ui, "Minőség", a.quality_pct, p.green, p);
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("Jó db: {:.0}", a.total_good_qty)).monospace().strong());
                    ui.separator();
                    ui.label(egui::RichText::new(format!("Selejt db: {:.0}", a.total_scrap_qty)).monospace().color(p.red));
                    ui.separator();
                    ui.label(egui::RichText::new(format!("Produktív: {}", format_duration(a.total_productive_sec))).monospace());
                    ui.separator();
                    ui.label(egui::RichText::new(format!("SMED Átszerelés: {}", format_duration(a.total_setup_sec))).monospace().color(p.accent));
                    ui.separator();
                    ui.label(egui::RichText::new(format!("Állásidő: {}", format_duration(a.total_downtime_sec))).monospace().color(p.amber));
                    ui.separator();
                    ui.label(egui::RichText::new(format!("OLM Jelenlét: {}", format_duration(a.total_olm_present_sec))).monospace());
                    ui.separator();
                    ui.label(egui::RichText::new(format!("Igazolatlan idő: {}", format_duration(a.unaccounted_sec))).monospace().color(p.red));
                });
            });

            ui.add_space(8.0);

            // === 3. INDIVIDUAL COLLEAGUE STATISTICS ===
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("KOLLÉGÁK EGYÉNI STATISZTIKÁJA").strong().size(13.0).color(p.accent));
                ui.add_space(6.0);
                egui::ScrollArea::horizontal().id_salt("op_stats_h").show(ui, |ui| {
                    egui::Grid::new("op_stats_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                        let cw = resizable_table_header(
                            ui,
                            "op_stats_grid",
                            &[
                                ("Kód", 80.0),
                                ("Név", 150.0),
                                ("Szerepkör", 90.0),
                                ("Lejel.", 60.0),
                                ("Jó db", 70.0),
                                ("Selejt", 65.0),
                                ("Selejt %", 65.0),
                                ("Produktív", 85.0),
                                ("SMED", 80.0),
                                ("Állásidő", 80.0),
                                ("OLM Jelenlét", 90.0),
                                ("Igazolatlan", 85.0),
                                ("Hatékonyság", 85.0),
                                ("Anomália", 68.0),
                            ],
                            p,
                        );

                        for os in &a.operator_stats {
                            col_cell(ui, cw[0], |ui| {
                                ui.label(egui::RichText::new(&os.operator_code).monospace().strong().color(p.accent));
                            });
                            col_cell(ui, cw[1], |ui| {
                                ui.label(&os.full_name);
                            });
                            col_cell(ui, cw[2], |ui| {
                                ui.label(egui::RichText::new(&os.role_code).size(11.5));
                            });
                            col_cell(ui, cw[3], |ui| {
                                ui.label(egui::RichText::new(os.reports_count.to_string()).monospace());
                            });
                            col_cell(ui, cw[4], |ui| {
                                ui.label(egui::RichText::new(format!("{:.0}", os.good_qty)).monospace().strong());
                            });
                            col_cell(ui, cw[5], |ui| {
                                ui.label(egui::RichText::new(format!("{:.0}", os.scrap_qty)).monospace().color(if os.scrap_qty > 0.0 { p.red } else { p.text_secondary }));
                            });
                            col_cell(ui, cw[6], |ui| {
                                ui.label(egui::RichText::new(format!("{:.1}%", os.scrap_pct)).monospace());
                            });
                            col_cell(ui, cw[7], |ui| {
                                ui.label(egui::RichText::new(format_duration(os.productive_sec)).monospace());
                            });
                            col_cell(ui, cw[8], |ui| {
                                ui.label(egui::RichText::new(format_duration(os.setup_sec)).monospace().color(p.accent));
                            });
                            col_cell(ui, cw[9], |ui| {
                                ui.label(egui::RichText::new(format_duration(os.downtime_sec)).monospace().color(p.amber));
                            });
                            col_cell(ui, cw[10], |ui| {
                                ui.label(egui::RichText::new(format_duration(os.olm_present_sec)).monospace());
                            });
                            col_cell(ui, cw[11], |ui| {
                                ui.label(egui::RichText::new(format_duration(os.unaccounted_sec)).monospace().color(if os.unaccounted_sec > 0 { p.red } else { p.text_secondary }));
                            });
                            col_cell(ui, cw[12], |ui| {
                                ui.label(egui::RichText::new(format!("{:.1}%", os.efficiency_pct)).monospace().strong().color(p.green));
                            });
                            col_cell(ui, cw[13], |ui| {
                                ui.label(egui::RichText::new(os.anomalies_count.to_string()).monospace().color(if os.anomalies_count > 0 { p.red } else { p.text_secondary }));
                            });
                            ui.end_row();
                        }
                    });
                });
            });

            ui.add_space(8.0);

            // === 4. HALL / DEPARTMENT & WORKSTATION STATS ===
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("CSARNOK / RÉSZLEG STATISZTIKÁK").strong().size(12.5).color(p.accent));
                    ui.add_space(4.0);
                    egui::ScrollArea::horizontal().id_salt("hall_stats_h").show(ui, |ui| {
                        egui::Grid::new("hall_stats_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                            let cw = resizable_table_header(
                                ui,
                                "hall_stats_grid",
                                &[
                                    ("Csarnok", 145.0),
                                    ("Üzem", 80.0),
                                    ("Jó db", 60.0),
                                    ("Selejt", 55.0),
                                    ("Produktív", 80.0),
                                    ("Állásidő", 75.0),
                                    ("OEE", 60.0),
                                    ("Aktív", 50.0),
                                    ("Hiba", 50.0),
                                ],
                                p,
                            );
                            for hs in &a.hall_stats {
                                col_cell(ui, cw[0], |ui| {
                                    ui.label(egui::RichText::new(format!("{} ({})", hs.hall_code, hs.hall_name)).size(11.5));
                                });
                                col_cell(ui, cw[1], |ui| {
                                    ui.label(egui::RichText::new(&hs.plant_code).monospace());
                                });
                                col_cell(ui, cw[2], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.0}", hs.good_qty)).monospace().strong());
                                });
                                col_cell(ui, cw[3], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.0}", hs.scrap_qty)).monospace());
                                });
                                col_cell(ui, cw[4], |ui| {
                                    ui.label(egui::RichText::new(format_duration(hs.productive_sec)).monospace());
                                });
                                col_cell(ui, cw[5], |ui| {
                                    ui.label(egui::RichText::new(format_duration(hs.downtime_sec)).monospace().color(p.amber));
                                });
                                col_cell(ui, cw[6], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.1}%", hs.oee_pct)).monospace().strong().color(p.accent));
                                });
                                col_cell(ui, cw[7], |ui| {
                                    ui.label(egui::RichText::new(hs.active_operators_count.to_string()).monospace().color(p.green));
                                });
                                col_cell(ui, cw[8], |ui| {
                                    ui.label(egui::RichText::new(hs.open_tickets_count.to_string()).monospace());
                                });
                                ui.end_row();
                            }
                        });
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("MUNKATERÜLET / ÜZEM STATISZTIKÁK").strong().size(12.5).color(p.accent));
                    ui.add_space(4.0);
                    egui::ScrollArea::horizontal().id_salt("ws_stats_h").show(ui, |ui| {
                        egui::Grid::new("ws_stats_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                            let cw = resizable_table_header(
                                ui,
                                "ws_stats_grid",
                                &[
                                    ("Munkahely", 150.0),
                                    ("Csarnok", 90.0),
                                    ("Jó db", 60.0),
                                    ("Selejt", 55.0),
                                    ("Produktív", 80.0),
                                    ("SMED", 70.0),
                                    ("Állásidő", 75.0),
                                    ("OEE", 60.0),
                                ],
                                p,
                            );
                            for ws in &a.workstation_stats {
                                col_cell(ui, cw[0], |ui| {
                                    ui.label(egui::RichText::new(format!("{} ({})", ws.workstation_code, ws.workstation_name)).size(11.5));
                                });
                                col_cell(ui, cw[1], |ui| {
                                    ui.label(ws.hall_code.as_deref().unwrap_or("-"));
                                });
                                col_cell(ui, cw[2], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.0}", ws.good_qty)).monospace().strong());
                                });
                                col_cell(ui, cw[3], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.0}", ws.scrap_qty)).monospace());
                                });
                                col_cell(ui, cw[4], |ui| {
                                    ui.label(egui::RichText::new(format_duration(ws.productive_sec)).monospace());
                                });
                                col_cell(ui, cw[5], |ui| {
                                    ui.label(egui::RichText::new(format_duration(ws.setup_sec)).monospace().color(p.accent));
                                });
                                col_cell(ui, cw[6], |ui| {
                                    ui.label(egui::RichText::new(format_duration(ws.downtime_sec)).monospace().color(p.amber));
                                });
                                col_cell(ui, cw[7], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.1}%", ws.oee_pct)).monospace().strong().color(p.accent));
                                });
                                ui.end_row();
                            }
                        });
                    });
                });
            });

            ui.add_space(8.0);

            // === 4/B. KAPACITÁS / ÜZEMTERHELTSÉG ÉS DIGITÁLIS MŰSZAKÁTADÁSI NAPLÓ ===
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("⏱ ÜZEMTERHELTSÉG & KAPACITÁS (Heti 40h alap)").strong().size(12.5).color(p.accent));
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("cap_scroll").max_height(210.0).show(ui, |ui| {
                        for cap in &state.capacities {
                            if cap.open_ops_count == 0 && cap.total_load_hours == 0.0 {
                                continue;
                            }
                            let col = if cap.utilization_percent > 100.0 {
                                p.red
                            } else if cap.utilization_percent > 75.0 {
                                p.amber
                            } else {
                                p.green
                            };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("{} — {}", cap.workstation_code, cap.workstation_name)).strong().size(11.5));
                                ui.colored_label(
                                    col,
                                    format!(
                                        "{:.1}h / {:.0}h ({:.0}%) | {} műv.{}",
                                        cap.total_load_hours,
                                        cap.weekly_capacity_hours,
                                        cap.utilization_percent,
                                        cap.open_ops_count,
                                        if cap.urgent_ops_count > 0 { format!(" · ⚡{} sürgős", cap.urgent_ops_count) } else { String::new() }
                                    ),
                                );
                            });
                            let frac = (cap.utilization_percent / 100.0).clamp(0.02, 1.0) as f32;
                            let (bar_r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(360.0), 7.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar_r, 3.0, p.bg_elevated);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(bar_r.min, egui::vec2(bar_r.width() * frac, bar_r.height())),
                                3.0,
                                col,
                            );
                            ui.add_space(3.0);
                        }
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("📋 DIGITÁLIS MŰSZAKÁTADÁSI NAPLÓ (DE → DU → EJ)").strong().size(12.5).color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("ho_shift_combo").selected_text(&state.ho_shift).show_ui(ui, |ui| {
                            for sc in ["DE", "DU", "EJ"] {
                                ui.selectable_value(&mut state.ho_shift, sc.into(), sc);
                            }
                        });
                        ui.add_sized([210.0, 22.0], egui::TextEdit::singleline(&mut state.ho_notes).hint_text("Átadási megjegyzés / fontos infó..."));
                        if ui.button("💾 Műszak átadása").clicked() {
                            let req = CreateShiftHandoverRequest {
                                shift_code: state.ho_shift.clone(),
                                plant_code: state.filter_plant.clone(),
                                notes: state.ho_notes.clone(),
                            };
                            match api.post::<_, ShiftHandoverDto>("/api/v1/mes/shift-handover", &req) {
                                Ok(_) => {
                                    state.ho_notes.clear();
                                    let _ = state.refresh(api);
                                    action = DashboardAction::Toast("Digitális műszakátadási lap rögzítve!".into(), false);
                                }
                                Err(e) => action = DashboardAction::Toast(e, true),
                            }
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("ho_list_scroll").max_height(165.0).show(ui, |ui| {
                        for ho in state.handovers.clone() {
                            let is_pend = ho.status == "PENDING_ACCEPT";
                            ui.horizontal_wrapped(|ui| {
                                pill_badge(
                                    ui,
                                    if is_pend { "ÁTVÉTELRE VÁR" } else { "ÁTVÉVE ✓" },
                                    if is_pend { p.amber } else { p.green },
                                    p,
                                );
                                ui.label(egui::RichText::new(format!("[{}] {} ({})", ho.shift_code, ho.from_operator_name, ho.handed_over_at.format("%m-%d %H:%M"))).strong().size(11.5));
                                if is_pend {
                                    if ui.small_button("✓ Átadás átvétele").clicked() {
                                        if api.post::<_, serde_json::Value>(&format!("/api/v1/mes/shift-handover/{}/accept", ho.id), &json!({})).is_ok() {
                                            let _ = state.refresh(api);
                                            action = DashboardAction::Toast(format!("#{} műszakátadás elfogadva!", ho.id), false);
                                        }
                                    }
                                }
                            });
                            ui.label(egui::RichText::new(&ho.summary_text).size(10.5).color(p.text_secondary));
                            if !ho.notes.trim().is_empty() {
                                ui.label(egui::RichText::new(format!("   Megj.: {}", ho.notes)).size(11.0));
                            }
                            ui.separator();
                        }
                    });
                });
            });

            ui.add_space(8.0);

            // === 5. SELF-LEARNING TAKT TIME PROPOSALS ===
            card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("ÖNTANULÓ TAKTIDŐ (NORMAIDŐ) JAVASLATOK").strong().size(13.0).color(p.accent));
                    ui.label(format!("({} függőben)", a.pending_takt_proposals));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label("Opcionális megjegyzés:");
                        ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut state.decision_note));
                    });
                });
                ui.add_space(6.0);

                if state.takt_proposals.is_empty() {
                    ui.label("Jelenleg nincs taktidő-eltérési javaslat.");
                } else {
                    egui::ScrollArea::horizontal().id_salt("takt_prop_h").show(ui, |ui| {
                        egui::Grid::new("takt_prop_grid").striped(true).spacing([6.0, 6.0]).show(ui, |ui| {
                            let cw = resizable_table_header(
                                ui,
                                "takt_prop_grid",
                                &[
                                    ("Tétel:Művelet", 210.0),
                                    ("Típus", 110.0),
                                    ("Beállított", 90.0),
                                    ("Tanult (Valós)", 100.0),
                                    ("Eltérés", 80.0),
                                    ("Minták", 70.0),
                                    ("Státusz", 120.0),
                                    ("Döntés", 180.0),
                                ],
                                p,
                            );

                            for tp in state.takt_proposals.clone() {
                                col_cell(ui, cw[0], |ui| {
                                    ui.label(egui::RichText::new(format!("{} ({})", tp.operation_template_key, tp.op_name)).monospace());
                                });
                                let kind_hu = match tp.proposal_kind.as_str() {
                                    "UNIT_TAKT" => "Darab taktidő",
                                    "SETUP_TIME" => "Átszerelési idő",
                                    other => other,
                                };
                                col_cell(ui, cw[1], |ui| {
                                    ui.label(kind_hu);
                                });
                                col_cell(ui, cw[2], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.1} mp", tp.configured_sec)).monospace());
                                });
                                col_cell(ui, cw[3], |ui| {
                                    ui.label(egui::RichText::new(format!("{:.1} mp", tp.learned_sec)).monospace().strong());
                                });
                                let dev_col = if tp.deviation_percent < 0.0 { p.green } else { p.amber };
                                col_cell(ui, cw[4], |ui| {
                                    ui.colored_label(dev_col, egui::RichText::new(format!("{:+.1}%", tp.deviation_percent)).monospace().strong());
                                });
                                col_cell(ui, cw[5], |ui| {
                                    ui.label(egui::RichText::new(format!("{} db", tp.sample_count)).monospace());
                                });
                                let (st_col, st_hu) = match tp.status.as_str() {
                                    "PENDING_APPROVAL" => (p.amber, "Jóváhagyásra vár"),
                                    "APPROVED" => (p.green, "Jóváhagyva"),
                                    _ => (p.red, "Elutasítva"),
                                };
                                col_cell(ui, cw[6], |ui| {
                                    ui.colored_label(st_col, st_hu);
                                });

                                col_cell(ui, cw[7], |ui| {
                                    if tp.status == "PENDING_APPROVAL" && can_approve_takt {
                                        ui.horizontal(|ui| {
                                            let b_ok = ui.button(egui::RichText::new("✓ Elfogadás").color(p.green));
                                            if attach_tooltip(b_ok, "Normaidő frissítése", "Elfogadja a tanult normaidőt és frissíti a nyitott műveleteket.", None, tip_mode, p).clicked() {
                                                match api.post::<_, serde_json::Value>(
                                                    &format!("/api/v1/takt/proposals/{}/approve", tp.id),
                                                    &json!({ "note": if state.decision_note.is_empty() { None } else { Some(state.decision_note.clone()) } }),
                                                ) {
                                                    Ok(_) => {
                                                        let _ = state.refresh(api);
                                                        action = DashboardAction::Toast("Taktidő javaslat jóváhagyva!".into(), false);
                                                    }
                                                    Err(e) => action = DashboardAction::Toast(e, true),
                                                }
                                            }
                                            let b_no = ui.button(egui::RichText::new("✕ Elutasítás").color(p.red));
                                            if b_no.clicked() {
                                                match api.post::<_, serde_json::Value>(
                                                    &format!("/api/v1/takt/proposals/{}/reject", tp.id),
                                                    &json!({ "note": if state.decision_note.is_empty() { None } else { Some(state.decision_note.clone()) } }),
                                                ) {
                                                    Ok(_) => {
                                                        let _ = state.refresh(api);
                                                        action = DashboardAction::Toast("Taktidő javaslat elutasítva.".into(), false);
                                                    }
                                                    Err(e) => action = DashboardAction::Toast(e, true),
                                                }
                                            }
                                        });
                                    } else {
                                        ui.label(tp.decided_by.as_deref().unwrap_or("-"));
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                }
            });

            ui.add_space(8.0);

            // === 6. PARETO, SMED, MAINTENANCE & HEATMAP ===
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("ÁLLÁSIDŐ PARETO").strong().size(12.5).color(p.text_secondary));
                    ui.add_space(4.0);
                    let max_dt = a.downtime_pareto.iter().map(|d| d.total_seconds).max().unwrap_or(1).max(1) as f32;
                    for d in &a.downtime_pareto {
                        ui.horizontal(|ui| {
                            ui.add_sized([150.0, 18.0], egui::Label::new(format!("{} - {}", d.reason_code, d.description)));
                            let frac = (d.total_seconds as f32 / max_dt).clamp(0.05, 1.0);
                            let (bar_r, _) = ui.allocate_exact_size(egui::vec2(140.0, 14.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar_r, 3.0, p.bg_elevated);
                            let fill_r = egui::Rect::from_min_size(bar_r.min, egui::vec2(140.0 * frac, 14.0));
                            ui.painter().rect_filled(fill_r, 3.0, p.amber);
                            ui.label(egui::RichText::new(format!("{} ({}x)", format_duration(d.total_seconds), d.count)).monospace().size(11.5));
                        });
                    }
                    if a.downtime_pareto.is_empty() {
                        ui.label("Nincs rögzített állásidő.");
                    }
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("KARBANTARTÁS (MTTR / MTBF) & SMED").strong().size(12.5).color(p.text_secondary));
                    ui.add_space(4.0);
                    for m in &a.maintenance_kpis {
                        ui.label(egui::RichText::new(format!(
                            "• {} | Ticket: {} (Megoldott: {}) | MTTR: {} | MTBF: {}",
                            m.workstation_code,
                            m.ticket_count,
                            m.resolved_count,
                            format_duration(m.avg_mttr_seconds as i64),
                            format_duration(m.avg_mtbf_seconds as i64)
                        )).monospace().size(12.0));
                    }
                    ui.separator();
                    for sm in &a.smed_stats {
                        ui.label(egui::RichText::new(format!(
                            "⚙ SMED {}: {} db átállás | Terv: {:.0}s vs Valós: {:.0}s",
                            sm.workstation_code, sm.setup_count, sm.avg_planned_sec, sm.avg_actual_sec
                        )).monospace().size(12.0));
                    }
                });
            });

            ui.add_space(8.0);
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("24 ÓRÁS MŰSZAK HŐTÉRKÉP (ÓRÁNKÉNTI HATÉKONYSÁG)").strong().size(12.5).color(p.text_secondary));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for cell in &a.hourly_heatmap {
                        let col = if cell.productive_minutes == 0.0 && cell.downtime_minutes == 0.0 {
                            p.bg_elevated
                        } else if cell.efficiency_pct >= 80.0 {
                            p.green.gamma_multiply(0.7)
                        } else if cell.efficiency_pct >= 50.0 {
                            p.amber.gamma_multiply(0.7)
                        } else {
                            p.red.gamma_multiply(0.7)
                        };
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 32.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 4.0, col);
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("{:02}h", cell.hour), egui::FontId::monospace(10.5), p.text_primary);
                        resp.on_hover_text(format!(
                            "{:02}:00 ({}) | Produktív: {:.1} perc | Állás: {:.1} perc | Hatékonyság: {:.1}%",
                            cell.hour, cell.shift_code, cell.productive_minutes, cell.downtime_minutes, cell.efficiency_pct
                        ));
                    }
                });
            });
        }
    });

    action
}

fn draw_semi_gauge(
    ui: &mut egui::Ui,
    label: &str,
    pct: f64,
    color: egui::Color32,
    p: &ThemePalette,
) {
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(128.0, 74.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        let center = egui::pos2(rect.center().x, rect.bottom() - 10.0);
        let radius = 46.0f32;
        let steps = 28;
        let clamped = (pct as f32 / 100.0).clamp(0.0, 1.0);

        let arc_pts = |frac: f32| -> Vec<egui::Pos2> {
            let max_i = ((steps as f32) * frac).round() as usize;
            (0..=max_i)
                .map(|i| {
                    let t = std::f32::consts::PI * (1.0 - (i as f32) / (steps as f32));
                    egui::pos2(center.x + radius * t.cos(), center.y - radius * t.sin())
                })
                .collect()
        };

        let bg_pts = arc_pts(1.0);
        if bg_pts.len() >= 2 {
            painter.add(egui::Shape::line(bg_pts, egui::Stroke::new(8.0_f32, p.bg_elevated)));
        }
        let fg_pts = arc_pts(clamped.max(0.02));
        if fg_pts.len() >= 2 {
            painter.add(egui::Shape::line(fg_pts, egui::Stroke::new(8.0_f32, color)));
        }
        painter.text(
            egui::pos2(center.x, center.y - 16.0),
            egui::Align2::CENTER_CENTER,
            format!("{pct:.1}%"),
            egui::FontId::monospace(15.0),
            p.text_primary,
        );
        ui.label(egui::RichText::new(label).size(11.5).color(p.text_secondary));
    });
}

fn flow_status_color(status: &str, t: f32, p: &ThemePalette) -> (egui::Color32, f32) {
    match status {
        "TEAM_RUNNING" => (
            egui::Color32::from_rgb(6, 182, 212),
            0.5 + 0.5 * (t * 4.2).sin(),
        ),
        "RUNNING" => (p.green, 0.5 + 0.5 * (t * 3.0).sin()),
        "SETUP" => (p.amber, 0.5 + 0.5 * (t * 2.4).sin()),
        "DOWNTIME" | "ERROR" => (p.red, 0.5 + 0.5 * (t * 6.0).sin()),
        _ => (p.slate, 0.0),
    }
}

fn aggregate_status_from_slice<'a>(items: impl Iterator<Item = &'a WorkstationLiveStatusDto>) -> String {
    let mut has_error = false;
    let mut has_dt = false;
    let mut has_setup = false;
    let mut has_team = false;
    let mut has_run = false;
    for w in items {
        match w.state.as_str() {
            "ERROR" => has_error = true,
            "DOWNTIME" => has_dt = true,
            "SETUP" => has_setup = true,
            "RUNNING" => {
                if w.active_operators.len() >= 2 {
                    has_team = true;
                } else {
                    has_run = true;
                }
            }
            _ => {}
        }
    }
    if has_error || has_dt {
        "DOWNTIME".into()
    } else if has_team {
        "TEAM_RUNNING".into()
    } else if has_run {
        "RUNNING".into()
    } else if has_setup {
        "SETUP".into()
    } else {
        "IDLE".into()
    }
}

fn aggregate_status_for_hall(hall_code: &str, all: &[WorkstationLiveStatusDto]) -> String {
    aggregate_status_from_slice(
        all.iter()
            .filter(|w| w.hall_code.as_deref() == Some(hall_code)),
    )
}

fn aggregate_status_for_plant(plant_code: &str, all: &[WorkstationLiveStatusDto]) -> String {
    aggregate_status_from_slice(all.iter().filter(|w| w.plant_code == plant_code))
}

fn draw_animated_flow_line(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    status: &str,
    t: f32,
    base_width: f32,
    p: &ThemePalette,
) {
    let (col, pulse) = flow_status_color(status, t, p);
    let delta = to - from;
    let dist = delta.length();
    if dist < 1.0 {
        return;
    }

    // Slight orthogonal curve offset for visual clarity
    let perp = egui::vec2(-delta.y / dist, delta.x / dist);
    let ctrl = egui::pos2((from.x + to.x) * 0.5, (from.y + to.y) * 0.5) + perp * (dist * 0.08);
    let eval = |u: f32| -> egui::Pos2 {
        let inv = 1.0 - u;
        egui::pos2(
            inv * inv * from.x + 2.0 * inv * u * ctrl.x + u * u * to.x,
            inv * inv * from.y + 2.0 * inv * u * ctrl.y + u * u * to.y,
        )
    };

    let pts: Vec<egui::Pos2> = (0..=18).map(|i| eval(i as f32 / 18.0)).collect();
    if status == "IDLE" {
        painter.add(egui::Shape::line(
            pts,
            egui::Stroke::new((base_width * 0.65).max(1.0_f32), p.border.gamma_multiply(0.45)),
        ));
        return;
    }

    // Glowing active pipeline base
    painter.add(egui::Shape::line(
        pts.clone(),
        egui::Stroke::new(base_width + 2.5, col.gamma_multiply(0.18 + pulse * 0.14)),
    ));
    painter.add(egui::Shape::line(
        pts,
        egui::Stroke::new(base_width, col.gamma_multiply(0.75)),
    ));

    // Flowing light packets towards the center (`from -> to`)
    let (speed, count, dual_gold) = match status {
        "TEAM_RUNNING" => (0.78_f32, 5_usize, true),
        "RUNNING" => (0.52_f32, 4_usize, false),
        "SETUP" => (0.30_f32, 3_usize, false),
        _ => (0.22_f32, 3_usize, false),
    };

    for idx in 0..count {
        let u = (t * speed + (idx as f32) / (count as f32)).fract();
        let pos = eval(u);
        let pkt_col = if dual_gold && idx % 2 == 1 {
            egui::Color32::from_rgb(250, 204, 21)
        } else {
            col
        };
        painter.circle_filled(pos, base_width + 2.2, pkt_col.gamma_multiply(0.35));
        painter.circle_filled(pos, base_width + 0.6, pkt_col);
    }
}
