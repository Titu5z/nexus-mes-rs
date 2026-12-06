use crate::theme::{card_frame, pill_badge, ThemePalette};
use nexus_core::models::{FloorMapElementDto, TerminalInfoDto, WorkstationLiveStatusDto};

pub const MAP_ZOOM_MIN: f32 = 0.55;
pub const MAP_ZOOM_MAX: f32 = 2.6;

/// Megosztott térkép-nézőpont (korlátolt nagyítás + eltolás az alaprajz és az élő csomópontok között)
#[derive(Clone, Copy)]
pub struct MapViewport {
    pub rect: egui::Rect,
    pub zoom: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl MapViewport {
    pub fn new(rect: egui::Rect, zoom: f32, pan: [f32; 2]) -> Self {
        let z = zoom.clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX);
        let scale_x = (rect.width() / 1000.0) * z;
        let scale_y = (rect.height() / 500.0) * z;
        let max_px = rect.width() * (z.max(1.0) * 0.72);
        let max_py = rect.height() * (z.max(1.0) * 0.72);
        Self {
            rect,
            zoom: z,
            scale_x,
            scale_y,
            pan_x: pan[0].clamp(-max_px, max_px),
            pan_y: pan[1].clamp(-max_py, max_py),
        }
    }

    pub fn to_screen(&self, mx: f32, my: f32) -> egui::Pos2 {
        let cx = self.rect.center().x;
        let cy = self.rect.center().y;
        egui::pos2(
            cx + (mx - 500.0) * self.scale_x + self.pan_x,
            cy + (my - 250.0) * self.scale_y + self.pan_y,
        )
    }

    pub fn to_map(&self, pos: egui::Pos2) -> (f32, f32) {
        let cx = self.rect.center().x;
        let cy = self.rect.center().y;
        (
            (((pos.x - cx - self.pan_x) / self.scale_x) + 500.0).clamp(0.0, 1000.0),
            (((pos.y - cy - self.pan_y) / self.scale_y) + 250.0).clamp(0.0, 500.0),
        )
    }
}

pub const FLOOR_TOOLS: &[(&str, &str, &str)] = &[
    ("SELECT", "🖱 Kijelöl / Mozgat", "Kattints vagy húzd a kijelölt elemet"),
    ("LINE", "╱ Fal / Vonal", "Húzd vagy kattints két pontra fal / közlekedősáv rajzolásához"),
    ("BOX", "▭ Doboz / Zóna", "Üzemterület, puffer vagy téglalap elhelyezése"),
    ("DOOR", "🚪 Ajtó / Kapu", "Bejárat vagy átjáró nyílás elhelyezése"),
    ("WINDOW", "🪟 Ablak", "Ablaknyílás elhelyezése"),
    ("EMERGENCY_EXIT", "🚨 Vészkijárat", "Menekülési kijárat jelölése"),
    ("AIRLOCK", "⇄ Zsilip", "Kétoldalas átadózsilip / tisztazsilip"),
    ("MACHINE", "⚙ Gép helye", "Gyártógép kontúr + gépnév / összekötés"),
    ("TERMINAL", "💻 Terminál helye", "Kliens PC / terminál pozíció (élő Online státusszal)"),
    ("LABEL", "🏷 Elnevezés / Felirat", "Szabad szöveges felirat az alaprajzon"),
];

pub fn parse_hex_color(hex: &str, fallback: egui::Color32) -> egui::Color32 {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return egui::Color32::from_rgb(r, g, b);
        }
    }
    fallback
}

pub fn snap_val(v: f32, snap: bool) -> f32 {
    if snap {
        (v / 10.0).round() * 10.0
    } else {
        v
    }
}

