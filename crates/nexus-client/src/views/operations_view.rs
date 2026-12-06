use crate::api_client::ApiClient;
use crate::table_helper::{col_cell, resizable_table_header};
use crate::theme::{
    attach_tooltip, card_frame, format_duration, hu_olm_attendance_status, hu_ticket_category,
    hu_ticket_priority, hu_ticket_status, hu_tool_status, ThemePalette,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use nexus_core::models::*;
use serde_json::json;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum OpsSubTab {
    #[default]
    Drawings,
    Tickets,
    Inventory,
    Traceability,
    MeoAndTooling,
    OlmAttendance,
}

#[derive(Default)]
pub struct OperationsViewState {
    pub sub_tab: OpsSubTab,
    // Drawings
    pub drawings: Vec<DrawingDto>,
    pub drawing_item_filter: String,
    pub selected_drawing_id: Option<i64>,
    pub loaded_texture: Option<(i64, egui::TextureHandle)>,
    pub zoom: f32,
    pub pan: egui::Vec2,
    pub upload_item_code: String,
    pub upload_version: String,

    // Tickets
    pub tickets: Vec<TicketDto>,

    // Inventory & Negative Stock Rules
    pub lots: Vec<InventoryLotDto>,
    pub items: Vec<ItemDto>,
    pub transfer_lot_id: Option<i64>,
    pub transfer_target_wh: String,
    pub transfer_qty: String,
    pub recv_item_code: String,
    pub recv_wh_code: String,
    pub recv_lot_ref: String,
    pub recv_qty: String,

    // OLM
    pub attendances: Vec<AttendanceDto>,
    pub anomalies: Vec<OlmAnomalyDto>,
    pub anomaly_note: String,

    // LOT Traceability & MEO / Tooling
    pub trace_query: String,
    pub trace_result: Option<LotTraceResultDto>,
    pub fai_records: Vec<FaiRecordDto>,
    pub tooling_items: Vec<ToolingItemDto>,
}

impl OperationsViewState {
    pub fn refresh(&mut self, api: &ApiClient) -> Result<(), String> {
        let q = if self.drawing_item_filter.is_empty() {
            "/api/v1/drawings".to_string()
        } else {
            format!(
                "/api/v1/drawings?item_code={}",
                urlencoding::encode(&self.drawing_item_filter)
            )
        };
        self.drawings = api.get(&q)?;
        self.tickets = api.get("/api/v1/tickets")?;
        self.lots = api.get("/api/v1/inventory/lots")?;
        self.items = api.get("/api/v1/admin/items").unwrap_or_default();
        self.attendances = api.get("/api/v1/olm/attendance").unwrap_or_default();
        self.anomalies = api.get("/api/v1/olm/anomalies").unwrap_or_default();
        self.fai_records = api.get("/api/v1/mes/fai").unwrap_or_default();
        self.tooling_items = api.get("/api/v1/admin/tooling").unwrap_or_default();
        if self.zoom == 0.0 {
            self.zoom = 1.0;
        }
        if self.upload_version.is_empty() {
            self.upload_version = "Rev. A".into();
        }
        if self.transfer_target_wh.is_empty() {
            self.transfer_target_wh = "KG-ATADO".into();
        }
        if self.recv_wh_code.is_empty() {
            self.recv_wh_code = "FOKESZLET".into();
        }
        if self.recv_lot_ref.is_empty() {
            self.recv_lot_ref = "BEV-01".into();
        }
        if self.recv_item_code.is_empty() {
            if let Some(it) = self.items.first() {
                self.recv_item_code = it.code.clone();
            }
        }
        Ok(())
    }

    pub fn load_drawing_texture_safe(
        &mut self,
        ctx: &egui::Context,
        api: &ApiClient,
        drawing: &DrawingDto,
    ) -> Result<(), String> {
        let bytes = api.get_bytes(&format!("/api/v1/drawings/{}/content", drawing.id))?;
        let color_image = if drawing.mime_type.contains("svg") || drawing.file_name.ends_with(".svg") {
            let opt = resvg::usvg::Options::default();
            let tree = resvg::usvg::Tree::from_data(&bytes, &opt)
                .map_err(|e| format!("SVG hiba: {e}"))?;
            let size = tree.size().to_int_size();
            let mut pixmap = resvg_helper::make_pixmap(size.width(), size.height())?;
            resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pixmap.as_mut());
            egui::ColorImage::from_rgba_unmultiplied(
                [size.width() as usize, size.height() as usize],
                pixmap.data(),
            )
        } else {
            let img = image::load_from_memory(&bytes)
                .map_err(|e| format!("Kép dekódolási hiba: {e}"))?
                .to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
        };

        let tex = ctx.load_texture(
            format!("drawing_{}", drawing.id),
            color_image,
            egui::TextureOptions::LINEAR,
        );
        self.loaded_texture = Some((drawing.id, tex));
        self.selected_drawing_id = Some(drawing.id);
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        Ok(())
    }
}

