use egui::{Color32, Rounding, Stroke, Style, Visuals};
use nexus_core::themes::{find_theme_preset, UiThemePreset};

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub preset_key: &'static str,
    pub preset_name: &'static str,
    pub is_dark: bool,
    pub rounding: f32,
    pub border_width: f32,
    pub bg_app: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub secondary_accent: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub slate: Color32,
}

fn c3(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

impl ThemePalette {
    pub fn from_preset(preset: &UiThemePreset) -> Self {
        Self {
            preset_key: preset.key,
            preset_name: preset.name,
            is_dark: preset.is_dark,
            rounding: preset.rounding,
            border_width: preset.border_width,
            bg_app: c3(preset.bg_app),
            bg_surface: c3(preset.bg_surface),
            bg_elevated: c3(preset.bg_elevated),
            border: c3(preset.border),
            text_primary: c3(preset.text_primary),
            text_secondary: c3(preset.text_secondary),
            accent: c3(preset.accent),
            secondary_accent: c3(preset.secondary_accent),
            green: c3(preset.green),
            amber: c3(preset.amber),
            red: c3(preset.red),
            slate: c3(preset.slate),
        }
    }

    pub fn from_key(key: &str) -> Self {
        Self::from_preset(find_theme_preset(key))
    }
}

pub fn apply_theme_key(ctx: &egui::Context, theme_key: &str, compact: bool) {
    let p = ThemePalette::from_key(theme_key);
    let mut visuals = if p.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let bw = p.border_width;
    let r_small = Rounding::same((p.rounding * 0.7).max(0.0));
    let r_med = Rounding::same(p.rounding);

    visuals.window_fill = p.bg_surface;
    visuals.panel_fill = p.bg_app;
    visuals.extreme_bg_color = p.bg_app;
    visuals.faint_bg_color = p.bg_elevated;

    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(bw, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.rounding = r_small;

    visuals.widgets.inactive.bg_fill = p.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(bw, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.rounding = r_small;

    visuals.widgets.hovered.bg_fill = p.accent.gamma_multiply(0.18);
    visuals.widgets.hovered.bg_stroke = Stroke::new(bw.max(1.0_f32), p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.rounding = r_small;

    visuals.widgets.active.bg_fill = p.accent.gamma_multiply(0.30);
    visuals.widgets.active.bg_stroke = Stroke::new(bw.max(1.0_f32), p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.rounding = r_small;

    visuals.selection.bg_fill = p.accent.gamma_multiply(0.32);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    visuals.window_rounding = r_med;
    visuals.window_stroke = Stroke::new(bw, p.border);

    let mut style = Style::default();
    style.visuals = visuals;
    if compact {
        style.spacing.item_spacing = egui::vec2(7.0, 5.0);
        style.spacing.button_padding = egui::vec2(9.0, 5.0);
    } else {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
    }
    style.spacing.indent = 16.0;
    style.interaction.tooltip_delay = 0.25;
    ctx.set_style(style);
}

/// Renders an ultra-minimal industrial Hover Tooltip (Title + Function + Shortcut).
pub fn attach_tooltip(
    resp: egui::Response,
    title: &str,
    description: &str,
    shortcut: Option<&str>,
    _tip_mode_always: bool,
    palette: &ThemePalette,
) -> egui::Response {
    resp.on_hover_ui(|ui| {
        ui.set_max_width(300.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.colored_label(
                    palette.accent,
                    egui::RichText::new(title).strong().size(13.0),
                );
                if let Some(sc) = shortcut {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("[{sc}]"))
                                .monospace()
                                .size(11.0)
                                .color(palette.text_secondary),
                        );
                    });
                }
            });
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(description)
                    .size(12.0)
                    .color(palette.text_secondary),
            );
        });
    })
}

pub fn card_frame(p: &ThemePalette) -> egui::Frame {
    egui::Frame::none()
        .fill(p.bg_surface)
        .stroke(Stroke::new(p.border_width, p.border))
        .rounding(Rounding::same(p.rounding))
        .inner_margin(15.0)
}