pub fn make_default_element(tool: &str, mx: f32, my: f32, snap: bool) -> FloorMapElementDto {
    let x = snap_val(mx, snap).clamp(10.0, 960.0);
    let y = snap_val(my, snap).clamp(10.0, 480.0);
    match tool {
        "LINE" => FloorMapElementDto {
            id: 0,
            kind: "LINE".into(),
            label: "Fal / Elválasztó".into(),
            x,
            y,
            x2: (x + 120.0).min(980.0),
            y2: y,
            w: 0.0,
            h: 0.0,
            rotation_deg: 0.0,
            color_hex: "#94A3B8".into(),
            stroke_width: 2.5,
            linked_code: None,
            layer_order: 1,
        },
        "BOX" => FloorMapElementDto {
            id: 0,
            kind: "BOX".into(),
            label: "Új Zóna / Terület".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 160.0,
            h: 100.0,
            rotation_deg: 0.0,
            color_hex: "#38BDF8".into(),
            stroke_width: 2.0,
            linked_code: None,
            layer_order: 0,
        },
        "DOOR" => FloorMapElementDto {
            id: 0,
            kind: "DOOR".into(),
            label: "Ajtó".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 36.0,
            h: 36.0,
            rotation_deg: 0.0,
            color_hex: "#22C55E".into(),
            stroke_width: 2.2,
            linked_code: None,
            layer_order: 2,
        },
        "WINDOW" => FloorMapElementDto {
            id: 0,
            kind: "WINDOW".into(),
            label: "Ablak".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 90.0,
            h: 12.0,
            rotation_deg: 0.0,
            color_hex: "#60A5FA".into(),
            stroke_width: 2.0,
            linked_code: None,
            layer_order: 2,
        },
        "EMERGENCY_EXIT" => FloorMapElementDto {
            id: 0,
            kind: "EMERGENCY_EXIT".into(),
            label: "VÉSZKIJÁRAT".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 34.0,
            h: 30.0,
            rotation_deg: 0.0,
            color_hex: "#10B981".into(),
            stroke_width: 2.5,
            linked_code: None,
            layer_order: 2,
        },
        "AIRLOCK" => FloorMapElementDto {
            id: 0,
            kind: "AIRLOCK".into(),
            label: "Zsiliptér".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 48.0,
            h: 38.0,
            rotation_deg: 0.0,
            color_hex: "#06B6D4".into(),
            stroke_width: 2.0,
            linked_code: None,
            layer_order: 2,
        },
        "MACHINE" => FloorMapElementDto {
            id: 0,
            kind: "MACHINE".into(),
            label: "Gép #1".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 84.0,
            h: 48.0,
            rotation_deg: 0.0,
            color_hex: "#F59E0B".into(),
            stroke_width: 2.0,
            linked_code: None,
            layer_order: 2,
        },
        "TERMINAL" => FloorMapElementDto {
            id: 0,
            kind: "TERMINAL".into(),
            label: "Terminál".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 76.0,
            h: 38.0,
            rotation_deg: 0.0,
            color_hex: "#A78BFA".into(),
            stroke_width: 2.0,
            linked_code: None,
            layer_order: 3,
        },
        _ => FloorMapElementDto {
            id: 0,
            kind: "LABEL".into(),
            label: "Elnevezés".into(),
            x,
            y,
            x2: 0.0,
            y2: 0.0,
            w: 140.0,
            h: 24.0,
            rotation_deg: 0.0,
            color_hex: "#E2E8F0".into(),
            stroke_width: 1.5,
            linked_code: None,
            layer_order: 3,
        },
    }
}