mod resvg_helper {
    pub fn make_pixmap(w: u32, h: u32) -> Result<resvg::tiny_skia::Pixmap, String> {
        resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1))
            .ok_or_else(|| "Pixmap allokációs hiba".to_string())
    }
}

pub enum OpsAction {
    None,
    Toast(String, bool),
}

pub fn render_operations_view(
    ui: &mut egui::Ui,
    state: &mut OperationsViewState,
    api: &ApiClient,
    can_manage_tickets: bool,
    can_olm_manage: bool,
    can_manage_neg_stock: bool,
    tip_mode: bool,
    p: &ThemePalette,
) -> OpsAction {
    let mut action = OpsAction::None;

    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Drawings, "📐 Rajztár");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Tickets, "🔧 Hibabejelentések");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Inventory, "📦 Raktár, LOT & Negatív Készlet");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Traceability, "🔍 Sarzs / LOT Nyomon követés");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::MeoAndTooling, "🧪 MEO & Szerszámok");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::OlmAttendance, "🪪 OLM Jelenlét & Anomáliák");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("⟳ Frissítés").clicked() {
                if let Err(e) = state.refresh(api) {
                    action = OpsAction::Toast(e, true);
                }
            }
        });
    });
    ui.separator();

    egui::ScrollArea::vertical()
        .id_salt("ops_main_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| match state.sub_tab {
        OpsSubTab::Drawings => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Cikkszám szűrő:");
                        ui.add_sized([150.0, 24.0], egui::TextEdit::singleline(&mut state.drawing_item_filter));
                        if ui.button("Keresés").clicked() {
                            let _ = state.refresh(api);
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Feltöltés cikkszám:");
                        ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.upload_item_code));
                        ui.add_sized([60.0, 22.0], egui::TextEdit::singleline(&mut state.upload_version));
                        let b_up = ui.button("⬆ Rajz feltöltése");
                        if attach_tooltip(b_up, "Műszaki rajz feltöltése", "SVG, PNG vagy JPG rajz feltöltése a központi Rajztárba.", None, tip_mode, p).clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Rajzok", &["svg", "png", "jpg", "jpeg"])
                                .pick_file()
                            {
                                if let Ok(bytes) = std::fs::read(&path) {
                                    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("rajz.svg").to_string();
                                    let mime = if fname.ends_with(".svg") { "image/svg+xml" } else if fname.ends_with(".png") { "image/png" } else { "image/jpeg" };
                                    let item = if state.upload_item_code.is_empty() { "FBEDB01000000380A" } else { &state.upload_item_code };
                                    match api.post::<_, serde_json::Value>(
                                        "/api/v1/drawings/upload",
                                        &json!({
                                            "item_code": item,
                                            "version_tag": state.upload_version,
                                            "file_name": fname,
                                            "mime_type": mime,
                                            "content_base64": B64.encode(&bytes),
                                        }),
                                    ) {
                                        Ok(_) => {
                                            let _ = state.refresh(api);
                                            action = OpsAction::Toast("Rajz sikeresen feltöltve!".into(), false);
                                        }
                                        Err(e) => action = OpsAction::Toast(e, true),
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(350.0).show(ui, |ui| {
                        for d in state.drawings.clone() {
                            let sel = state.selected_drawing_id == Some(d.id);
                            if ui
                                .selectable_label(
                                    sel,
                                    format!("{} | {} | {} ({})", d.item_code, d.version_tag, d.file_name, d.uploaded_by),
                                )
                                .clicked()
                            {
                                if let Err(e) = state.load_drawing_texture_safe(ui.ctx(), api, &d) {
                                    action = OpsAction::Toast(e, true);
                                }
                            }
                        }
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("RAJZ NÉZŐ (Zoom / Pan)").strong());
                        if ui.button("➕").clicked() {
                            state.zoom = (state.zoom * 1.25).min(5.0);
                        }
                        if ui.button("➖").clicked() {
                            state.zoom = (state.zoom / 1.25).max(0.25);
                        }
                        if ui.button("1:1 Alap").clicked() {
                            state.zoom = 1.0;
                            state.pan = egui::Vec2::ZERO;
                        }
                        ui.label(egui::RichText::new(format!("{:.0}%", state.zoom * 100.0)).monospace());
                    });
                    let desired = egui::vec2(ui.available_width().max(300.0), 380.0);
                    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::drag());
                    if resp.dragged() {
                        state.pan += resp.drag_delta();
                    }
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 6.0, p.bg_app);

                    if let Some((_, tex)) = &state.loaded_texture {
                        let sz = tex.size_vec2();
                        let fit = (rect.width() / sz.x).min(rect.height() / sz.y) * 0.95;
                        let draw_sz = sz * fit * state.zoom;
                        let img_rect = egui::Rect::from_center_size(rect.center() + state.pan, draw_sz);
                        painter.image(
                            tex.id(),
                            img_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    } else {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Válassz ki egy rajzot a bal oldali listából!",
                            egui::FontId::proportional(13.0),
                            p.text_secondary,
                        );
                    }
                });
            });
        }
        OpsSubTab::Tickets => {
            card_frame(p).show(ui, |ui| {
                egui::ScrollArea::horizontal().id_salt("tickets_hscroll").show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("tickets_vscroll").show(ui, |ui| {
                        egui::Grid::new("tickets_grid").striped(true).spacing([6.0, 6.0]).show(ui, |ui| {
                            let w = resizable_table_header(
                                ui,
                                "tickets_grid",
                                &[
                                    ("ID", 55.0),
                                    ("Cím & Leírás", 260.0),
                                    ("Kategória", 115.0),
                                    ("Prioritás", 130.0),
                                    ("Gépcsoport", 110.0),
                                    ("Státusz", 115.0),
                                    ("MTTR", 80.0),
                                    ("Művelet", 220.0),
                                ],
                                p,
                            );
                            for t in state.tickets.clone() {
                                col_cell(ui, w[0], |ui| {
                                    ui.label(egui::RichText::new(format!("#{}", t.id)).monospace());
                                });
                                col_cell(ui, w[1], |ui| {
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(&t.title).strong());
                                        ui.label(egui::RichText::new(&t.description).size(11.5).color(p.text_secondary));
                                    });
                                });
                                col_cell(ui, w[2], |ui| {
                                    ui.label(hu_ticket_category(&t.category));
                                });
                                col_cell(ui, w[3], |ui| {
                                    let pr_col = if t.priority == "PRODUCTION_STOPPED" { p.red } else if t.priority == "URGENT" { p.amber } else { p.text_primary };
                                    ui.colored_label(pr_col, hu_ticket_priority(&t.priority));
                                });
                                col_cell(ui, w[4], |ui| {
                                    ui.label(t.workstation_code.as_deref().unwrap_or("-"));
                                });
                                col_cell(ui, w[5], |ui| {
                                    ui.label(hu_ticket_status(&t.status));
                                });
                                col_cell(ui, w[6], |ui| {
                                    ui.label(t.mttr_seconds.map(format_duration).unwrap_or_else(|| "-".into()));
                                });
                                col_cell(ui, w[7], |ui| {
                                    if can_manage_tickets {
                                        ui.horizontal(|ui| {
                                            for next_st in ["IN_PROGRESS", "RESOLVED", "CLOSED"] {
                                                if t.status != next_st && ui.button(hu_ticket_status(next_st)).clicked() {
                                                    let _ = api.patch::<_, serde_json::Value>(
                                                        &format!("/api/v1/tickets/{}/status", t.id),
                                                        &json!({ "status": next_st }),
                                                    );
                                                    let _ = state.refresh(api);
                                                }
                                            }
                                        });
                                    } else {
                                        ui.label("-");
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                });
            });
        }
        OpsSubTab::Inventory => {
            egui::ScrollArea::vertical().show(ui, |ui| {
                card_frame(p).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("RAKTÁRBEVÉTELEZÉS:").strong().color(p.accent));
                        ui.add_sized([150.0, 22.0], egui::TextEdit::singleline(&mut state.recv_item_code).hint_text("Tételkód"));
                        ui.add_sized([100.0, 22.0], egui::TextEdit::singleline(&mut state.recv_wh_code).hint_text("Raktár"));
                        ui.add_sized([100.0, 22.0], egui::TextEdit::singleline(&mut state.recv_lot_ref).hint_text("LOT/REF"));
                        ui.add_sized([70.0, 22.0], egui::TextEdit::singleline(&mut state.recv_qty).hint_text("Menny."));
                        if ui.button("➕ Bevételezés").clicked() {
                            let q: f64 = state.recv_qty.replace(',', ".").parse().unwrap_or(0.0);
                            match api.post::<_, serde_json::Value>(
                                "/api/v1/inventory/receive",
                                &json!({
                                    "item_code": state.recv_item_code,
                                    "warehouse_code": state.recv_wh_code,
                                    "lot_ref": state.recv_lot_ref,
                                    "qty": q,
                                }),
                            ) {
                                Ok(_) => {
                                    let _ = state.refresh(api);
                                    action = OpsAction::Toast("Raktárbevételezés rögzítve!".into(), false);
                                }
                                Err(e) => action = OpsAction::Toast(e, true),
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Raktárközi mozgás célraktár:");
                        ui.add_sized([120.0, 24.0], egui::TextEdit::singleline(&mut state.transfer_target_wh));
                        ui.label("Mennyiség:");
                        ui.add_sized([80.0, 24.0], egui::TextEdit::singleline(&mut state.transfer_qty));
                        if let Some(lid) = state.transfer_lot_id {
                            if ui.button(format!("📦 Átmozgatás (LOT #{lid})")).clicked() {
                                let q: f64 = state.transfer_qty.replace(',', ".").parse().unwrap_or(0.0);
                                match api.post::<_, serde_json::Value>(
                                    "/api/v1/inventory/transfer",
                                    &json!({ "lot_id": lid, "target_warehouse": state.transfer_target_wh, "qty": q }),
                                ) {
                                    Ok(_) => {
                                        let _ = state.refresh(api);
                                        action = OpsAction::Toast("Raktárközi mozgás lekönyvelve!".into(), false);
                                    }
                                    Err(e) => action = OpsAction::Toast(e, true),
                                }
                            }
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::horizontal().id_salt("inv_hscroll").show(ui, |ui| {
                        egui::Grid::new("inv_grid").striped(true).spacing([6.0, 6.0]).show(ui, |ui| {
                            let w = resizable_table_header(
                                ui,
                                "inv_grid",
                                &[
                                    ("Kiválaszt", 80.0),
                                    ("Tételkód", 150.0),
                                    ("Megnevezés", 220.0),
                                    ("Raktár", 110.0),
                                    ("LOT/REF", 130.0),
                                    ("Szabad készlet", 120.0),
                                ],
                                p,
                            );
                            for l in &state.lots {
                                let sel = state.transfer_lot_id == Some(l.id);
                                col_cell(ui, w[0], |ui| {
                                    if ui.selectable_label(sel, format!("#{}", l.id)).clicked() {
                                        state.transfer_lot_id = Some(l.id);
                                    }
                                });
                                col_cell(ui, w[1], |ui| {
                                    ui.label(egui::RichText::new(&l.item_code).monospace());
                                });
                                col_cell(ui, w[2], |ui| {
                                    ui.label(l.item_name.as_deref().unwrap_or("-"));
                                });
                                col_cell(ui, w[3], |ui| {
                                    ui.label(egui::RichText::new(&l.warehouse_code).monospace().color(p.accent));
                                });
                                col_cell(ui, w[4], |ui| {
                                    ui.label(egui::RichText::new(&l.lot_ref).monospace());
                                });
                                col_cell(ui, w[5], |ui| {
                                    let q_col = if l.free_qty < 0.0 { p.red } else { p.text_primary };
                                    ui.colored_label(q_col, egui::RichText::new(format!("{:.2}", l.free_qty)).monospace().strong());
                                });
                                ui.end_row();
                            }
                        });
                    });
                });

                ui.add_space(8.0);
                card_frame(p).show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("TERMÉKENKÉNTI NEGATÍV KÉSZLET ENGEDÉLYEZÉSE (Admin / Műszakvezető)")
                            .strong()
                            .size(12.5)
                            .color(p.accent),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::horizontal().id_salt("neg_stock_hscroll").show(ui, |ui| {
                        egui::Grid::new("neg_stock_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                            let w = resizable_table_header(
                                ui,
                                "neg_stock_grid",
                                &[
                                    ("Tételkód", 160.0),
                                    ("Megnevezés", 240.0),
                                    ("Egység", 70.0),
                                    ("Összes készlet", 120.0),
                                    ("Mehet negatívba?", 140.0),
                                ],
                                p,
                            );
                            for it in state.items.clone() {
                                col_cell(ui, w[0], |ui| {
                                    ui.label(egui::RichText::new(&it.code).monospace());
                                });
                                col_cell(ui, w[1], |ui| {
                                    ui.label(&it.name);
                                });
                                col_cell(ui, w[2], |ui| {
                                    ui.label(&it.unit);
                                });
                                col_cell(ui, w[3], |ui| {
                                    let sc = if it.total_free_stock < 0.0 { p.red } else { p.text_primary };
                                    ui.colored_label(sc, egui::RichText::new(format!("{:.2}", it.total_free_stock)).monospace());
                                });
                                col_cell(ui, w[4], |ui| {
                                    let mut allow = it.allow_negative_stock;
                                    let neg_lbl = if allow { "Engedélyezve" } else { "Tiltott" };
                                    ui.add_enabled_ui(can_manage_neg_stock, |ui| {
                                        if ui.checkbox(&mut allow, neg_lbl).changed() {
                                            match api.patch::<_, serde_json::Value>(
                                                &format!("/api/v1/items/{}/negative-stock", urlencoding::encode(&it.code)),
                                                &json!({ "allow_negative_stock": allow }),
                                            ) {
                                                Ok(_) => {
                                                    let _ = state.refresh(api);
                                                    action = OpsAction::Toast(format!("{} negatív készlet módosítva!", it.code), false);
                                                }
                                                Err(e) => action = OpsAction::Toast(e, true),
                                            }
                                        }
                                    });
                                });
                                ui.end_row();
                            }
                        });
                    });
                });
            });
        }
        OpsSubTab::OlmAttendance => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("OLM JELENLÉTI NAPLÓ").strong().size(12.5).color(p.text_secondary));
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for a in state.attendances.clone() {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("{} ({}) [{}]", a.operator_code, a.operator_name, a.shift_code)).strong());
                                let st_col = if a.status == "OPEN" { p.green } else if a.status == "CLOSED_WITH_ANOMALY" { p.red } else { p.text_secondary };
                                ui.colored_label(st_col, hu_olm_attendance_status(&a.status));
                                if a.clock_out_at.is_none() && can_olm_manage {
                                    if ui.button("Kényszerített Kicsekkolás").clicked() {
                                        match api.post::<_, OlmClockOutResponse>(
                                            "/api/v1/olm/clock-out",
                                            &json!({ "operator_id": a.operator_id, "reason": "ADMIN_FORCE_CHECKOUT", "force": true }),
                                        ) {
                                            Ok(r) => {
                                                let _ = state.refresh(api);
                                                action = OpsAction::Toast(r.message, false);
                                            }
                                            Err(e) => action = OpsAction::Toast(e, true),
                                        }
                                    }
                                }
                            });
                            ui.label(egui::RichText::new(format!("  Be: {} | Munkaidő: {}", a.clock_in_at.format("%Y-%m-%d %H:%M"), format_duration(a.total_seconds))).monospace().size(11.5).color(p.text_secondary));
                            ui.separator();
                        }
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("OLM ANOMÁLIÁK (Bennragadt munkák)").strong().size(12.5).color(p.red));
                        ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut state.anomaly_note).hint_text("Megoldási megjegyzés..."));
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for an in state.anomalies.clone() {
                            ui.horizontal(|ui| {
                                let col = if an.resolved { p.green } else { p.red };
                                ui.colored_label(col, format!("{} | {} | Elveszett: {}", an.operator_code, an.anomaly_type, format_duration(an.lost_seconds)));
                                if !an.resolved && can_olm_manage {
                                    if ui.button("✓ Rendezve").clicked() {
                                        let note = if state.anomaly_note.is_empty() { "Vezető által rendezve".into() } else { state.anomaly_note.clone() };
                                        let _ = api.post::<_, serde_json::Value>(
                                            &format!("/api/v1/olm/anomalies/{}/resolve", an.id),
                                            &json!({ "note": note }),
                                        );
                                        let _ = state.refresh(api);
                                    }
                                }
                            });
                            ui.separator();
                        }
                    });
                });
            });
        }

        // === 5. LOT TRACEABILITY ===
        OpsSubTab::Traceability => {
            card_frame(p).show(ui, |ui| {
                ui.label(
                    egui::RichText::new("TELJES SARZS / LOT ÉS GYR VISSZAKÖVETÉS (TRACEABILITY)")
                        .strong()
                        .size(13.0)
                        .color(p.accent),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Keresés (LOT / GYR / Tételkód):");
                    let resp = ui.add_sized([240.0, 24.0], egui::TextEdit::singleline(&mut state.trace_query).hint_text("pl. 11090042 vagy LOT-2026"));
                    if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) || ui.button("🔍 Keresés").clicked())
                        && !state.trace_query.trim().is_empty()
                    {
                        match api.get::<LotTraceResultDto>(&format!("/api/v1/inventory/trace?q={}", urlencoding::encode(state.trace_query.trim()))) {
                            Ok(res) => state.trace_result = Some(res),
                            Err(e) => action = OpsAction::Toast(e, true),
                        }
                    }
                });
                ui.separator();
                if let Some(tr) = &state.trace_result {
                    ui.label(egui::RichText::new(format!("Aktuális készlet találatok ({}):", tr.current_stock.len())).strong().color(p.green));
                    for l in &tr.current_stock {
                        ui.label(format!("  • {} ({}) | Raktár: {} | LOT: {} | Szabad: {:.2}", l.item_code, l.item_name.as_deref().unwrap_or("-"), l.warehouse_code, l.lot_ref, l.free_qty));
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(format!("Anyagmozgási & Gyártási lánc ({} lépés):", tr.forward_and_backward_steps.len())).strong().color(p.accent));
                    egui::ScrollArea::horizontal().id_salt("trace_hscroll").show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("trace_vscroll").max_height(320.0).show(ui, |ui| {
                            egui::Grid::new("trace_steps_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                                let w = resizable_table_header(
                                    ui,
                                    "trace_steps_grid",
                                    &[
                                        ("Időpont", 145.0),
                                        ("Fázis", 110.0),
                                        ("Hivatkozás", 140.0),
                                        ("Cikk", 140.0),
                                        ("Mennyiség", 90.0),
                                        ("Dolgozó", 130.0),
                                        ("Helyszín / Raktár", 150.0),
                                    ],
                                    p,
                                );
                                for st in &tr.forward_and_backward_steps {
                                    col_cell(ui, w[0], |ui| {
                                        ui.label(egui::RichText::new(&st.timestamp).monospace().size(11.0));
                                    });
                                    col_cell(ui, w[1], |ui| {
                                        ui.colored_label(p.accent, &st.stage);
                                    });
                                    col_cell(ui, w[2], |ui| {
                                        ui.label(&st.reference);
                                    });
                                    col_cell(ui, w[3], |ui| {
                                        ui.label(egui::RichText::new(&st.item_code).monospace());
                                    });
                                    col_cell(ui, w[4], |ui| {
                                        ui.label(egui::RichText::new(format!("{:.2}", st.qty)).monospace().strong());
                                    });
                                    col_cell(ui, w[5], |ui| {
                                        ui.label(&st.actor);
                                    });
                                    col_cell(ui, w[6], |ui| {
                                        ui.label(&st.workstation_or_wh);
                                    });
                                    ui.end_row();
                                }
                            });
                        });
                    });
                } else {
                    ui.label("Adj meg egy LOT számot, GYR számot vagy tételkódot a teljes visszakövetéshez.");
                }
            });
        }

        // === 6. MEO FAI & TOOLING CALIBRATION ===
        OpsSubTab::MeoAndTooling => {
            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("🧪 MEO ELSŐ DARAB JÓVÁHAGYÁSOK (FAI)").strong().size(12.5).color(p.accent));
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        for f in &state.fai_records {
                            let col = if f.passed { p.green } else { p.red };
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(col, if f.passed { "✓ MEGFELELT" } else { "✕ HIBÁS" });
                                ui.label(egui::RichText::new(format!(
                                    "GYR {} | {} @ {} | Mért: {} | Ellenőr: {} ({})",
                                    f.gyr_number.as_deref().unwrap_or(&f.gyr_id),
                                    f.op_name.as_deref().unwrap_or("-"),
                                    f.workstation_code,
                                    f.measured_value,
                                    f.inspector_name,
                                    f.inspector_code
                                )).size(11.5));
                            });
                            if let Some(note) = &f.tolerance_note {
                                ui.label(egui::RichText::new(format!("   Megj.: {note}")).size(11.0).color(p.text_secondary));
                            }
                            ui.separator();
                        }
                    });
                });
                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("🛠 SZERSZÁMOK & MÉRŐESZKÖZÖK KALIBRÁCIÓJA").strong().size(12.5).color(p.accent));
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        for tl in &state.tooling_items {
                            let col = if tl.status == "OK" { p.green } else { p.red };
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(col, format!("[{}]", hu_tool_status(&tl.status)));
                                ui.label(egui::RichText::new(format!("{} — {}", tl.tool_code, tl.name)).strong());
                                ui.label(format!(
                                    "Gép: {} | Lejárat: {} | Ciklus: {}/{}",
                                    tl.workstation_code.as_deref().unwrap_or("Mind"),
                                    tl.calibration_due.as_deref().unwrap_or("-"),
                                    tl.current_cycles,
                                    if tl.max_cycles == 0 { "∞".into() } else { tl.max_cycles.to_string() }
                                ));
                            });
                            ui.separator();
                        }
                    });
                });
            });
        }
    });

    action
}
