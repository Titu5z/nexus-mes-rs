use crate::api_client::ApiClient;
use crate::table_helper::{col_cell, resizable_table_header};
use crate::theme::{card_frame, hu_ticket_priority, hu_ticket_status, pill_badge, ThemePalette};
use nexus_core::models::*;
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MeoSubTab {
    #[default]
    Calls,
    Inspect,
    Quarantine,
    LogAndTickets,
}

#[derive(Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct MeoItemChoice {
    pub code: String,
    pub name: String,
    pub unit: String,
}

#[derive(Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct MeoWoChoice {
    pub gyr_id: String,
    pub gyr_number: String,
    pub item_code: String,
    pub item_name: String,
    pub ordered_qty: f64,
    pub due_date: String,
    pub status: String,
}

#[derive(Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct MeoLotChoice {
    pub id: i64,
    pub item_code: String,
    pub item_name: String,
    pub warehouse_code: String,
    pub lot_ref: String,
    pub free_qty: f64,
}

#[derive(Clone, Deserialize, Default)]
struct MeoTargetsResp {
    #[serde(default)]
    pub items: Vec<MeoItemChoice>,
    #[serde(default)]
    pub work_orders: Vec<MeoWoChoice>,
    #[serde(default)]
    pub lots: Vec<MeoLotChoice>,
}

pub enum MeoAction {
    None,
    Toast(String, bool),
}

pub struct MeoViewState {
    pub sub_tab: MeoSubTab,
    pub operations: Vec<OperationQueueDto>,
    pub fai_records: Vec<FaiRecordDto>,
    pub holds: Vec<QualityHoldDto>,
    pub tickets: Vec<TicketDto>,
    pub items: Vec<MeoItemChoice>,
    pub work_orders: Vec<MeoWoChoice>,
    pub lots: Vec<MeoLotChoice>,

    // Bevizsgálás (Sampling / FAI / Final)
    pub op_search: String,
    pub selected_op_id: Option<i64>,
    pub insp_kind: String,
    pub sample_qty: String,
    pub defect_qty: String,
    pub measured_val: String,
    pub insp_note: String,
    pub fail_open_ticket: bool,
    pub fail_place_hold: bool,
    pub fail_hold_scope: String,
    pub fail_cascade_related: bool,

    // Zárolás / Karantén kezelő
    pub hold_scope_type: String,
    pub hold_scope_ref: String,
    pub hold_display_label: String,
    pub hold_reason: String,
    pub hold_severity: String,
    pub hold_open_ticket: bool,
    pub related_candidates: Vec<RelatedHoldCandidateDto>,
    pub selected_related: Vec<bool>,
    pub custom_extra_scope: String,
    pub custom_extra_ref: String,
    pub custom_extras: Vec<CreateHoldTargetDto>,
    pub hold_filter_status: String,
    pub release_note: String,
    pub release_children: bool,

    // Tűrési jellemzők & Selejt Pareto
    pub spec_points: Vec<MeoSpecPointDto>,
    pub spec_meas_inputs: std::collections::HashMap<i64, String>,
    pub new_spec_name: String,
    pub new_spec_nom: String,
    pub new_spec_min: String,
    pub new_spec_max: String,
    pub new_spec_unit: String,
    pub scrap_pareto: Vec<ScrapParetoItemDto>,

    // Beérkező MEO ellenőrzési kérések / behívások
    pub calls: Vec<MeoCallDto>,
    pub calls_filter: String,
    pub active_call_id: Option<i64>,
}

impl Default for MeoViewState {
    fn default() -> Self {
        Self {
            sub_tab: MeoSubTab::Calls,
            operations: Vec::new(),
            fai_records: Vec::new(),
            holds: Vec::new(),
            tickets: Vec::new(),
            items: Vec::new(),
            work_orders: Vec::new(),
            lots: Vec::new(),
            op_search: String::new(),
            selected_op_id: None,
            insp_kind: "SAMPLING".into(),
            sample_qty: "5".into(),
            defect_qty: "0".into(),
            measured_val: "Méret / felület OK".into(),
            insp_note: String::new(),
            fail_open_ticket: true,
            fail_place_hold: true,
            fail_hold_scope: "WORK_ORDER".into(),
            fail_cascade_related: true,
            hold_scope_type: "WORK_ORDER".into(),
            hold_scope_ref: String::new(),
            hold_display_label: String::new(),
            hold_reason: String::new(),
            hold_severity: "HOLD".into(),
            hold_open_ticket: true,
            related_candidates: Vec::new(),
            selected_related: Vec::new(),
            custom_extra_scope: "ITEM".into(),
            custom_extra_ref: String::new(),
            custom_extras: Vec::new(),
            hold_filter_status: "ACTIVE".into(),
            release_note: String::new(),
            release_children: true,
            spec_points: Vec::new(),
            spec_meas_inputs: std::collections::HashMap::new(),
            new_spec_name: String::new(),
            new_spec_nom: "200.0".into(),
            new_spec_min: "199.8".into(),
            new_spec_max: "200.2".into(),
            new_spec_unit: "mm".into(),
            scrap_pareto: Vec::new(),
            calls: Vec::new(),
            calls_filter: "ACTIVE".into(),
            active_call_id: None,
        }
    }
}

impl MeoViewState {
    pub fn refresh(&mut self, api: &ApiClient) -> Result<(), String> {
        self.operations = api
            .get("/api/v1/mes/operations?workstation_code=ALL&include_closed=true")
            .unwrap_or_default();
        self.fai_records = api.get("/api/v1/mes/fai").unwrap_or_default();
        self.holds = api
            .get(&format!(
                "/api/v1/meo/holds?status={}",
                urlencoding::encode(&self.hold_filter_status)
            ))
            .unwrap_or_default();
        self.tickets = api.get("/api/v1/tickets").unwrap_or_default();
        self.spec_points = api.get("/api/v1/meo/specs").unwrap_or_default();
        self.scrap_pareto = api.get("/api/v1/meo/scrap-pareto").unwrap_or_default();
        self.calls = api.get("/api/v1/meo/calls?status=ALL").unwrap_or_default();
        if let Ok(t) = api.get::<MeoTargetsResp>("/api/v1/meo/targets") {
            self.items = t.items;
            self.work_orders = t.work_orders;
            self.lots = t.lots;
        }
        if self.selected_op_id.is_none() {
            if let Some(op) = self.operations.iter().find(|o| o.open_qty > 0.0) {
                self.selected_op_id = Some(op.id);
            }
        }
        if self.hold_scope_ref.is_empty() {
            if let Some(wo) = self.work_orders.first() {
                self.hold_scope_ref = wo.gyr_id.clone();
                self.hold_display_label = format!("GYR {} ({})", wo.gyr_number, wo.item_code);
            }
        }
        Ok(())
    }