/// Renders the architectural blueprint layer underneath/alongside live SCADA nodes,
/// and supports drag-move / endpoint handles / tool placement when `edit_mode == true`.
#[allow(clippy::too_many_arguments)]
pub fn render_floor_blueprint_layer(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    vp: MapViewport,
    elements: &mut Vec<FloorMapElementDto>,
    selected_idx: &mut Option<usize>,
    active_tool: &mut String,
    line_draw_start: &mut Option<(f32, f32)>,
    dirty: &mut bool,
    snap: bool,
    edit_mode: bool,
    workstations: &[WorkstationLiveStatusDto],
    terminals: &[TerminalInfoDto],
    p: &ThemePalette,
) {
    let canvas_rect = vp.rect;
    let sx = vp.scale_x;
    let sy = vp.scale_y;
    let zf = vp.zoom.clamp(0.65, 1.75);
    let to_s = |mx: f32, my: f32| -> egui::Pos2 { vp.to_screen(mx, my) };
    let to_m = |pos: egui::Pos2| -> (f32, f32) { vp.to_map(pos) };

    // Draw existing floor elements sorted gently by their vector order
    for idx in 0..elements.len() {
        let el = elements[idx].clone();
        let is_sel = edit_mode && *selected_idx == Some(idx);
        let col = parse_hex_color(&el.color_hex, p.accent);
        let stroke = egui::Stroke::new(if is_sel { el.stroke_width + 1.2 } else { el.stroke_width }, col);

        match el.kind.as_str() {
            "LINE" => {
                let p1 = to_s(el.x, el.y);
                let p2 = to_s(el.x2, el.y2);
                painter.line_segment([p1, p2], stroke);
                if !el.label.trim().is_empty() && el.label != "Fal / Elválasztó" {
                    let mid = egui::pos2((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5 - 8.0);
                    painter.text(mid, egui::Align2::CENTER_BOTTOM, &el.label, egui::FontId::proportional(10.0 * zf), col);
                }
                if edit_mode {
                    let hit_rect = egui::Rect::from_two_pos(p1, p2).expand(8.0);
                    let resp = ui.interact(hit_rect, ui.id().with(("fl_line", idx)), egui::Sense::click_and_drag());
                    if resp.clicked() {
                        *selected_idx = Some(idx);
                    }
                    if resp.dragged() {
                        let d = resp.drag_delta();
                        elements[idx].x = (elements[idx].x + d.x / sx).clamp(0.0, 1000.0);
                        elements[idx].y = (elements[idx].y + d.y / sy).clamp(0.0, 500.0);
                        elements[idx].x2 = (elements[idx].x2 + d.x / sx).clamp(0.0, 1000.0);
                        elements[idx].y2 = (elements[idx].y2 + d.y / sy).clamp(0.0, 500.0);
                        *dirty = true;
                        *selected_idx = Some(idx);
                    }
                    if is_sel {
                        for (ep_idx, ep) in [(0usize, p1), (1usize, p2)] {
                            let hrect = egui::Rect::from_center_size(ep, egui::vec2(12.0, 12.0));
                            painter.circle_filled(ep, 5.0, p.accent);
                            let hresp = ui.interact(hrect, ui.id().with(("fl_ep", idx, ep_idx)), egui::Sense::drag());
                            if hresp.dragged() {
                                let d = hresp.drag_delta();
                                if ep_idx == 0 {
                                    elements[idx].x = snap_val(elements[idx].x + d.x / sx, snap).clamp(0.0, 1000.0);
                                    elements[idx].y = snap_val(elements[idx].y + d.y / sy, snap).clamp(0.0, 500.0);
                                } else {
                                    elements[idx].x2 = snap_val(elements[idx].x2 + d.x / sx, snap).clamp(0.0, 1000.0);
                                    elements[idx].y2 = snap_val(elements[idx].y2 + d.y / sy, snap).clamp(0.0, 500.0);
                                }
                                *dirty = true;
                            }
                        }
                    }
                }
            }
            "DOOR" => {
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2((el.w * sx).max(16.0), (el.h * sy).max(16.0)));
                painter.rect_filled(r, 2.0, col.gamma_multiply(0.14));
                painter.line_segment([r.left_bottom(), r.right_bottom()], stroke);
                painter.line_segment([r.left_bottom(), r.left_top()], egui::Stroke::new(stroke.width + 0.5, col));
                // Architectural swing arc approximation
                let mut arc_pts = Vec::new();
                let rad_x = r.width();
                let rad_y = r.height();
                for s in 0..=10 {
                    let ang = (s as f32 / 10.0) * std::f32::consts::FRAC_PI_2;
                    arc_pts.push(egui::pos2(r.left() + ang.sin() * rad_x, r.bottom() - ang.cos() * rad_y));
                }
                painter.add(egui::Shape::line(arc_pts, egui::Stroke::new(1.2_f32, col.gamma_multiply(0.75))));
                painter.text(egui::pos2(r.center().x, r.top() - 2.0), egui::Align2::CENTER_BOTTOM, &el.label, egui::FontId::proportional(9.5), col);
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
            "WINDOW" => {
                let (rw, rh) = if (el.rotation_deg - 90.0).abs() < 1.0 || (el.rotation_deg - 270.0).abs() < 1.0 {
                    ((el.h * sx).max(10.0), (el.w * sy).max(20.0))
                } else {
                    ((el.w * sx).max(20.0), (el.h * sy).max(10.0))
                };
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2(rw, rh));
                painter.rect_filled(r, 1.0, col.gamma_multiply(0.25));
                painter.rect_stroke(r, 1.0, stroke);
                if rw >= rh {
                    painter.line_segment([egui::pos2(r.left(), r.center().y), egui::pos2(r.right(), r.center().y)], egui::Stroke::new(1.5_f32, col));
                } else {
                    painter.line_segment([egui::pos2(r.center().x, r.top()), egui::pos2(r.center().x, r.bottom())], egui::Stroke::new(1.5_f32, col));
                }
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
            "EMERGENCY_EXIT" => {
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2((el.w * sx).max(22.0), (el.h * sy).max(20.0)));
                let exit_col = parse_hex_color(&el.color_hex, p.green);
                painter.rect_filled(r, 4.0, exit_col);
                painter.rect_stroke(r, 4.0, egui::Stroke::new(1.5_f32, egui::Color32::WHITE));
                painter.text(r.center(), egui::Align2::CENTER_CENTER, "EXIT", egui::FontId::monospace(9.5), egui::Color32::WHITE);
                painter.text(egui::pos2(r.center().x, r.bottom() + 2.0), egui::Align2::CENTER_TOP, &el.label, egui::FontId::proportional(9.5), exit_col);
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
            "AIRLOCK" => {
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2((el.w * sx).max(28.0), (el.h * sy).max(24.0)));
                painter.rect_filled(r, 4.0, col.gamma_multiply(0.20));
                painter.rect_stroke(r, 4.0, stroke);
                painter.line_segment([r.left_top(), r.right_bottom()], egui::Stroke::new(1.0_f32, col.gamma_multiply(0.6)));
                painter.line_segment([r.right_top(), r.left_bottom()], egui::Stroke::new(1.0_f32, col.gamma_multiply(0.6)));
                painter.text(r.center(), egui::Align2::CENTER_CENTER, "⇄", egui::FontId::proportional(13.0), col);
                painter.text(egui::pos2(r.center().x, r.top() - 2.0), egui::Align2::CENTER_BOTTOM, &el.label, egui::FontId::proportional(9.5), col);
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
            "MACHINE" => {
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2((el.w * sx).max(36.0), (el.h * sy).max(24.0)));
                let linked_ws = el
                    .linked_code
                    .as_deref()
                    .and_then(|c| workstations.iter().find(|w| w.workstation_code.eq_ignore_ascii_case(c)));
                let eff_col = match linked_ws.map(|w| w.state.as_str()) {
                    Some("RUNNING") => p.green,
                    Some("DOWNTIME") => p.red,
                    Some("SETUP") => p.amber,
                    _ => col,
                };
                painter.rect_filled(r, 5.0, p.bg_surface);
                painter.rect_stroke(r, 5.0, egui::Stroke::new(if is_sel { 2.8_f32 } else { 1.8_f32 }, eff_col));
                painter.text(
                    egui::pos2(r.center().x, r.center().y - 6.0),
                    egui::Align2::CENTER_CENTER,
                    format!("⚙ {}", el.label),
                    egui::FontId::proportional(10.0),
                    p.text_primary,
                );
                if let Some(ws) = linked_ws {
                    painter.text(
                        egui::pos2(r.center().x, r.center().y + 7.0),
                        egui::Align2::CENTER_CENTER,
                        format!("{} ({} fő)", ws.workstation_code, ws.active_operators.len()),
                        egui::FontId::monospace(9.0),
                        eff_col,
                    );
                }
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
            "TERMINAL" => {
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2((el.w * sx).max(40.0), (el.h * sy).max(24.0)));
                let linked_t = el
                    .linked_code
                    .as_deref()
                    .and_then(|cid| terminals.iter().find(|t| t.client_instance_id == cid));
                let dot_col = match linked_t {
                    Some(t) if t.online => p.green,
                    Some(_) => p.red,
                    None => col,
                };
                painter.rect_filled(r, 5.0, p.bg_elevated);
                painter.rect_stroke(r, 5.0, egui::Stroke::new(if is_sel { 2.5_f32 } else { 1.5_f32 }, dot_col));
                painter.circle_filled(egui::pos2(r.left() + 8.0, r.top() + 9.0), 3.5, dot_col);
                let title = linked_t
                    .and_then(|t| t.custom_name.as_deref())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&el.label);
                painter.text(
                    egui::pos2(r.left() + 14.0, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    format!("💻 {title}"),
                    egui::FontId::proportional(9.5),
                    p.text_primary,
                );
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
            "LABEL" => {
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2((el.w * sx).max(60.0), (el.h * sy).max(18.0)));
                if edit_mode {
                    painter.rect_stroke(r, 3.0, egui::Stroke::new(1.0_f32, col.gamma_multiply(0.35)));
                }
                painter.text(r.left_center(), egui::Align2::LEFT_CENTER, &el.label, egui::FontId::proportional(11.5 * zf), col);
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
            _ => {
                // "BOX" / Zone / Hall boundary
                let r = egui::Rect::from_min_size(to_s(el.x, el.y), egui::vec2((el.w * sx).max(24.0), (el.h * sy).max(20.0)));
                painter.rect_filled(r, 6.0, col.gamma_multiply(0.08));
                painter.rect_stroke(r, 6.0, stroke);
                if !el.label.trim().is_empty() {
                    painter.text(
                        egui::pos2(r.left() + 7.0, r.top() + 5.0),
                        egui::Align2::LEFT_TOP,
                        &el.label,
                        egui::FontId::proportional(11.0 * zf),
                        col,
                    );
                }
                handle_box_interaction(ui, painter, r, &mut elements[idx], idx, selected_idx, dirty, snap, edit_mode, sx, sy, p);
            }
        }
    }

    // Active click-to-place when a non-SELECT tool is picked in edit_mode
    if edit_mode && active_tool != "SELECT" {
        if let Some((lx, ly)) = *line_draw_start {
            if let Some(hover) = ui.ctx().pointer_hover_pos() {
                if canvas_rect.contains(hover) {
                    let (hx, hy) = to_m(hover);
                    let hx = snap_val(hx, snap);
                    let hy = snap_val(hy, snap);
                    painter.line_segment(
                        [to_s(lx, ly), to_s(hx, hy)],
                        egui::Stroke::new(2.0_f32, p.accent),
                    );
                }
            }
        }
        let canvas_resp = ui.interact(canvas_rect, ui.id().with("floor_place_layer"), egui::Sense::click());
        if canvas_resp.clicked() {
            if let Some(pos) = canvas_resp.interact_pointer_pos() {
                let (mx, my) = to_m(pos);
                let mx = snap_val(mx, snap);
                let my = snap_val(my, snap);
                if active_tool == "LINE" {
                    if let Some((sx0, sy0)) = *line_draw_start {
                        let mut el = make_default_element("LINE", sx0, sy0, false);
                        el.x2 = mx;
                        el.y2 = my;
                        elements.push(el);
                        *selected_idx = Some(elements.len() - 1);
                        *line_draw_start = None;
                        *dirty = true;
                        *active_tool = "SELECT".into();
                    } else {
                        *line_draw_start = Some((mx, my));
                    }
                } else {
                    let el = make_default_element(active_tool, mx, my, snap);
                    elements.push(el);
                    *selected_idx = Some(elements.len() - 1);
                    *dirty = true;
                    *active_tool = "SELECT".into();
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_box_interaction(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    screen_rect: egui::Rect,
    el: &mut FloorMapElementDto,
    idx: usize,
    selected_idx: &mut Option<usize>,
    dirty: &mut bool,
    snap: bool,
    edit_mode: bool,
    sx: f32,
    sy: f32,
    p: &ThemePalette,
) {
    if !edit_mode {
        return;
    }
    let is_sel = *selected_idx == Some(idx);
    if is_sel {
        painter.rect_stroke(
            screen_rect.expand(2.0),
            4.0,
            egui::Stroke::new(1.5_f32, p.accent),
        );
        // Bottom-right resize handle
        let br = screen_rect.right_bottom();
        let h_rect = egui::Rect::from_center_size(br, egui::vec2(12.0, 12.0));
        painter.rect_filled(h_rect, 2.0, p.accent);
        let h_resp = ui.interact(h_rect, ui.id().with(("fl_rz", idx)), egui::Sense::drag());
        if h_resp.hovered() || h_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        }
        if h_resp.dragged() {
            let d = h_resp.drag_delta();
            el.w = snap_val(el.w + d.x / sx, snap).clamp(18.0, 900.0);
            el.h = snap_val(el.h + d.y / sy, snap).clamp(10.0, 460.0);
            *dirty = true;
        }
    }
    let resp = ui.interact(screen_rect, ui.id().with(("fl_box", idx)), egui::Sense::click_and_drag());
    if resp.clicked() {
        *selected_idx = Some(idx);
    }
    if resp.dragged() {
        let d = resp.drag_delta();
        el.x = snap_val(el.x + d.x / sx, snap).clamp(0.0, 980.0);
        el.y = snap_val(el.y + d.y / sy, snap).clamp(0.0, 480.0);
        *dirty = true;
        *selected_idx = Some(idx);
    }
}

/// Renders the tool palette and selected-element properties inspector panel when Blueprint Editor is active.
pub fn render_blueprint_editor_panel(
    ui: &mut egui::Ui,
    elements: &mut Vec<FloorMapElementDto>,
    selected_idx: &mut Option<usize>,
    active_tool: &mut String,
    line_draw_start: &mut Option<(f32, f32)>,
    dirty: &mut bool,
    snap: &mut bool,
    workstations: &[WorkstationLiveStatusDto],
    terminals: &[TerminalInfoDto],
    p: &ThemePalette,
) -> bool {
    let mut request_save = false;
    card_frame(p).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("📐 GYÁRI ALAPRAJZ & TÉRKEP TERVEZŐ").strong().color(p.accent));
            ui.checkbox(snap, "Rácsra igazítás (10px)");
            if let Some((lx, ly)) = *line_draw_start {
                pill_badge(ui, &format!("Vonal kezdőpont: ({lx:.0}, {ly:.0}) — kattints a végpontra!"), p.amber, p);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let save_lbl = if *dirty {
                    egui::RichText::new("💾 Alaprajz mentése szerverre *").strong().color(p.green)
                } else {
                    egui::RichText::new("💾 Alaprajz mentése szerverre")
                };
                if ui.button(save_lbl).clicked() {
                    request_save = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (tool_id, tool_lbl, tip) in FLOOR_TOOLS {
                let active = active_tool == tool_id;
                if ui.selectable_label(active, *tool_lbl).on_hover_text(*tip).clicked() {
                    *active_tool = (*tool_id).to_string();
                    *line_draw_start = None;
                }
            }
        });

        let mut delete_idx: Option<usize> = None;
        if let Some(idx) = *selected_idx {
            if let Some(el) = elements.get_mut(idx) {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("Kijelölt elem (#{} · {}):", idx + 1, el.kind)).strong().color(p.accent));
                    ui.label("Felirat:");
                    if ui.add_sized([165.0, 22.0], egui::TextEdit::singleline(&mut el.label)).changed() {
                        *dirty = true;
                    }
                    if el.kind == "LINE" {
                        ui.label("X1/Y1:");
                        if ui.add(egui::DragValue::new(&mut el.x).range(0.0..=1000.0)).changed() { *dirty = true; }
                        if ui.add(egui::DragValue::new(&mut el.y).range(0.0..=500.0)).changed() { *dirty = true; }
                        ui.label("X2/Y2:");
                        if ui.add(egui::DragValue::new(&mut el.x2).range(0.0..=1000.0)).changed() { *dirty = true; }
                        if ui.add(egui::DragValue::new(&mut el.y2).range(0.0..=500.0)).changed() { *dirty = true; }
                    } else {
                        ui.label("Szélesség:");
                        if ui.add(egui::DragValue::new(&mut el.w).range(10.0..=900.0)).changed() { *dirty = true; }
                        ui.label("Magasság:");
                        if ui.add(egui::DragValue::new(&mut el.h).range(10.0..=480.0)).changed() { *dirty = true; }
                        if ui.button("↻ 90°").clicked() {
                            std::mem::swap(&mut el.w, &mut el.h);
                            el.rotation_deg = (el.rotation_deg + 90.0) % 360.0;
                            *dirty = true;
                        }
                    }

                    ui.label("Szín:");
                    for (chex, clbl) in [
                        ("#38BDF8", "Kék"),
                        ("#22C55E", "Zöld"),
                        ("#F59E0B", "Sárga"),
                        ("#EF4444", "Piros"),
                        ("#A78BFA", "Lila"),
                        ("#94A3B8", "Szürke"),
                    ] {
                        if ui.selectable_label(el.color_hex.eq_ignore_ascii_case(chex), clbl).clicked() {
                            el.color_hex = chex.to_string();
                            *dirty = true;
                        }
                    }

                    if el.kind == "MACHINE" || el.kind == "BOX" {
                        egui::ComboBox::from_id_salt(("fl_link_ws", idx))
                            .width(150.0)
                            .selected_text(el.linked_code.as_deref().unwrap_or("Üzemrész összekötése..."))
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(el.linked_code.is_none(), "(Nincs összekötve)").clicked() {
                                    el.linked_code = None;
                                    *dirty = true;
                                }
                                for ws in workstations {
                                    if ui.selectable_label(el.linked_code.as_deref() == Some(&ws.workstation_code), &ws.workstation_name).clicked() {
                                        el.linked_code = Some(ws.workstation_code.clone());
                                        *dirty = true;
                                    }
                                }
                            });
                    } else if el.kind == "TERMINAL" {
                        egui::ComboBox::from_id_salt(("fl_link_term", idx))
                            .width(160.0)
                            .selected_text(el.linked_code.as_deref().unwrap_or("Terminál összekötése..."))
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(el.linked_code.is_none(), "(Nincs összekötve)").clicked() {
                                    el.linked_code = None;
                                    *dirty = true;
                                }
                                for trm in terminals {
                                    let lbl = trm.custom_name.clone().unwrap_or_else(|| format!("{} ({})", trm.client_instance_id, trm.ip_address));
                                    if ui.selectable_label(el.linked_code.as_deref() == Some(&trm.client_instance_id), lbl).clicked() {
                                        el.linked_code = Some(trm.client_instance_id.clone());
                                        *dirty = true;
                                    }
                                }
                            });
                    }

                    if ui.button(egui::RichText::new("🗑 Elem törlése").color(p.red)).clicked() {
                        delete_idx = Some(idx);
                    }
                });
            }
        }
        if let Some(d_idx) = delete_idx {
            elements.remove(d_idx);
            *selected_idx = None;
            *dirty = true;
        }
    });
    request_save
}
