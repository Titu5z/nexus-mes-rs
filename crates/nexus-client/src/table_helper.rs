use crate::theme::ThemePalette;

/// Accent-insensitive, case-insensitive Hungarian text normalization for fast search filters.
pub fn norm_hu(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' | 'ö' | 'ő' => 'o',
            'ú' | 'ü' | 'ű' => 'u',
            _ => c,
        })
        .collect()
}

pub fn contains_hu(haystack: &str, needle: &str) -> bool {
    let n = norm_hu(needle);
    if n.is_empty() {
        return true;
    }
    norm_hu(haystack).contains(&n)
}

/// Renders an interactive resizable table header row (drag splitter to resize, double-click to reset)
/// and returns the current column widths persisted in egui context memory.
pub fn resizable_table_header(
    ui: &mut egui::Ui,
    table_id: &str,
    cols: &[(&str, f32)],
    p: &ThemePalette,
) -> Vec<f32> {
    let mem_id = egui::Id::new(("nexus_tbl_cols", table_id));
    let mut widths: Vec<f32> = ui.ctx().data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(mem_id, || {
            cols.iter().map(|(_, w)| *w).collect::<Vec<f32>>()
        });
        if entry.len() != cols.len() {
            *entry = cols.iter().map(|(_, w)| *w).collect::<Vec<f32>>();
        }
        entry.clone()
    });

    let mut changed = false;
    for (idx, (title, default_w)) in cols.iter().enumerate() {
        let cur_w = widths[idx].clamp(40.0, 720.0);
        ui.allocate_ui_with_layout(
            egui::vec2(cur_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(cur_w);
                ui.set_max_width(cur_w);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

                let text_w = (cur_w - 8.0).max(20.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_w, 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_max_width(text_w);
                        ui.label(
                            egui::RichText::new(*title)
                                .strong()
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                    },
                );

                // Draggable column width splitter handle
                let (sep_rect, sep_resp) = ui.allocate_exact_size(
                    egui::vec2(6.0, 22.0),
                    egui::Sense::click_and_drag(),
                );
                let active = sep_resp.hovered() || sep_resp.dragged();
                if active {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                let line_col = if active {
                    p.accent
                } else {
                    p.border.gamma_multiply(0.8)
                };
                let cx = sep_rect.center().x;
                ui.painter().line_segment(
                    [
                        egui::pos2(cx, sep_rect.top() + 3.0),
                        egui::pos2(cx, sep_rect.bottom() - 3.0),
                    ],
                    egui::Stroke::new(if active { 2.0_f32 } else { 1.0_f32 }, line_col),
                );
                if sep_resp.dragged() {
                    widths[idx] = (widths[idx] + sep_resp.drag_delta().x).clamp(40.0, 720.0);
                    changed = true;
                }
                if sep_resp.double_clicked() {
                    widths[idx] = *default_w;
                    changed = true;
                }
                sep_resp.on_hover_text("Húzd az oszlopszélesség állításához · Dupla kattintás: alapméret");
            },
        );
    }
    ui.end_row();

    if changed {
        ui.ctx().data_mut(|d| {
            d.insert_temp(mem_id, widths.clone());
        });
    }
    widths
}

/// Constrains a grid body cell to the exact resized column width with clean ellipsis truncation.
pub fn col_cell<R>(
    ui: &mut egui::Ui,
    width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let w = width.clamp(40.0, 900.0);
    ui.allocate_ui_with_layout(
        egui::vec2(w, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(w);
            ui.set_max_width(w);
            ui.set_min_height(28.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            add_contents(ui)
        },
    )
    .inner
}