    pub fn load_related(&mut self, api: &ApiClient) -> Result<(), String> {
        if self.hold_scope_ref.trim().is_empty() {
            self.related_candidates.clear();
            self.selected_related.clear();
            return Ok(());
        }
        let list: Vec<RelatedHoldCandidateDto> = api.get(&format!(
            "/api/v1/meo/related?scope_type={}&scope_ref={}",
            urlencoding::encode(&self.hold_scope_type),
            urlencoding::encode(self.hold_scope_ref.trim())
        ))?;
        self.selected_related = list.iter().map(|_| false).collect();
        self.related_candidates = list;
        Ok(())
    }
}

fn hu_insp_kind(k: &str) -> &'static str {
    match k {
        "FIRST_ARTICLE" => "Első darab (FAI)",
        "SAMPLING" => "Próbaszerű szúrópróba",
        "FINAL" => "Végátvétel",
        _ => "MEO vizsgálat",
    }
}

fn hu_scope_type(s: &str) -> &'static str {
    match s {
        "ITEM" => "Termék (Cikk)",
        "WORK_ORDER" => "Gyártás (GYR)",
        "OPERATION" => "Művelet",
        "LOT" => "Sarzs / LOT",
        _ => "Egyéb",
    }
}

pub fn render_meo_view(
    ui: &mut egui::Ui,
    state: &mut MeoViewState,
    api: &ApiClient,
    my_code: &str,
    can_inspect: bool,
    can_quarantine: bool,
    can_manage_tickets: bool,
    p: &ThemePalette,
) -> MeoAction {
    let mut action = MeoAction::None;

    let open_calls_cnt = state.calls.iter().filter(|c| c.status == "OPEN").count();
    let claimed_calls_cnt = state.calls.iter().filter(|c| c.status == "CLAIMED").count();
    let active_holds_cnt = state.holds.iter().filter(|h| h.status == "ACTIVE").count();
    let failed_checks = state.fai_records.iter().filter(|f| !f.passed).count();
    let qual_tickets = state
        .tickets
        .iter()
        .filter(|t| t.category == "QUALITY" && t.status != "CLOSED")
        .count();

    ui.horizontal_wrapped(|ui| {
        let calls_lbl = if open_calls_cnt > 0 {
            format!("📞 Beérkező Kérések ({open_calls_cnt} új / {claimed_calls_cnt} folyamatban)")
        } else {
            format!("📞 Beérkező Kérések ({claimed_calls_cnt})")
        };
        if ui
            .selectable_label(state.sub_tab == MeoSubTab::Calls, calls_lbl)
            .clicked()
        {
            state.sub_tab = MeoSubTab::Calls;
        }
        if ui
            .selectable_label(state.sub_tab == MeoSubTab::Inspect, "🔍 Bevizsgálás & Jegyzőkönyv")
            .clicked()
        {
            state.sub_tab = MeoSubTab::Inspect;
        }
        if ui
            .selectable_label(
                state.sub_tab == MeoSubTab::Quarantine,
                format!("⛔ Zárolások / Karantén ({active_holds_cnt})"),
            )
            .clicked()
        {
            state.sub_tab = MeoSubTab::Quarantine;
            let _ = state.load_related(api);
        }
        if ui
            .selectable_label(
                state.sub_tab == MeoSubTab::LogAndTickets,
                format!("📋 Napló, Pareto & Ticketek ({qual_tickets})"),
            )
            .clicked()
        {
            state.sub_tab = MeoSubTab::LogAndTickets;
        }
        if ui.button("↻ Frissítés").clicked() {
            let _ = state.refresh(api);
        }
        ui.separator();
        pill_badge(
            ui,
            &format!("Nyitott kérés: {open_calls_cnt}"),
            if open_calls_cnt > 0 { p.red } else { p.green },
            p,
        );
        pill_badge(
            ui,
            &format!("Aktív zárolás: {active_holds_cnt}"),
            if active_holds_cnt > 0 { p.red } else { p.green },
            p,
        );
        pill_badge(
            ui,
            &format!("Megtagadott vizsgálat: {failed_checks}"),
            if failed_checks > 0 { p.amber } else { p.green },
            p,
        );
    });

    ui.add_space(6.0);

    match state.sub_tab {
        MeoSubTab::Calls => {
            card_frame(p).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("📞 BEÉRKEZŐ MEO ELLENŐRZÉSI KÉRÉSEK / BEHÍVÁSOK")
                            .strong()
                            .size(13.0)
                            .color(p.accent),
                    );
                    ui.separator();
                    for (code, lbl) in [
                        ("ACTIVE", "Aktívak (Nyitott + Felvett)"),
                        ("OPEN", "Csak várakozó (Nyitott)"),
                        ("MINE", "Saját felvett munkáim"),
                        ("COMPLETED", "Jegyzőkönyvezett / Lezárt"),
                        ("ALL", "Összes"),
                    ] {
                        if ui
                            .selectable_label(state.calls_filter == code, lbl)
                            .clicked()
                        {
                            state.calls_filter = code.into();
                        }
                    }
                });
                ui.label(
                    egui::RichText::new("Minden termelési dolgozó és műszakvezető által küldött kérés azonnal megjelenik minden MEO ellenőrnek. A '✋ Felveszem' gombbal jelezd a többieknek, hogy elindultál ellenőrizni, majd a '📝 Jegyzőkönyvezés' gombbal végezd el és zárd le a MEO feladatot.")
                        .size(11.5)
                        .color(p.text_secondary),
                );
                ui.separator();

                let filtered: Vec<MeoCallDto> = state
                    .calls
                    .iter()
                    .filter(|c| match state.calls_filter.as_str() {
                        "OPEN" => c.status == "OPEN",
                        "MINE" => {
                            c.status == "CLAIMED"
                                && c.claimed_by_code.as_deref() == Some(my_code)
                        }
                        "COMPLETED" => c.status == "COMPLETED" || c.status == "CANCELLED",
                        "ALL" => true,
                        _ => c.status == "OPEN" || c.status == "CLAIMED",
                    })
                    .cloned()
                    .collect();

                if filtered.is_empty() {
                    ui.add_space(10.0);
                    ui.colored_label(
                        p.text_secondary,
                        "Ebben a szűrésben jelenleg nincs MEO ellenőrzési kérés.",
                    );
                    ui.add_space(10.0);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("meo_calls_scroll")
                        .max_height(520.0)
                        .show(ui, |ui| {
                            for call in filtered {
                                card_frame(p).show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        let (p_col, p_lbl) = match call.priority.as_str() {
                                            "CRITICAL" => (p.red, "🔥 KRITIKUS"),
                                            "URGENT" => (p.amber, "⚡ SÜRGŐS"),
                                            _ => (p.accent, "● NORMÁL"),
                                        };
                                        pill_badge(ui, p_lbl, p_col, p);

                                        let (s_col, s_lbl) = match call.status.as_str() {
                                            "OPEN" => (p.amber, "🟡 NYITOTT — MEO-ra vár".to_string()),
                                            "CLAIMED" => (
                                                p.accent,
                                                format!(
                                                    "🔵 FELVETTE: {} ({})",
                                                    call.claimed_by_name.as_deref().unwrap_or("MEO"),
                                                    call.claimed_by_code.as_deref().unwrap_or("-")
                                                ),
                                            ),
                                            "COMPLETED" => match call.resolution_status.as_deref() {
                                                Some("HOLD") => (p.red, "🔴 JEGYZŐKÖNYVEZVE + ZÁROLVA".to_string()),
                                                Some("FAILED") => (p.red, "❌ JEGYZŐKÖNYVEZVE — HIBA".to_string()),
                                                _ => (p.green, "🟢 JEGYZŐKÖNYVEZVE OK".to_string()),
                                            },
                                            _ => (p.text_secondary, "⚪ Visszavonva".to_string()),
                                        };
                                        pill_badge(ui, &s_lbl, s_col, p);

                                        let scope_lbl = if let (Some(n), Some(nm)) = (call.op_number, &call.op_name) {
                                            format!("GYR {} | {}. {} | {} ({})", call.gyr_number, n, nm, call.item_code, call.item_name)
                                        } else {
                                            format!("TELJES GYR {} | {} ({})", call.gyr_number, call.item_code, call.item_name)
                                        };
                                        ui.label(egui::RichText::new(scope_lbl).strong().size(13.0));
                                    });

                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Üzem / Terminál: {} ({})  •  Kérte: {} ({})  •  Idő: {}",
                                            call.workstation_code,
                                            call.terminal_name,
                                            call.requested_by_name,
                                            call.requested_by_code,
                                            call.requested_at.with_timezone(&chrono::Local).format("%m.%d %H:%M")
                                        ))
                                        .size(11.5)
                                        .color(p.text_secondary),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("Ok / Megjegyzés: {}", call.reason))
                                            .size(12.5)
                                            .color(p.text_primary),
                                    );
                                    if let Some(note) = &call.resolution_note {
                                        if !note.trim().is_empty() {
                                            ui.label(
                                                egui::RichText::new(format!("MEO Eredmény: {note}"))
                                                    .size(11.5)
                                                    .color(p.green),
                                            );
                                        }
                                    }

                                    ui.horizontal_wrapped(|ui| {
                                        if call.status == "OPEN" && can_inspect {
                                            if ui
                                                .button(
                                                    egui::RichText::new("✋ Felveszem (Elindulok ellenőrizni)")
                                                        .strong()
                                                        .color(p.accent),
                                                )
                                                .clicked()
                                            {
                                                match api.post::<_, MeoCallDto>(
                                                    &format!("/api/v1/meo/calls/{}/claim", call.id),
                                                    &json!({}),
                                                ) {
                                                    Ok(_) => {
                                                        let _ = state.refresh(api);
                                                        action = MeoAction::Toast(
                                                            format!("MEO kérés #{} felvéve (GYR {})!", call.id, call.gyr_number),
                                                            false,
                                                        );
                                                    }
                                                    Err(e) => action = MeoAction::Toast(e, true),
                                                }
                                            }
                                        }
                                        if (call.status == "OPEN" || call.status == "CLAIMED") && can_inspect {
                                            let is_mine_or_open = call.status == "OPEN"
                                                || call.claimed_by_code.as_deref() == Some(my_code);
                                            if ui
                                                .button(
                                                    egui::RichText::new("📝 Jegyzőkönyvezés & MEO feladatok")
                                                        .strong()
                                                        .color(p.green),
                                                )
                                                .clicked()
                                            {
                                                if call.status == "OPEN" {
                                                    let _ = api.post::<_, MeoCallDto>(
                                                        &format!("/api/v1/meo/calls/{}/claim", call.id),
                                                        &json!({}),
                                                    );
                                                    let _ = state.refresh(api);
                                                }
                                                state.active_call_id = Some(call.id);
                                                if let Some(oid) = call.operation_id {
                                                    state.selected_op_id = Some(oid);
                                                    state.op_search.clear();
                                                } else {
                                                    state.op_search = call.gyr_number.clone();
                                                    if let Some(first_op) = state
                                                        .operations
                                                        .iter()
                                                        .find(|o| o.gyr_id == call.gyr_id)
                                                    {
                                                        state.selected_op_id = Some(first_op.id);
                                                    }
                                                }
                                                state.insp_note = format!("Kérés #{}: {}", call.id, call.reason);
                                                state.sub_tab = MeoSubTab::Inspect;
                                                if !is_mine_or_open {
                                                    action = MeoAction::Toast(
                                                        "Figyelem: másik MEO-s vette fel korábban, de admin/felülbírálatként megnyitva.".into(),
                                                        false,
                                                    );
                                                }
                                            }
                                        }
                                        if call.status == "CLAIMED"
                                            && (call.claimed_by_code.as_deref() == Some(my_code) || can_quarantine)
                                        {
                                            if ui.small_button("↩ Visszaadás közösbe").clicked() {
                                                match api.post::<_, MeoCallDto>(
                                                    &format!("/api/v1/meo/calls/{}/release", call.id),
                                                    &json!({}),
                                                ) {
                                                    Ok(_) => {
                                                        if state.active_call_id == Some(call.id) {
                                                            state.active_call_id = None;
                                                        }
                                                        let _ = state.refresh(api);
                                                        action = MeoAction::Toast("MEO kérés visszaadva a közös listára.".into(), false);
                                                    }
                                                    Err(e) => action = MeoAction::Toast(e, true),
                                                }
                                            }
                                        }
                                        if call.status == "OPEN" && can_inspect {
                                            if ui.small_button("✖ Törlés / Visszavonás").clicked() {
                                                match api.post::<_, MeoCallDto>(
                                                    &format!("/api/v1/meo/calls/{}/cancel", call.id),
                                                    &json!({}),
                                                ) {
                                                    Ok(_) => {
                                                        let _ = state.refresh(api);
                                                        action = MeoAction::Toast("MEO kérés visszavonva.".into(), false);
                                                    }
                                                    Err(e) => action = MeoAction::Toast(e, true),
                                                }
                                            }
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                }
            });
        }
        MeoSubTab::Inspect => {
            if let Some(cid) = state.active_call_id {
                if let Some(ac) = state.calls.iter().find(|c| c.id == cid).cloned() {
                    card_frame(p).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pill_badge(ui, &format!("📋 AKTÍV MEO KÉRÉS #{}", ac.id), p.accent, p);
                            ui.label(
                                egui::RichText::new(format!(
                                    "GYR {} ({}) | Kérte: {} — '{}' | A vizsgálat elmentése automatikusan jegyzőkönyvezi és lezárja ezt a kérést!",
                                    ac.gyr_number, ac.workstation_code, ac.requested_by_name, ac.reason
                                ))
                                .strong(),
                            );
                            if ui.small_button("Leválasztás").clicked() {
                                state.active_call_id = None;
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            }
            ui.columns(2, |cols| {
                // Bal oldal: Műveletek & Gyártások kereshető listája
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("TERMÉKEK & GYÁRTÁSI MŰVELETEK")
                                .strong()
                                .size(12.5)
                                .color(p.accent),
                        );
                        ui.add_sized(
                            [200.0, 22.0],
                            egui::TextEdit::singleline(&mut state.op_search)
                                .hint_text("Keresés GYR / Cikk / Üzem..."),
                        );
                    });
                    ui.separator();
                    let q = state.op_search.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .id_salt("meo_ops_list")
                        .max_height(460.0)
                        .show(ui, |ui| {
                            for op in state.operations.iter() {
                                let hay = format!(
                                    "{} {} {} {} {} {}",
                                    op.gyr_number,
                                    op.gyr_id,
                                    op.item_code,
                                    op.item_name,
                                    op.op_name,
                                    op.workstation_code
                                )
                                .to_lowercase();
                                if !q.is_empty() && !hay.contains(&q) {
                                    continue;
                                }
                                let is_sel = state.selected_op_id == Some(op.id);
                                let held = op.quality_hold_reason.is_some();
                                let row_lbl = format!(
                                    "GYR {} | {} ({}) — {}. {} @ {} [Ny:{:.0}/Kész:{:.0}]",
                                    op.gyr_number,
                                    op.item_code,
                                    op.item_name,
                                    op.op_number,
                                    op.op_name,
                                    op.workstation_code,
                                    op.open_qty,
                                    op.completed_qty
                                );
                                ui.horizontal_wrapped(|ui| {
                                    if held {
                                        pill_badge(ui, "ZÁROLVA", p.red, p);
                                    } else if op.fai_passed {
                                        pill_badge(ui, "MEO OK", p.green, p);
                                    }
                                    if ui.selectable_label(is_sel, row_lbl).clicked() {
                                        state.selected_op_id = Some(op.id);
                                    }
                                });
                                if let Some(hr) = &op.quality_hold_reason {
                                    ui.label(
                                        egui::RichText::new(format!("   ⛔ {hr}"))
                                            .size(10.5)
                                            .color(p.red),
                                    );
                                }
                            }
                        });
                });

                // Jobb oldal: Próbaszerű MEO bevizsgálás & Azonnali hiba / zárolás
                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(
                        egui::RichText::new("PRÓBASZERŰ BEVIZSGÁLÁS / JÓVÁHAGYÁS / HIBAJELENTÉS")
                            .strong()
                            .size(12.5)
                            .color(p.accent),
                    );
                    ui.separator();

                    let sel_op = state
                        .selected_op_id
                        .and_then(|id| state.operations.iter().find(|o| o.id == id))
                        .cloned();
                    if let Some(op) = sel_op {
                        ui.label(
                            egui::RichText::new(format!(
                                "Termék: {} — {} | GYR {} (ID: {})",
                                op.item_code, op.item_name, op.gyr_number, op.gyr_id
                            ))
                            .strong(),
                        );
                        ui.label(format!(
                            "Művelet: {}. {} | Üzemrész: {} | Kész: {:.0} / Nyitott: {:.0} {}",
                            op.op_number,
                            op.op_name,
                            op.workstation_code,
                            op.completed_qty,
                            op.open_qty,
                            op.unit
                        ));
                        if let Some(hr) = &op.quality_hold_reason {
                            ui.colored_label(p.red, format!("⛔ AKTÍV ZÁROLÁS: {hr}"));
                        }
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.label("Vizsgálat típusa:");
                            egui::ComboBox::from_id_salt("meo_kind_combo")
                                .selected_text(hu_insp_kind(&state.insp_kind))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut state.insp_kind,
                                        "SAMPLING".into(),
                                        "Próbaszerű szúrópróba",
                                    );
                                    ui.selectable_value(
                                        &mut state.insp_kind,
                                        "FIRST_ARTICLE".into(),
                                        "Első darab (FAI)",
                                    );
                                    ui.selectable_value(
                                        &mut state.insp_kind,
                                        "FINAL".into(),
                                        "Végátvétel",
                                    );
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label("Mintadarabszám (db):");
                            ui.add_sized(
                                [75.0, 22.0],
                                egui::TextEdit::singleline(&mut state.sample_qty),
                            );
                            ui.label("Hibás darab (db):");
                            ui.add_sized(
                                [75.0, 22.0],
                                egui::TextEdit::singleline(&mut state.defect_qty),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("Mért érték / Eredmény:");
                            ui.add_sized(
                                [250.0, 22.0],
                                egui::TextEdit::singleline(&mut state.measured_val),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("MEO Megjegyzés / Hiba leírás:");
                            ui.add_sized(
                                [250.0, 22.0],
                                egui::TextEdit::singleline(&mut state.insp_note),
                            );
                        });

                        // Paraméteres tűrésmezős mérési jellemzők ehhez a cikkhez/művelethez
                        let op_specs: Vec<MeoSpecPointDto> = state
                            .spec_points
                            .iter()
                            .filter(|s| {
                                s.item_code == op.item_code
                                    && s.op_number.map(|n| n == op.op_number).unwrap_or(true)
                            })
                            .cloned()
                            .collect();
                        ui.separator();
                        ui.label(
                            egui::RichText::new("📏 TŰRÉSMEZŐS MÉRÉSI PONTOK (automatikus kiértékelés)")
                                .strong()
                                .size(11.5)
                                .color(p.accent),
                        );
                        let mut collected_meas = Vec::new();
                        let mut any_out_of_tol = false;
                        for sp in &op_specs {
                            let val_str = state
                                .spec_meas_inputs
                                .entry(sp.id)
                                .or_insert_with(|| format!("{:.2}", sp.nominal_val));
                            let parsed_opt = val_str.trim().replace(',', ".").parse::<f64>().ok();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new(format!("{}:", sp.param_name)).strong());
                                ui.add_sized([70.0, 20.0], egui::TextEdit::singleline(val_str));
                                ui.label(format!(
                                    "{}  [Névleges: {:.2} | Tűrés: {:.2} .. {:.2}]",
                                    sp.unit, sp.nominal_val, sp.min_val, sp.max_val
                                ));
                                if let Some(mv) = parsed_opt {
                                    let in_tol = mv >= sp.min_val && mv <= sp.max_val;
                                    if !in_tol {
                                        any_out_of_tol = true;
                                    }
                                    ui.colored_label(
                                        if in_tol { p.green } else { p.red },
                                        if in_tol { "✓ OK" } else { "✕ TŰRÉSEN KÍVÜL" },
                                    );
                                    collected_meas.push(MeoMeasurementInput {
                                        param_name: sp.param_name.clone(),
                                        nominal_val: sp.nominal_val,
                                        min_val: sp.min_val,
                                        max_val: sp.max_val,
                                        measured_val: mv,
                                        unit: sp.unit.clone(),
                                    });
                                }
                            });
                        }
                        if any_out_of_tol {
                            ui.colored_label(p.red, "⚠ Legalább egy mért jellemző tűrésen kívül esik!");
                        }
                        if can_inspect {
                            ui.horizontal_wrapped(|ui| {
                                ui.add_sized([120.0, 20.0], egui::TextEdit::singleline(&mut state.new_spec_name).hint_text("Új mérőpont neve"));
                                ui.add_sized([50.0, 20.0], egui::TextEdit::singleline(&mut state.new_spec_nom).hint_text("Névleges"));
                                ui.add_sized([50.0, 20.0], egui::TextEdit::singleline(&mut state.new_spec_min).hint_text("Min"));
                                ui.add_sized([50.0, 20.0], egui::TextEdit::singleline(&mut state.new_spec_max).hint_text("Max"));
                                ui.add_sized([36.0, 20.0], egui::TextEdit::singleline(&mut state.new_spec_unit).hint_text("mm"));
                                if ui.small_button("+ Tűrés hozzáadás").clicked() && !state.new_spec_name.trim().is_empty() {
                                    let req = UpsertMeoSpecPointRequest {
                                        item_code: op.item_code.clone(),
                                        op_number: Some(op.op_number),
                                        param_name: state.new_spec_name.clone(),
                                        nominal_val: state.new_spec_nom.replace(',', ".").parse().unwrap_or(0.0),
                                        min_val: state.new_spec_min.replace(',', ".").parse().unwrap_or(0.0),
                                        max_val: state.new_spec_max.replace(',', ".").parse().unwrap_or(0.0),
                                        unit: state.new_spec_unit.clone(),
                                    };
                                    if api.post::<_, MeoSpecPointDto>("/api/v1/meo/specs", &req).is_ok() {
                                        state.new_spec_name.clear();
                                        let _ = state.refresh(api);
                                    }
                                }
                            });
                        }

                        ui.separator();
                        ui.label(
                            egui::RichText::new("Ha nem felelt meg (Megtagadás / Hiba esetén):")
                                .size(11.5)
                                .color(p.amber),
                        );
                        ui.checkbox(
                            &mut state.fail_open_ticket,
                            "🎫 Minőségi hibaticket (QUALITY / Sürgős) automatikus nyitása",
                        );
                        if can_quarantine {
                            ui.checkbox(
                                &mut state.fail_place_hold,
                                "⛔ Azonnali minőségi zárolás elrendelése",
                            );
                            if state.fail_place_hold {
                                ui.horizontal(|ui| {
                                    ui.label("Zárolási kör:");
                                    egui::ComboBox::from_id_salt("meo_fail_scope")
                                        .selected_text(hu_scope_type(&state.fail_hold_scope))
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut state.fail_hold_scope,
                                                "WORK_ORDER".into(),
                                                "Adott gyártás (GYR)",
                                            );
                                            ui.selectable_value(
                                                &mut state.fail_hold_scope,
                                                "ITEM".into(),
                                                "Teljes termék (Cikk)",
                                            );
                                            ui.selectable_value(
                                                &mut state.fail_hold_scope,
                                                "OPERATION".into(),
                                                "Csak ez a művelet",
                                            );
                                        });
                                });
                                ui.checkbox(
                                    &mut state.fail_cascade_related,
                                    "🔗 Kapcsolódó termékek / testvér gyártások automatikus zárolása",
                                );
                            }
                        }

                        ui.add_space(8.0);
                        if can_inspect {
                            let sample_q = state.sample_qty.trim().replace(',', ".").parse::<f64>().unwrap_or(1.0);
                            let defect_q = state.defect_qty.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .button(
                                        egui::RichText::new("✓ MEO Jóváhagyás (Megfelelt)")
                                            .strong()
                                            .color(p.green),
                                    )
                                    .clicked()
                                {
                                    let req = ApproveFaiRequest {
                                        operation_id: op.id,
                                        workstation_code: op.workstation_code.clone(),
                                        inspection_kind: Some(state.insp_kind.clone()),
                                        sample_qty: Some(sample_q),
                                        defect_qty: Some(0.0),
                                        measured_value: state.measured_val.clone(),
                                        tolerance_note: if state.insp_note.trim().is_empty() {
                                            None
                                        } else {
                                            Some(state.insp_note.clone())
                                        },
                                        passed: true,
                                        approver_pin_or_qr: None,
                                        create_ticket: false,
                                        place_hold: false,
                                        hold_scope_type: None,
                                        cascade_related: false,
                                        measurements: collected_meas.clone(),
                                        meo_request_id: state.active_call_id,
                                    };
                                    match api.post::<_, FaiRecordDto>("/api/v1/mes/fai/approve", &req) {
                                        Ok(_) => {
                                            state.active_call_id = None;
                                            let _ = state.refresh(api);
                                            action = MeoAction::Toast(
                                                format!("MEO vizsgálat jóváhagyva és jegyzőkönyvezve: GYR {} / {}", op.gyr_number, op.op_name),
                                                false,
                                            );
                                        }
                                        Err(e) => action = MeoAction::Toast(e, true),
                                    }
                                }

                                if ui
                                    .button(
                                        egui::RichText::new("✕ Hiba jelentése / Megtagadás")
                                            .strong()
                                            .color(p.red),
                                    )
                                    .clicked()
                                {
                                    let req = ApproveFaiRequest {
                                        operation_id: op.id,
                                        workstation_code: op.workstation_code.clone(),
                                        inspection_kind: Some(state.insp_kind.clone()),
                                        sample_qty: Some(sample_q),
                                        defect_qty: Some(defect_q.max(1.0)),
                                        measured_value: state.measured_val.clone(),
                                        tolerance_note: if state.insp_note.trim().is_empty() {
                                            Some("MEO hiba jelentve".into())
                                        } else {
                                            Some(state.insp_note.clone())
                                        },
                                        passed: false,
                                        approver_pin_or_qr: None,
                                        create_ticket: state.fail_open_ticket,
                                        place_hold: can_quarantine && state.fail_place_hold,
                                        hold_scope_type: Some(state.fail_hold_scope.clone()),
                                        cascade_related: can_quarantine && state.fail_place_hold && state.fail_cascade_related,
                                        measurements: collected_meas.clone(),
                                        meo_request_id: state.active_call_id,
                                    };
                                    match api.post::<_, FaiRecordDto>("/api/v1/mes/fai/approve", &req) {
                                        Ok(rec) => {
                                            state.active_call_id = None;
                                            let _ = state.refresh(api);
                                            let msg = if rec.hold_id.is_some() {
                                                "MEO hiba rögzítve + Zárolás elrendelve!"
                                            } else {
                                                "MEO minőségi hiba rögzítve!"
                                            };
                                            action = MeoAction::Toast(msg.into(), true);
                                        }
                                        Err(e) => action = MeoAction::Toast(e, true),
                                    }
                                }
                            });
                        } else {
                            ui.colored_label(p.text_secondary, "Csak 'meo.inspect' jogosultsággal rögzíthető vizsgálat.");
                        }

                        ui.add_space(6.0);
                        if ui.small_button("⛔ Ugrás ennek a terméknek/GYR-nek a kézi zárolásához →").clicked() {
                            state.hold_scope_type = "WORK_ORDER".into();
                            state.hold_scope_ref = op.gyr_id.clone();
                            state.hold_display_label = format!("GYR {} ({} — {})", op.gyr_number, op.item_code, op.item_name);
                            let _ = state.load_related(api);
                            state.sub_tab = MeoSubTab::Quarantine;
                        }
                    } else {
                        ui.label("Válassz egy terméket vagy műveletet a bal oldali listából.");
                    }
                });
            });
        }

        MeoSubTab::Quarantine => {
            if can_quarantine {
                card_frame(p).show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("ÚJ MEO ZÁROLÁS / KARANTÉN (Termék, Gyártás, Művelet, LOT + Kapcsolódó tételek)")
                            .strong()
                            .size(12.5)
                            .color(p.red),
                    );
                    ui.add_space(4.0);

                    ui.horizontal_wrapped(|ui| {
                        ui.label("Hatókör:");
                        let mut changed_scope = false;
                        egui::ComboBox::from_id_salt("hold_scope_combo")
                            .selected_text(hu_scope_type(&state.hold_scope_type))
                            .show_ui(ui, |ui| {
                                for (k, lbl) in [
                                    ("WORK_ORDER", "Gyártás (GYR)"),
                                    ("ITEM", "Termék (Teljes cikkszám)"),
                                    ("OPERATION", "Művelet ID"),
                                    ("LOT", "Sarzs / LOT"),
                                ] {
                                    if ui.selectable_label(state.hold_scope_type == k, lbl).clicked() {
                                        state.hold_scope_type = k.into();
                                        changed_scope = true;
                                    }
                                }
                            });

                        ui.label("Cél:");
                        match state.hold_scope_type.as_str() {
                            "ITEM" => {
                                egui::ComboBox::from_id_salt("hold_item_pick")
                                    .width(260.0)
                                    .selected_text(&state.hold_scope_ref)
                                    .show_ui(ui, |ui| {
                                        for it in &state.items {
                                            if ui
                                                .selectable_label(
                                                    state.hold_scope_ref == it.code,
                                                    format!("{} — {}", it.code, it.name),
                                                )
                                                .clicked()
                                            {
                                                state.hold_scope_ref = it.code.clone();
                                                state.hold_display_label = format!("{} — {}", it.code, it.name);
                                                changed_scope = true;
                                            }
                                        }
                                    });
                            }
                            "WORK_ORDER" => {
                                egui::ComboBox::from_id_salt("hold_wo_pick")
                                    .width(260.0)
                                    .selected_text(&state.hold_scope_ref)
                                    .show_ui(ui, |ui| {
                                        for wo in &state.work_orders {
                                            if ui
                                                .selectable_label(
                                                    state.hold_scope_ref == wo.gyr_id,
                                                    format!("GYR {} ({} — {})", wo.gyr_number, wo.item_code, wo.item_name),
                                                )
                                                .clicked()
                                            {
                                                state.hold_scope_ref = wo.gyr_id.clone();
                                                state.hold_display_label = format!("GYR {} ({})", wo.gyr_number, wo.item_code);
                                                changed_scope = true;
                                            }
                                        }
                                    });
                            }
                            "LOT" => {
                                egui::ComboBox::from_id_salt("hold_lot_pick")
                                    .width(240.0)
                                    .selected_text(&state.hold_scope_ref)
                                    .show_ui(ui, |ui| {
                                        for l in &state.lots {
                                            if ui
                                                .selectable_label(
                                                    state.hold_scope_ref == l.lot_ref,
                                                    format!("{} — {} @ {}", l.lot_ref, l.item_code, l.warehouse_code),
                                                )
                                                .clicked()
                                            {
                                                state.hold_scope_ref = l.lot_ref.clone();
                                                state.hold_display_label = format!("LOT {} ({})", l.lot_ref, l.item_code);
                                                changed_scope = true;
                                            }
                                        }
                                    });
                            }
                            _ => {}
                        }
                        ui.add_sized(
                            [150.0, 22.0],
                            egui::TextEdit::singleline(&mut state.hold_scope_ref).hint_text("Kód / GYR / ID"),
                        );
                        if ui.button("🔍 Kapcsolódó tételek betöltése").clicked() || changed_scope {
                            let _ = state.load_related(api);
                        }
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.label("Zárolás oka:");
                        ui.add_sized(
                            [320.0, 22.0],
                            egui::TextEdit::singleline(&mut state.hold_reason)
                                .hint_text("pl. Krimpelési / szigetelési hiba, hibás alapanyag sarzs..."),
                        );
                        egui::ComboBox::from_id_salt("hold_sev_combo")
                            .selected_text(if state.hold_severity == "SCRAP_RISK" { "Kritikus / Selejt-veszély" } else { "Minőségi zárolás" })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.hold_severity, "HOLD".into(), "Minőségi zárolás");
                                ui.selectable_value(&mut state.hold_severity, "SCRAP_RISK".into(), "Kritikus / Selejt-veszély");
                            });
                        ui.checkbox(&mut state.hold_open_ticket, "🎫 Minőségi ticket nyitása");
                    });

                    // Kapcsolódó tételek (beépülő alkatrészek, szülő termékek, testvér GYR-ek, LOT-ok)
                    if !state.related_candidates.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Kapcsolódó tételek (bejelölve együtt zárolhatók):")
                                    .strong()
                                    .size(11.5)
                                    .color(p.amber),
                            );
                            if ui.small_button("✓ Mind kijelöl").clicked() {
                                for (idx, c) in state.related_candidates.iter().enumerate() {
                                    if !c.already_held {
                                        state.selected_related[idx] = true;
                                    }
                                }
                            }
                            if ui.small_button("Kijelölés törlése").clicked() {
                                for v in &mut state.selected_related {
                                    *v = false;
                                }
                            }
                        });
                        egui::ScrollArea::vertical()
                            .id_salt("meo_related_scroll")
                            .max_height(110.0)
                            .show(ui, |ui| {
                                for (idx, c) in state.related_candidates.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if c.already_held {
                                            pill_badge(ui, "Már zárolva", p.red, p);
                                        } else {
                                            ui.checkbox(&mut state.selected_related[idx], "");
                                        }
                                        ui.label(format!(
                                            "[{}] {} — {}",
                                            hu_scope_type(&c.scope_type),
                                            c.display_label,
                                            c.relation_reason
                                        ));
                                    });
                                }
                            });
                    }

                    // Tetszőleges extra cél hozzáadása ("vagy egy hozzátartozó termékét vagy bármit")
                    ui.horizontal_wrapped(|ui| {
                        ui.label("További tetszőleges tétel hozzáadása:");
                        egui::ComboBox::from_id_salt("custom_extra_scope")
                            .selected_text(hu_scope_type(&state.custom_extra_scope))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.custom_extra_scope, "ITEM".into(), "Termék");
                                ui.selectable_value(&mut state.custom_extra_scope, "WORK_ORDER".into(), "Gyártás (GYR)");
                                ui.selectable_value(&mut state.custom_extra_scope, "LOT".into(), "LOT");
                            });
                        ui.add_sized(
                            [160.0, 22.0],
                            egui::TextEdit::singleline(&mut state.custom_extra_ref).hint_text("Cikkszám / GYR / LOT"),
                        );
                        if ui.small_button("+ Hozzáad").clicked() && !state.custom_extra_ref.trim().is_empty() {
                            state.custom_extras.push(CreateHoldTargetDto {
                                scope_type: state.custom_extra_scope.clone(),
                                scope_ref: state.custom_extra_ref.trim().to_string(),
                                display_label: None,
                            });
                            state.custom_extra_ref.clear();
                        }
                        if !state.custom_extras.is_empty() {
                            ui.label(format!("Extra kijelölt: {} db", state.custom_extras.len()));
                            if ui.small_button("Töröl").clicked() {
                                state.custom_extras.clear();
                            }
                        }
                    });

                    ui.add_space(6.0);
                    if ui
                        .button(egui::RichText::new("⛔ Zárolás elrendelése").strong().color(p.red))
                        .clicked()
                    {
                        let mut targets: Vec<CreateHoldTargetDto> = state
                            .related_candidates
                            .iter()
                            .enumerate()
                            .filter(|(i, c)| !c.already_held && state.selected_related.get(*i).copied().unwrap_or(false))
                            .map(|(_, c)| CreateHoldTargetDto {
                                scope_type: c.scope_type.clone(),
                                scope_ref: c.scope_ref.clone(),
                                display_label: Some(c.display_label.clone()),
                            })
                            .collect();
                        targets.extend(state.custom_extras.clone());

                        let req = CreateQualityHoldRequest {
                            scope_type: state.hold_scope_type.clone(),
                            scope_ref: state.hold_scope_ref.trim().to_string(),
                            display_label: if state.hold_display_label.trim().is_empty() {
                                None
                            } else {
                                Some(state.hold_display_label.clone())
                            },
                            reason: state.hold_reason.clone(),
                            severity: Some(state.hold_severity.clone()),
                            create_ticket: state.hold_open_ticket,
                            related_targets: targets,
                        };
                        match api.post::<_, Vec<QualityHoldDto>>("/api/v1/meo/holds", &req) {
                            Ok(created) => {
                                state.hold_reason.clear();
                                state.custom_extras.clear();
                                let _ = state.refresh(api);
                                let _ = state.load_related(api);
                                action = MeoAction::Toast(
                                    format!("{} db MEO zárolás aktiválva! Az érintett gyártások azonnal tiltva lettek.", created.len()),
                                    false,
                                );
                            }
                            Err(e) => action = MeoAction::Toast(e, true),
                        }
                    }
                });
                ui.add_space(6.0);
            }

            // Aktív és előzmény zárolások táblázata
            card_frame(p).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("ZÁROLÁSOK / KARANTÉN LISTÁJA").strong().size(12.5).color(p.accent));
                    for (st, lbl) in [("ACTIVE", "Aktívak"), ("ALL", "Összes előzmény")] {
                        if ui.selectable_label(state.hold_filter_status == st, lbl).clicked() {
                            state.hold_filter_status = st.into();
                            let _ = state.refresh(api);
                        }
                    }
                    ui.separator();
                    ui.add_sized(
                        [220.0, 22.0],
                        egui::TextEdit::singleline(&mut state.release_note).hint_text("Feloldási megjegyzés..."),
                    );
                    ui.checkbox(&mut state.release_children, "Kapcsolt zárolások együttes feloldása");
                });
                ui.separator();
                egui::ScrollArea::horizontal().id_salt("meo_holds_hscroll").show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("meo_holds_vscroll").max_height(300.0).show(ui, |ui| {
                        egui::Grid::new("meo_holds_grid").striped(true).spacing([6.0, 5.0]).show(ui, |ui| {
                            let w = resizable_table_header(
                                ui,
                                "meo_holds_grid",
                                &[
                                    ("ID", 45.0),
                                    ("Állapot", 85.0),
                                    ("Hatókör", 110.0),
                                    ("Érintett tétel / GYR", 210.0),
                                    ("Zárolás oka", 240.0),
                                    ("Elrendelte / Idő", 170.0),
                                    ("Művelet / Feloldás", 160.0),
                                ],
                                p,
                            );
                            for h in state.holds.clone() {
                                col_cell(ui, w[0], |ui| {
                                    ui.label(egui::RichText::new(format!("#{}", h.id)).monospace());
                                });
                                col_cell(ui, w[1], |ui| {
                                    let is_act = h.status == "ACTIVE";
                                    pill_badge(
                                        ui,
                                        if is_act { "ZÁROLVA" } else { "FELOLDVA" },
                                        if is_act { p.red } else { p.green },
                                        p,
                                    );
                                });
                                col_cell(ui, w[2], |ui| {
                                    ui.label(hu_scope_type(&h.scope_type));
                                });
                                col_cell(ui, w[3], |ui| {
                                    ui.label(egui::RichText::new(&h.display_label).strong());
                                });
                                col_cell(ui, w[4], |ui| {
                                    ui.label(&h.reason);
                                });
                                col_cell(ui, w[5], |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} ({})",
                                            h.created_by_name,
                                            h.created_at.format("%m-%d %H:%M")
                                        ))
                                        .size(11.0),
                                    );
                                });
                                col_cell(ui, w[6], |ui| {
                                    if h.status == "ACTIVE" && can_quarantine {
                                        if ui.button(egui::RichText::new("🔓 Feloldás").color(p.green)).clicked() {
                                            let note = if state.release_note.trim().is_empty() {
                                                None
                                            } else {
                                                Some(state.release_note.clone())
                                            };
                                            match api.post::<_, serde_json::Value>(
                                                &format!("/api/v1/meo/holds/{}/release", h.id),
                                                &ReleaseQualityHoldRequest {
                                                    release_note: note,
                                                    release_children: state.release_children,
                                                },
                                            ) {
                                                Ok(_) => {
                                                    let _ = state.refresh(api);
                                                    action = MeoAction::Toast(format!("#{} zárolás feloldva!", h.id), false);
                                                }
                                                Err(e) => action = MeoAction::Toast(e, true),
                                            }
                                        }
                                    } else if let Some(rn) = &h.release_note {
                                        ui.label(egui::RichText::new(rn).size(10.5).color(p.text_secondary));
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

        MeoSubTab::LogAndTickets => {
            // Selejt Pareto sávdiagram + nyomtatható jegyzőkönyv export
            card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("📊 SELEJT-OK PARETO ELEMZÉS (Gyakoriság szerinti rangsor)").strong().size(12.5).color(p.amber));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("🖨 Minőségi Jegyzőkönyv Export (HTML)").clicked() {
                            let mut rows_html = String::new();
                            for f in &state.fai_records {
                                let st_txt = if f.passed { "MEGFELELT" } else { "HIBÁS" };
                                let meas_txt = f
                                    .measurements
                                    .iter()
                                    .map(|m| format!("{}: {:.2} {} [{:.2}..{:.2}] {}", m.param_name, m.measured_val, m.unit, m.min_val, m.max_val, if m.in_tolerance { "OK" } else { "NOK" }))
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                rows_html.push_str(&format!(
                                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.0} / {:.0}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                                    f.approved_at.format("%Y-%m-%d %H:%M"),
                                    f.gyr_number.as_deref().unwrap_or(&f.gyr_id),
                                    f.item_code.as_deref().unwrap_or("-"),
                                    hu_insp_kind(&f.inspection_kind),
                                    f.sample_qty,
                                    f.defect_qty,
                                    st_txt,
                                    if meas_txt.is_empty() { f.measured_value.clone() } else { meas_txt },
                                    f.inspector_name,
                                ));
                            }
                            let html = format!(
                                "<!DOCTYPE html><html lang='hu'><head><meta charset='utf-8'><title>MES MEO Jegyzőkönyv</title>\
                                 <style>body{{font-family:Arial;margin:20px}}table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #cbd5e1;padding:6px;font-size:12px}}th{{background:#f1f5f9}}</style></head>\
                                 <body><h2>MEO Minőségellenőrzési Jegyzőkönyv</h2><button onclick='window.print()'>🖨 Nyomtatás / PDF</button><br><br>\
                                 <table><tr><th>Időpont</th><th>GYR</th><th>Termék</th><th>Típus</th><th>Minta/Hiba</th><th>Eredmény</th><th>Mért értékek</th><th>Ellenőr</th></tr>{rows_html}</table></body></html>"
                            );
                            let out_p = std::env::temp_dir().join("mes_meo_jegyzokonyv.html");
                            if std::fs::write(&out_p, html).is_ok() {
                                #[cfg(target_os = "windows")]
                                {
                                    let _ = std::process::Command::new("cmd")
                                        .args(["/C", "start", "", &out_p.to_string_lossy()])
                                        .spawn();
                                }
                                action = MeoAction::Toast(format!("Jegyzőkönyv megnyitva: {}", out_p.display()), false);
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                if state.scrap_pareto.is_empty() {
                    ui.label(egui::RichText::new("Még nincs lejelentett selejt ok-kóddal.").color(p.text_secondary));
                } else {
                    for sp in &state.scrap_pareto {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("{} — {}", sp.reason_code, sp.reason_desc)).monospace().size(11.5));
                            ui.label(egui::RichText::new(format!("{:.0} db ({:.1}%)", sp.scrap_qty, sp.share_percent)).strong().color(p.red));
                        });
                        let frac = (sp.share_percent / 100.0).clamp(0.02, 1.0) as f32;
                        let (bar_r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(540.0), 8.0), egui::Sense::hover());
                        ui.painter().rect_filled(bar_r, 3.0, p.bg_elevated);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(bar_r.min, egui::vec2(bar_r.width() * frac, bar_r.height())),
                            3.0,
                            p.red,
                        );
                    }
                }
            });
            ui.add_space(6.0);

            ui.columns(2, |cols| {
                card_frame(p).show(&mut cols[0], |ui| {
                    ui.label(egui::RichText::new("🧪 MEO VIZSGÁLATI NAPLÓ").strong().size(12.5).color(p.accent));
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("meo_fai_log").max_height(360.0).show(ui, |ui| {
                        for f in &state.fai_records {
                            let col = if f.passed { p.green } else { p.red };
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(col, if f.passed { "✓ MEGFELELT" } else { "✕ HIBÁS" });
                                ui.label(egui::RichText::new(format!(
                                    "[{}] GYR {} ({}) | {} | Minta: {:.0} (Hiba: {:.0}) | {}",
                                    hu_insp_kind(&f.inspection_kind),
                                    f.gyr_number.as_deref().unwrap_or(&f.gyr_id),
                                    f.item_code.as_deref().unwrap_or("-"),
                                    f.op_name.as_deref().unwrap_or("-"),
                                    f.sample_qty,
                                    f.defect_qty,
                                    f.measured_value
                                )).size(11.5));
                            });
                            for m in &f.measurements {
                                ui.colored_label(
                                    if m.in_tolerance { p.green } else { p.red },
                                    format!(
                                        "     • {}: {:.2} {} (Tűrés: {:.2}..{:.2}) {}",
                                        m.param_name,
                                        m.measured_val,
                                        m.unit,
                                        m.min_val,
                                        m.max_val,
                                        if m.in_tolerance { "OK" } else { "HIBÁS" }
                                    ),
                                );
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "   Ellenőr: {} ({}) | {}{}{}",
                                    f.inspector_name,
                                    f.approved_at.format("%Y-%m-%d %H:%M"),
                                    f.tolerance_note.as_deref().unwrap_or(""),
                                    f.ticket_id.map(|t| format!(" | Ticket #{t}")).unwrap_or_default(),
                                    f.hold_id.map(|h| format!(" | Zárolás #{h}")).unwrap_or_default(),
                                ))
                                .size(10.5)
                                .color(p.text_secondary),
                            );
                            ui.separator();
                        }
                    });
                });

                card_frame(p).show(&mut cols[1], |ui| {
                    ui.label(egui::RichText::new("🎫 MINŐSÉGI HIBAJEGYEK (QUALITY)").strong().size(12.5).color(p.red));
                    ui.separator();
                    let qt_tickets: Vec<TicketDto> = state
                        .tickets
                        .iter()
                        .filter(|t| t.category == "QUALITY")
                        .cloned()
                        .collect();
                    egui::ScrollArea::vertical().id_salt("meo_qt_tickets").max_height(430.0).show(ui, |ui| {
                        for tk in qt_tickets {
                            let st_col = match tk.status.as_str() {
                                "OPEN" => p.red,
                                "IN_PROGRESS" => p.amber,
                                _ => p.green,
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(st_col, format!("[{}]", hu_ticket_status(&tk.status)));
                                ui.label(egui::RichText::new(format!("#{} {}", tk.id, tk.title)).strong());
                                ui.label(format!("({})", hu_ticket_priority(&tk.priority)));
                            });
                            ui.label(egui::RichText::new(&tk.description).size(11.5).color(p.text_secondary));
                            if can_manage_tickets && tk.status != "CLOSED" {
                                ui.horizontal(|ui| {
                                    if tk.status == "OPEN" && ui.small_button("Vizsgálat alatt").clicked() {
                                        let _ = api.patch::<_, serde_json::Value>(
                                            &format!("/api/v1/tickets/{}/status", tk.id),
                                            &json!({ "status": "IN_PROGRESS" }),
                                        );
                                        let _ = state.refresh(api);
                                    }
                                    if ui.small_button("✓ Lezárás").clicked() {
                                        let _ = api.patch::<_, serde_json::Value>(
                                            &format!("/api/v1/tickets/{}/status", tk.id),
                                            &json!({ "status": "CLOSED" }),
                                        );
                                        let _ = state.refresh(api);
                                    }
                                });
                            }
                            ui.separator();
                        }
                    });
                });
            });
        }
    }

    action
}
