use crate::api_client::ApiClient;
use crate::table_helper::{col_cell, resizable_table_header};
use crate::theme::{
    attach_tooltip, card_frame, format_duration, hu_olm_attendance_status, hu_ticket_category,
    hu_ticket_priority, hu_ticket_status, hu_tool_status, pill_badge, ThemePalette,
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
    Stocktake,
    Traceability,
    MeoAndTooling,
    OlmAttendance,
}

#[derive(Clone)]
pub struct PdfPreviewInfo {
    pub name: String,
    pub source_label: String,
    pub size_bytes: usize,
    pub estimated_pages: usize,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct OperationsViewState {
    pub sub_tab: OpsSubTab,
    // Drawings (Shared Network Folder + DB Upload)
    pub drawings: Vec<DrawingDto>,
    pub drawing_item_filter: String,
    pub selected_drawing_id: Option<i64>,
    pub loaded_texture: Option<(i64, egui::TextureHandle)>,
    pub pdf_preview: Option<PdfPreviewInfo>,
    pub use_shared_browser: bool,
    pub shared_dir_input: String,
    pub shared_subpath: String,
    pub shared_browse: Option<SharedBrowseResponseDto>,
    pub selected_shared_file: Option<String>,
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

    // Leltározás & Android Zebra Vonalkód Olvasó
    pub stocktakes: Vec<StocktakeSessionDto>,
    pub selected_stocktake_id: Option<i64>,
    pub stocktake_detail: Option<StocktakeDetailDto>,
    pub st_new_title: String,
    pub st_new_wh: String,
    pub st_preload_lots: bool,
    pub st_scan_barcode: String,
    pub st_scan_wh: String,
    pub st_scan_lot: String,
    pub st_scan_qty: String,
    pub st_scan_mode: String, // "ADD" | "SET"

    // OLM
    pub attendances: Vec<AttendanceDto>,
    pub anomalies: Vec<OlmAnomalyDto>,
    pub anomaly_note: String,

    // LOT Traceability & MEO / Tooling / TMK PM & Raktár riasztások / Raklap címke
    pub trace_query: String,
    pub trace_result: Option<LotTraceResultDto>,
    pub fai_records: Vec<FaiRecordDto>,
    pub tooling_items: Vec<ToolingItemDto>,
    pub low_stock_alerts: Vec<LowStockAlertDto>,
    pub pm_schedules: Vec<PmScheduleDto>,
    pub printers: Vec<PrinterDto>,
    pub pallet_printer_id: i64,
    pub pallet_code: String,
    pub pallet_customer: String,
    pub pallet_gyr: String,
    pub pallet_items: String,
    pub pallet_qty: String,
    pub pm_mach: String,
    pub pm_ws: String,
    pub pm_title: String,
    pub pm_itype: String,
    pub pm_ival: String,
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
        if let Ok(sb) = api.get::<SharedBrowseResponseDto>(&format!(
            "/api/v1/drawings/shared-browse?subpath={}&q={}",
            urlencoding::encode(&self.shared_subpath),
            urlencoding::encode(&self.drawing_item_filter),
        )) {
            if self.shared_dir_input.is_empty() {
                self.shared_dir_input = sb.shared_dir.clone();
            }
            self.shared_browse = Some(sb);
        }
        self.tickets = api.get("/api/v1/tickets")?;
        self.lots = api.get("/api/v1/inventory/lots")?;
        self.items = api.get("/api/v1/admin/items").unwrap_or_default();
        self.attendances = api.get("/api/v1/olm/attendance").unwrap_or_default();
        self.anomalies = api.get("/api/v1/olm/anomalies").unwrap_or_default();
        self.fai_records = api.get("/api/v1/mes/fai").unwrap_or_default();
        self.tooling_items = api.get("/api/v1/admin/tooling").unwrap_or_default();
        self.low_stock_alerts = api.get("/api/v1/inventory/alerts").unwrap_or_default();
        self.pm_schedules = api.get("/api/v1/tmk/pm-schedules").unwrap_or_default();
        self.printers = api.get("/api/v1/printers").unwrap_or_default();
        self.stocktakes = api.get("/api/v1/inventory/stocktakes").unwrap_or_default();
        if self.selected_stocktake_id.is_none() {
            if let Some(first) = self.stocktakes.iter().find(|s| s.status == "OPEN").or_else(|| self.stocktakes.first()) {
                self.selected_stocktake_id = Some(first.id);
            }
        }
        if let Some(sid) = self.selected_stocktake_id {
            self.stocktake_detail = api.get(&format!("/api/v1/inventory/stocktakes/{sid}")).ok();
        } else {
            self.stocktake_detail = None;
        }
        if self.st_scan_qty.is_empty() {
            self.st_scan_qty = "1".into();
            self.st_scan_mode = "ADD".into();
            self.st_preload_lots = true;
        }
        if self.pallet_printer_id == 0 {
            if let Some(pr) = self.printers.first() {
                self.pallet_printer_id = pr.id;
            }
        }
        if self.pallet_qty.is_empty() {
            self.pallet_qty = "60".into();
        }
        if self.pm_ws.is_empty() {
            self.pm_ws = "SZS".into();
            self.pm_itype = "DAYS".into();
            self.pm_ival = "7".into();
        }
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

    pub fn refresh_shared_browse(&mut self, api: &ApiClient) -> Result<(), String> {
        let sb: SharedBrowseResponseDto = api.get(&format!(
            "/api/v1/drawings/shared-browse?subpath={}&q={}",
            urlencoding::encode(&self.shared_subpath),
            urlencoding::encode(&self.drawing_item_filter),
        ))?;
        self.shared_dir_input = sb.shared_dir.clone();
        self.shared_browse = Some(sb);
        Ok(())
    }

    pub fn load_shared_file_safe(
        &mut self,
        ctx: &egui::Context,
        api: &ApiClient,
        entry: &SharedDrawingEntryDto,
    ) -> Result<(), String> {
        let bytes = api.get_bytes(&format!(
            "/api/v1/drawings/shared-file?rel_path={}",
            urlencoding::encode(&entry.rel_path)
        ))?;
        self.selected_shared_file = Some(entry.rel_path.clone());
        if entry.ext.eq_ignore_ascii_case("pdf") {
            let pages = count_pdf_pages_approx(&bytes);
            self.loaded_texture = None;
            self.pdf_preview = Some(PdfPreviewInfo {
                name: entry.name.clone(),
                source_label: format!("Szerver megosztás: {}", entry.rel_path),
                size_bytes: bytes.len(),
                estimated_pages: pages,
                bytes,
            });
            return Ok(());
        }
        self.pdf_preview = None;
        let tex = decode_drawing_texture(ctx, &format!("shared_{}", entry.rel_path), &entry.name, &entry.ext, &bytes)?;
        self.loaded_texture = Some((-1, tex));
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        Ok(())
    }

    pub fn load_drawing_texture_safe(
        &mut self,
        ctx: &egui::Context,
        api: &ApiClient,
        drawing: &DrawingDto,
    ) -> Result<(), String> {
        let bytes = api.get_bytes(&format!("/api/v1/drawings/{}/content", drawing.id))?;
        self.selected_drawing_id = Some(drawing.id);
        if drawing.mime_type.contains("pdf") || drawing.file_name.to_lowercase().ends_with(".pdf") {
            let pages = count_pdf_pages_approx(&bytes);
            self.loaded_texture = None;
            self.pdf_preview = Some(PdfPreviewInfo {
                name: drawing.file_name.clone(),
                source_label: format!("Feltöltött rajz ({} · {})", drawing.item_code, drawing.version_tag),
                size_bytes: bytes.len(),
                estimated_pages: pages,
                bytes,
            });
            return Ok(());
        }
        self.pdf_preview = None;
        let tex = decode_drawing_texture(
            ctx,
            &format!("drawing_{}", drawing.id),
            &drawing.file_name,
            &drawing.mime_type,
            &bytes,
        )?;
        self.loaded_texture = Some((drawing.id, tex));
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        Ok(())
    }
}

fn count_pdf_pages_approx(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    let cnt = text.matches("/Type /Page").count().saturating_sub(text.matches("/Type /Pages").count());
    cnt.max(1)
}

fn open_pdf_in_system_viewer(name: &str, bytes: &[u8]) -> Result<String, String> {
    let tmp_dir = std::env::temp_dir().join("nexus_mes_pdf_view");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("Ideiglenes mappa hiba: {e}"))?;
    let safe = name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let out_path = tmp_dir.join(safe);
    std::fs::write(&out_path, bytes).map_err(|e| format!("PDF írási hiba: {e}"))?;
    let p_str = out_path.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &p_str])
            .spawn()
            .map_err(|e| format!("PDF olvasó indítási hiba: {e}"))?;
    }
    Ok(p_str)
}