pub fn subtle_frame(p: &ThemePalette) -> egui::Frame {
    egui::Frame::none()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(p.border_width, p.border))
        .rounding(Rounding::same((p.rounding * 0.8).max(0.0)))
        .inner_margin(11.0)
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, color: Color32, p: &ThemePalette) {
    let fill = color.gamma_multiply(if p.is_dark { 0.16 } else { 0.12 });
    let stroke_c = color.gamma_multiply(0.45);
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke_c))
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::symmetric(9.0, 3.0))
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.label(egui::RichText::new(text).color(color).strong().size(11.5));
        });
}

pub fn kpi_tile(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    subtitle: Option<&str>,
    color: Color32,
    p: &ThemePalette,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_min_width(155.0);
        ui.label(
            egui::RichText::new(label)
                .size(11.5)
                .color(p.text_secondary),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(value)
                .size(22.0)
                .strong()
                .monospace()
                .color(color),
        );
        if let Some(sub) = subtitle {
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(sub)
                    .size(11.0)
                    .color(p.text_secondary),
            );
        }
    });
}

pub fn contrast_text_on(bg: Color32) -> Color32 {
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if lum > 155.0 {
        Color32::from_rgb(15, 23, 42)
    } else {
        Color32::WHITE
    }
}

pub fn format_duration(sec: i64) -> String {
    let s = sec.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let rem = s % 60;
    format!("{h:02}:{m:02}:{rem:02}")
}

pub fn hu_ticket_category(cat: &str) -> &'static str {
    match cat {
        "MAINTENANCE" => "Karbantartás / Gépészet",
        "IT_SYSTEM" => "Informatika / Hálózat",
        "QUALITY" => "Minőségügy (MEO)",
        "LOGISTICS" => "Logisztika / Anyagmozgatás",
        _ => "Egyéb műszaki",
    }
}

pub fn hu_ticket_priority(pr: &str) -> &'static str {
    match pr {
        "LOW" => "Alacsony",
        "NORMAL" => "Normál",
        "URGENT" => "Sürgős",
        "PRODUCTION_STOPPED" => "Termelés áll! (Vész)",
        _ => "Normál",
    }
}

pub fn hu_ticket_status(st: &str) -> &'static str {
    match st {
        "OPEN" => "Nyitott",
        "IN_PROGRESS" => "Folyamatban",
        "RESOLVED" => "Megoldva",
        "CLOSED" => "Lezárva",
        _ => "Nyitott",
    }
}

pub fn hu_role_name(role: &str) -> &'static str {
    match role {
        "ADMIN" => "Rendszer Admin",
        "SHIFT_LEAD" => "Műszakvezető",
        "OPERATOR" => "Operátor",
        "PLANNER" => "Technológus",
        "WAREHOUSE" => "Raktáros",
        "HR_OLM" => "HR / Munkaügy",
        "TMK" => "TMK Karbantartó",
        "OFFICE" => "Irodai Dolgozó",
        _ => "Felhasználó",
    }
}

pub fn hu_olm_attendance_status(st: &str) -> &'static str {
    match st {
        "OPEN" => "Bent (Aktív)",
        "CLOSED" => "Lezárva",
        "CLOSED_WITH_ANOMALY" => "Anomáliával lezárva",
        _ => "Ismeretlen",
    }
}

pub fn hu_tool_status(st: &str) -> &'static str {
    match st {
        "OK" => "Megfelelő (OK)",
        "EXPIRED" => "Kalibráció lejárt!",
        "CYCLE_LIMIT" => "Ciklusszám elérve!",
        _ => "Ellenőrzendő",
    }
}

pub fn hu_proposal_status(st: &str) -> &'static str {
    match st {
        "DRAFT" => "Vázlat",
        "TESTING" => "Tesztelés folyamatban",
        "READY_TO_DEPLOY" => "Terítésre kész",
        "DEPLOYED" => "Kiküldve (Aktív)",
        "FAILED" => "Sikertelen build",
        _ => "Vázlat",
    }
}

pub fn hu_ai_provider(prov: &str) -> &'static str {
    match prov {
        "LOCAL_GGUF" => "Helyi offline modell (GGUF)",
        "OPENROUTER" => "OpenRouter felhő API",
        "LOCAL_CONTEXT_FALLBACK" => "Helyi üzemi adatelemző",
        _ => "Helyi AI",
    }
}