fn decode_drawing_texture(
    ctx: &egui::Context,
    tex_id: &str,
    file_name: &str,
    mime_or_ext: &str,
    bytes: &[u8],
) -> Result<egui::TextureHandle, String> {
    let color_image = if mime_or_ext.contains("svg") || file_name.to_lowercase().ends_with(".svg") {
        let opt = resvg::usvg::Options::default();
        let tree = resvg::usvg::Tree::from_data(bytes, &opt)
            .map_err(|e| format!("SVG hiba: {e}"))?;
        let size = tree.size().to_int_size();
        let mut pixmap = resvg_helper::make_pixmap(size.width(), size.height())?;
        resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pixmap.as_mut());
        egui::ColorImage::from_rgba_unmultiplied(
            [size.width() as usize, size.height() as usize],
            pixmap.data(),
        )
    } else {
        let img = image::load_from_memory(bytes)
            .map_err(|e| format!("Kép dekódolási hiba: {e}"))?
            .to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
    };
    Ok(ctx.load_texture(tex_id, color_image, egui::TextureOptions::LINEAR))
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
    can_config_shared_drawings: bool,
    tip_mode: bool,
    p: &ThemePalette,
) -> OpsAction {
    let mut action = OpsAction::None;

    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Drawings, "📐 Rajztár");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Tickets, "🔧 Hibabejelentések");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Inventory, "📦 Raktár, LOT & Negatív Készlet");
        ui.selectable_value(&mut state.sub_tab, OpsSubTab::Stocktake, "📱 Leltár & Zebra Olvasó");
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
                    ui.horizontal_wrapped(|ui| {
                        if ui.selectable_label(!state.use_shared_browser, "🗄 Központi Adatbázis Rajzok").clicked() {
                            state.use_shared_browser = false;
                        }
                        if ui.selectable_label(state.use_shared_browser, "📂 Hálózati Megosztott Mappa (PDF)").clicked() {
                            state.use_shared_browser = true;
                            let _ = state.refresh_shared_browse(api);
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Cikkszám / Fájlnév szűrő:");
                        let f_resp = ui.add_sized([155.0, 24.0], egui::TextEdit::singleline(&mut state.drawing_item_filter));
                        if ui.button("Keresés").clicked() || (f_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                            if state.use_shared_browser {
                                let _ = state.refresh_shared_browse(api);
                            } else {
                                let _ = state.refresh(api);
                            }
                        }
                    });
                    ui.separator();

                    if state.use_shared_browser {
                        if can_config_shared_drawings {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new("Szerver megosztás:").size(11.0).color(p.text_secondary));
                                ui.add_sized([200.0, 22.0], egui::TextEdit::singleline(&mut state.shared_dir_input).hint_text(r"pl. \\SZERVER\Rajzok"));
                                if ui.small_button("💾 Ment & Tallóz").clicked() {
                                    match api.put::<_, SharedDrawingsConfigDto>(
                                        "/api/v1/drawings/shared-config",
                                        &json!({ "shared_dir": state.shared_dir_input }),
                                    ) {
                                        Ok(_) => {
                                            let _ = state.refresh_shared_browse(api);
                                            action = OpsAction::Toast("Központi rajzmappa frissítve!".into(), false);
                                        }
                                        Err(e) => action = OpsAction::Toast(e, true),
                                    }
                                }
                            });
                        }
                        if let Some(sb) = state.shared_browse.clone() {
                            ui.horizontal_wrapped(|ui| {
                                pill_badge(
                                    ui,
                                    if sb.configured { "Szerver mappa OK" } else { "Mappa nem elérhető" },
                                    if sb.configured { p.green } else { p.amber },
                                    p,
                                );
                                ui.label(egui::RichText::new(format!("Útvonal: {}/{}", sb.shared_dir, sb.current_subpath)).monospace().size(11.0).color(p.text_secondary));
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("🏠 Gyökér").clicked() {
                                    state.shared_subpath.clear();
                                    let _ = state.refresh_shared_browse(api);
                                }
                                if !state.shared_subpath.is_empty() && ui.small_button("⬅ Feljebb").clicked() {
                                    if let Some((parent, _)) = state.shared_subpath.rsplit_once('/') {
                                        state.shared_subpath = parent.to_string();
                                    } else {
                                        state.shared_subpath.clear();
                                    }
                                    let _ = state.refresh_shared_browse(api);
                                }
                            });
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical().id_salt("shared_dir_scroll").max_height(330.0).show(ui, |ui| {
                                if sb.entries.is_empty() {
                                    ui.label(egui::RichText::new("Üres mappa vagy nincs találat. Helyezd el a PDF/SVG rajzokat a szerver megosztott mappájában!").color(p.text_secondary));
                                } else {
                                    for ent in &sb.entries {
                                        if ent.is_dir {
                                            if ui.selectable_label(false, egui::RichText::new(format!("📁 {}", ent.name)).strong().color(p.amber)).clicked() {
                                                state.shared_subpath = ent.rel_path.clone();
                                                let _ = state.refresh_shared_browse(api);
                                            }
                                        } else {
                                            let sel = state.selected_shared_file.as_deref() == Some(ent.rel_path.as_str());
                                            let icon = if ent.ext == "pdf" { "📄" } else { "🖼" };
                                            let kb = (ent.size_bytes / 1024).max(1);
                                            if ui.selectable_label(sel, format!("{icon} {} ({} KB · {})", ent.name, kb, ent.modified_at)).clicked() {
                                                if let Err(e) = state.load_shared_file_safe(ui.ctx(), api, ent) {
                                                    action = OpsAction::Toast(e, true);
                                                }
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.label("Feltöltés cikkszám:");
                            ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.upload_item_code));
                            ui.add_sized([60.0, 22.0], egui::TextEdit::singleline(&mut state.upload_version));
                            let b_up = ui.button("⬆ Rajz feltöltése");
                            if attach_tooltip(b_up, "Műszaki rajz feltöltése", "PDF, SVG, PNG vagy JPG rajz feltöltése a központi Rajztárba.", None, tip_mode, p).clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Rajzok (PDF, SVG, PNG, JPG)", &["pdf", "svg", "png", "jpg", "jpeg"])
                                    .pick_file()
                                {
                                    if let Ok(bytes) = std::fs::read(&path) {
                                        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("rajz.pdf").to_string();
                                        let low = fname.to_lowercase();
                                        let mime = if low.ends_with(".pdf") {
                                            "application/pdf"
                                        } else if low.ends_with(".svg") {
                                            "image/svg+xml"
                                        } else if low.ends_with(".png") {
                                            "image/png"
                                        } else {
                                            "image/jpeg"
                                        };
                                        let item = if state.upload_item_code.is_empty() { "VSZ-KSZ-600A" } else { &state.upload_item_code };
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
                                                action = OpsAction::Toast("Rajz sikeresen feltöltve a szerverre!".into(), false);
                                            }
                                            Err(e) => action = OpsAction::Toast(e, true),
                                        }
                                    }
                                }
                            }
                        });
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().id_salt("db_drawings_scroll").max_height(350.0).show(ui, |ui| {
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
                    }
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    if let Some(pdf) = state.pdf_preview.clone() {
                        ui.label(egui::RichText::new("📄 KÖZPONTI PDF RAJZ ELŐNÉZET").strong().size(14.0).color(p.accent));
                        ui.separator();
                        ui.label(egui::RichText::new(&pdf.name).strong().size(15.0));
                        ui.label(egui::RichText::new(&pdf.source_label).monospace().size(11.5).color(p.text_secondary));
                        ui.add_space(6.0);
                        ui.label(format!(
                            "Méret: {:.1} KB  |  Becsült oldalszám: {} oldal",
                            pdf.size_bytes as f64 / 1024.0,
                            pdf.estimated_pages
                        ));
                        ui.label(
                            egui::RichText::new("A PDF fájl közvetlenül a központi szerverről érkezik (nincs szükség helyi másolásra a kliens gépre).")
                                .size(11.5)
                                .color(p.green),
                        );
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(egui::RichText::new("📄 PDF Megnyitása (Alapértelmezett Olvasó)").strong().color(p.accent)).clicked() {
                                match open_pdf_in_system_viewer(&pdf.name, &pdf.bytes) {
                                    Ok(_) => action = OpsAction::Toast(format!("{} megnyitva külső PDF olvasóban.", pdf.name), false),
                                    Err(e) => action = OpsAction::Toast(e, true),
                                }
                            }
                            if ui.button("💾 PDF Letöltése...").clicked() {
                                if let Some(path) = rfd::FileDialog::new().set_file_name(&pdf.name).save_file() {
                                    match std::fs::write(&path, &pdf.bytes) {
                                        Ok(_) => action = OpsAction::Toast(format!("Elmentve: {}", path.display()), false),
                                        Err(e) => action = OpsAction::Toast(format!("Mentési hiba: {e}"), true),
                                    }
                                }
                            }
                        });
                    } else {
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
                if !state.low_stock_alerts.is_empty() {
                    card_frame(p).show(ui, |ui| {
                        ui.label(egui::RichText::new("⚠ MINIMUMKÉSZLET ALATTI RIASZTÁSOK").strong().size(12.5).color(p.red));
                        for al in &state.low_stock_alerts {
                            ui.colored_label(
                                p.red,
                                format!(
                                    "  • {} — {}: aktuális {:.1} {} < minimum {:.1} {} (Hiány: {:.1} {})",
                                    al.item_code, al.item_name, al.total_free_stock, al.unit, al.min_stock_qty, al.unit, al.deficit_qty, al.unit
                                ),
                            );
                        }
                    });
                    ui.add_space(6.0);
                }

                card_frame(p).show(ui, |ui| {
                    ui.label(egui::RichText::new("🏷 RAKLAP-ÖSSZESÍTŐ CÍMKE NYOMTATÁS (Csomagoló / Kiszállítás)").strong().size(12.5).color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        let p_lbl = state.printers.iter().find(|pr| pr.id == state.pallet_printer_id).map(|pr| pr.name.clone()).unwrap_or_else(|| "Válassz nyomtatót".into());
                        egui::ComboBox::from_id_salt("pallet_prt_combo").selected_text(p_lbl).show_ui(ui, |ui| {
                            for pr in &state.printers {
                                ui.selectable_value(&mut state.pallet_printer_id, pr.id, format!("{} ({})", pr.name, pr.ip_address));
                            }
                        });
                        ui.add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut state.pallet_code).hint_text("Raklap ID (opc.)"));
                        ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.pallet_customer).hint_text("Vevő / Cél"));
                        ui.add_sized([130.0, 22.0], egui::TextEdit::singleline(&mut state.pallet_gyr).hint_text("GYR-ek (pl. 11090042)"));
                        ui.add_sized([160.0, 22.0], egui::TextEdit::singleline(&mut state.pallet_items).hint_text("Tételek leírása"));
                        ui.add_sized([60.0, 22.0], egui::TextEdit::singleline(&mut state.pallet_qty).hint_text("Össz db"));
                        if ui.button("🖨 Raklapcímke nyomtatása").clicked() && state.pallet_printer_id > 0 {
                            let qty = state.pallet_qty.replace(',', ".").parse::<f64>().unwrap_or(1.0);
                            match api.post::<_, serde_json::Value>(
                                "/api/v1/printers/print-pallet",
                                &PrintPalletLabelRequest {
                                    printer_id: state.pallet_printer_id,
                                    pallet_code: if state.pallet_code.trim().is_empty() { None } else { Some(state.pallet_code.clone()) },
                                    customer_name: if state.pallet_customer.trim().is_empty() { None } else { Some(state.pallet_customer.clone()) },
                                    gyr_numbers: state.pallet_gyr.clone(),
                                    items_summary: state.pallet_items.clone(),
                                    total_qty: qty,
                                    copies: 1,
                                },
                            ) {
                                Ok(v) => {
                                    let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("Kész!").to_string();
                                    let sent = v.get("sent").and_then(|x| x.as_bool()).unwrap_or(false);
                                    action = OpsAction::Toast(msg, !sent);
                                }
                                Err(e) => action = OpsAction::Toast(e, true),
                            }
                        }
                    });
                });
                ui.add_space(6.0);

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
        OpsSubTab::Stocktake => {
            card_frame(p).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("📱 ANDROID ZEBRA VONALKÓD-OLVASÓ & TERMUX KAPCSOLAT").strong().size(12.5).color(p.accent));
                    let web_url = format!("{}/scanner", api.base_url.trim_end_matches('/'));
                    ui.label(egui::RichText::new(format!("Mobil böngésző (Zebra DataWedge): {web_url}")).monospace().color(p.green));
                    ui.label(egui::RichText::new(" | Termux offline Python kliens: android_zebra_termux/nexus_zebra_scanner.py").size(11.5).color(p.text_secondary));
                });
            });
            ui.add_space(6.0);

            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("ÚJ LELTÁR MUNKAMENET INDÍTÁSA").strong().size(12.5).color(p.accent));
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut state.st_new_title).hint_text("pl. Éves Főraktár Leltár"));
                        ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(&mut state.st_new_wh).hint_text("Raktár (üres = mind)"));
                        ui.checkbox(&mut state.st_preload_lots, "Előtöltés készletből");
                        if ui.button(egui::RichText::new("➕ Új Leltár").strong().color(p.green)).clicked() {
                            let title = if state.st_new_title.trim().is_empty() {
                                format!("Leltár {}", chrono::Local::now().format("%Y-%m-%d %H:%M"))
                            } else {
                                state.st_new_title.clone()
                            };
                            match api.post::<_, StocktakeSessionDto>(
                                "/api/v1/inventory/stocktakes",
                                &CreateStocktakeRequest {
                                    title,
                                    warehouse_code: if state.st_new_wh.trim().is_empty() { None } else { Some(state.st_new_wh.clone()) },
                                    notes: None,
                                    preload_lots: state.st_preload_lots,
                                },
                            ) {
                                Ok(sess) => {
                                    state.selected_stocktake_id = Some(sess.id);
                                    state.st_new_title.clear();
                                    let _ = state.refresh(api);
                                    action = OpsAction::Toast(format!("{} leltár létrehozva!", sess.code), false);
                                }
                                Err(e) => action = OpsAction::Toast(e, true),
                            }
                        }
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("LELTÁROK LISTÁJA").strong().size(12.5).color(p.accent));
                    egui::ScrollArea::vertical().id_salt("st_sess_scroll").max_height(110.0).show(ui, |ui| {
                        for s in state.stocktakes.clone() {
                            let sel = state.selected_stocktake_id == Some(s.id);
                            let st_badge = if s.status == "OPEN" { "🟢 NYITOTT" } else { "🔒 LEZÁRT" };
                            let lbl = format!(
                                "{st_badge} {} — {} ({}/{} tétel · {} eltérés)",
                                s.code, s.title, s.counted_items, s.total_items, s.discrepancy_items
                            );
                            if ui.selectable_label(sel, lbl).clicked() {
                                state.selected_stocktake_id = Some(s.id);
                                let _ = state.refresh(api);
                            }
                        }
                    });
                });
            });

            ui.add_space(6.0);
            if let Some(det) = state.stocktake_detail.clone() {
                let s = &det.session;
                card_frame(p).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("📋 {} — {} ({})", s.code, s.title, s.status))
                                .strong()
                                .size(13.5)
                                .color(p.accent),
                        );
                        ui.label(format!("Számlálva: {}/{} | Eltérés: {} db", s.counted_items, s.total_items, s.discrepancy_items));
                        if s.status == "OPEN" {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(egui::RichText::new("🔒 Lezárás & Készletkorrekció").strong().color(p.green)).clicked() {
                                    match api.post::<_, serde_json::Value>(
                                        &format!("/api/v1/inventory/stocktakes/{}/close", s.id),
                                        &CloseStocktakeRequest { apply_adjustments: true },
                                    ) {
                                        Ok(v) => {
                                            let adj = v.get("adjustments_applied").and_then(|x| x.as_i64()).unwrap_or(0);
                                            let _ = state.refresh(api);
                                            action = OpsAction::Toast(format!("Leltár lezárva ({adj} készletkorrekció könyvelve)!"), false);
                                        }
                                        Err(e) => action = OpsAction::Toast(e, true),
                                    }
                                }
                                if ui.button("Lezárás korrekció nélkül").clicked() {
                                    if api.post::<_, serde_json::Value>(&format!("/api/v1/inventory/stocktakes/{}/close", s.id), &CloseStocktakeRequest { apply_adjustments: false }).is_ok() {
                                        let _ = state.refresh(api);
                                        action = OpsAction::Toast("Leltár lezárva korrekció nélkül.".into(), false);
                                    }
                                }
                            });
                        }
                    });

                    if s.status == "OPEN" {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Vonalkód / Tétel / LOT:");
                            let bc_resp = ui.add_sized([200.0, 24.0], egui::TextEdit::singleline(&mut state.st_scan_barcode).hint_text("pl. VSZ-KSZ-600A vagy LOT-2026-01"));
                            ui.add_sized([110.0, 24.0], egui::TextEdit::singleline(&mut state.st_scan_wh).hint_text("Raktár (opc.)"));
                            ui.add_sized([110.0, 24.0], egui::TextEdit::singleline(&mut state.st_scan_lot).hint_text("LOT (opc.)"));
                            ui.add_sized([70.0, 24.0], egui::TextEdit::singleline(&mut state.st_scan_qty).hint_text("Db"));
                            egui::ComboBox::from_id_salt("st_mode_combo").selected_text(&state.st_scan_mode).show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.st_scan_mode, "ADD".into(), "ADD (+db)");
                                ui.selectable_value(&mut state.st_scan_mode, "SET".into(), "SET (=db)");
                            });
                            let enter = bc_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.button("✓ Leltár rögzítése").clicked() || enter {
                                let q = state.st_scan_qty.replace(',', ".").parse::<f64>().unwrap_or(1.0);
                                match api.post::<_, StocktakeItemDto>(
                                    &format!("/api/v1/inventory/stocktakes/{}/scan", s.id),
                                    &ScanStocktakeRequest {
                                        barcode_or_item: state.st_scan_barcode.clone(),
                                        warehouse_code: if state.st_scan_wh.trim().is_empty() { None } else { Some(state.st_scan_wh.clone()) },
                                        lot_ref: if state.st_scan_lot.trim().is_empty() { None } else { Some(state.st_scan_lot.clone()) },
                                        qty: q,
                                        mode: Some(state.st_scan_mode.clone()),
                                        scanner_device: Some("Asztali Terminál".into()),
                                    },
                                ) {
                                    Ok(it) => {
                                        state.st_scan_barcode.clear();
                                        let _ = state.refresh(api);
                                        action = OpsAction::Toast(format!("Számlálva: {} = {:.1} {}", it.item_code, it.counted_qty.unwrap_or(0.0), it.unit), false);
                                    }
                                    Err(e) => action = OpsAction::Toast(e, true),
                                }
                            }
                        });
                    }

                    ui.separator();
                    egui::ScrollArea::horizontal().id_salt("st_items_h").show(ui, |ui| {
                        egui::Grid::new("st_items_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                            let w = resizable_table_header(
                                ui,
                                "st_items_grid",
                                &[
                                    ("Tételkód", 145.0),
                                    ("Megnevezés", 210.0),
                                    ("Raktár", 105.0),
                                    ("LOT", 115.0),
                                    ("Elvárt", 80.0),
                                    ("Számolt", 80.0),
                                    ("Eltérés", 85.0),
                                    ("Eszköz", 125.0),
                                    ("Számlálta", 95.0),
                                ],
                                p,
                            );
                            for it in &det.items {
                                col_cell(ui, w[0], |ui| { ui.label(egui::RichText::new(&it.item_code).monospace().strong()); });
                                col_cell(ui, w[1], |ui| { ui.label(&it.item_name); });
                                col_cell(ui, w[2], |ui| { ui.label(egui::RichText::new(&it.warehouse_code).monospace().color(p.accent)); });
                                col_cell(ui, w[3], |ui| { ui.label(egui::RichText::new(&it.lot_ref).monospace()); });
                                col_cell(ui, w[4], |ui| { ui.label(egui::RichText::new(format!("{:.2}", it.expected_qty)).monospace()); });
                                col_cell(ui, w[5], |ui| {
                                    ui.label(it.counted_qty.map(|v| format!("{v:.2}")).unwrap_or_else(|| "-".into()));
                                });
                                col_cell(ui, w[6], |ui| {
                                    if let Some(var) = it.variance_qty {
                                        let vcol = if var.abs() > 0.01 { p.amber } else { p.green };
                                        ui.colored_label(vcol, egui::RichText::new(format!("{var:+.2}")).monospace().strong());
                                    } else {
                                        ui.label("-");
                                    }
                                });
                                col_cell(ui, w[7], |ui| { ui.label(it.scanner_device.as_deref().unwrap_or("-")); });
                                col_cell(ui, w[8], |ui| { ui.label(it.last_scanned_by.as_deref().unwrap_or("-")); });
                                ui.end_row();
                            }
                        });
                    });
                });
            }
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
            ui.add_space(6.0);
            card_frame(p).show(ui, |ui| {
                ui.label(egui::RichText::new("🔧 TMK ÜTEMEZETT MEGELŐZŐ KARBANTARTÁSI NAPTÁR (PM)").strong().size(12.5).color(p.accent));
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized([95.0, 22.0], egui::TextEdit::singleline(&mut state.pm_mach).hint_text("Gép (pl. SZS-SZ-02)"));
                    ui.add_sized([85.0, 22.0], egui::TextEdit::singleline(&mut state.pm_ws).hint_text("Üzem (SZS)"));
                    ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut state.pm_title).hint_text("Karbantartási feladat"));
                    egui::ComboBox::from_id_salt("pm_type_combo").selected_text(if state.pm_itype == "CYCLES" { "Ciklus (db)" } else { "Naponta (nap)" }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.pm_itype, "DAYS".into(), "Naponta (nap)");
                        ui.selectable_value(&mut state.pm_itype, "CYCLES".into(), "Ciklus (db)");
                    });
                    ui.add_sized([55.0, 22.0], egui::TextEdit::singleline(&mut state.pm_ival).hint_text("Interv."));
                    if ui.button("+ TMK PM terv").clicked() && !state.pm_mach.trim().is_empty() && !state.pm_title.trim().is_empty() {
                        let req = UpsertPmScheduleRequest {
                            machine_code: state.pm_mach.clone(),
                            workstation_code: state.pm_ws.clone(),
                            title: state.pm_title.clone(),
                            interval_type: state.pm_itype.clone(),
                            interval_value: state.pm_ival.parse().unwrap_or(7),
                        };
                        if api.post::<_, PmScheduleDto>("/api/v1/tmk/pm-schedules", &req).is_ok() {
                            state.pm_title.clear();
                            let _ = state.refresh(api);
                            action = OpsAction::Toast("TMK PM terv rögzítve!".into(), false);
                        }
                    }
                });
                ui.separator();
                for pm in state.pm_schedules.clone() {
                    let (st_col, st_lbl) = match pm.due_status.as_str() {
                        "OVERDUE" => (p.red, "ESEDÉKES / LEJÁRT"),
                        "DUE_SOON" => (p.amber, "KÖZELGŐ"),
                        _ => (p.green, "RENDBEN"),
                    };
                    ui.horizontal_wrapped(|ui| {
                        pill_badge(ui, st_lbl, st_col, p);
                        ui.label(egui::RichText::new(format!("{} ({}) — {}", pm.machine_code, pm.workstation_code, pm.title)).strong());
                        let due_info = if pm.interval_type == "CYCLES" {
                            format!("Ciklus: {}/{} (minden {} db)", pm.current_cycles, pm.next_due_cycles, pm.interval_value)
                        } else {
                            format!("Esedékes: {} (minden {} nap)", pm.next_due_date.as_deref().unwrap_or("-"), pm.interval_value)
                        };
                        ui.label(egui::RichText::new(due_info).size(11.5).color(p.text_secondary));
                        if ui.small_button("✓ Elvégezve").clicked() {
                            let _ = api.post::<_, serde_json::Value>(&format!("/api/v1/tmk/pm-schedules/{}/complete", pm.id), &json!({}));
                            let _ = state.refresh(api);
                            action = OpsAction::Toast("Karbantartás elvégezve, következő ciklus ütemezve!".into(), false);
                        }
                        if ui.small_button("🎫 TMK Ticket").clicked() {
                            if let Ok(v) = api.post::<_, serde_json::Value>(&format!("/api/v1/tmk/pm-schedules/{}/spawn-ticket", pm.id), &json!({})) {
                                let _ = state.refresh(api);
                                action = OpsAction::Toast(format!("TMK hibajegy létrehozva (#{})", v.get("ticket_id").and_then(|x| x.as_i64()).unwrap_or(0)), false);
                            }
                        }
                    });
                }
            });
        }
    });

    action
}
