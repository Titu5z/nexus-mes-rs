pub mod admin_api;
pub mod auth_api;
pub mod extended_api;
pub mod features_api;
pub mod mes_api;
pub mod olm_api;
pub mod warehouse_ops_api;
pub mod ws_api;

use crate::state::AppState;
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Request, State},
    http::{header, Method, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, patch, post, put},
    Router,
};
use chrono::Utc;
use std::time::Instant;
use tower_http::cors::{Any, CorsLayer};

async fn offline_idempotency(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let is_mut = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    let event_id = if is_mut {
        req.headers()
            .get("x-client-event-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        None
    };

    let Some(ev_id) = event_id else {
        return next.run(req).await;
    };

    if let Ok(Some(cached)) = sqlx::query_scalar::<_, String>(
        "SELECT response_json FROM processed_client_events WHERE event_id = ?",
    )
    .bind(&ev_id)
    .fetch_optional(&state.db)
    .await
    {
        tracing::info!("[OFFLINE_SYNC] Duplikált esemény kivédve (idempotens): {ev_id}");
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(cached))
            .unwrap();
    }

    let resp = next.run(req).await;
    let status = resp.status();
    if status.is_success() {
        let (parts, body) = resp.into_parts();
        if let Ok(bytes) = axum::body::to_bytes(body, 2 * 1024 * 1024).await {
            if let Ok(txt) = std::str::from_utf8(&bytes) {
                let _ = sqlx::query(
                    "INSERT OR IGNORE INTO processed_client_events (event_id, response_json, created_at) VALUES (?, ?, ?)",
                )
                .bind(&ev_id)
                .bind(txt)
                .bind(Utc::now().to_rfc3339())
                .execute(&state.db)
                .await;
            }
            return Response::from_parts(parts, Body::from(bytes));
        }
        return Response::builder()
            .status(status)
            .body(Body::empty())
            .unwrap();
    }
    resp
}

async fn license_enforcement(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let allowed = matches!(
        path,
        "/api/v1/health" | "/api/v1/system/license" | "/api/v1/system/activate"
    );
    if !allowed && state.license.is_expired() {
        return Response::builder()
            .status(StatusCode::PAYMENT_REQUIRED)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"error":"A 30 perces próbaüzem lejárt! Add meg a mesterjelszót a szerver indításakor vagy aktiváld a rendszert."}"#,
            ))
            .unwrap();
    }
    next.run(req).await
}

async fn http_access_log(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let uri = req.uri().path().to_string();
    let start = Instant::now();
    let resp = next.run(req).await;
    let ms = start.elapsed().as_millis();
    let status = resp.status().as_u16();
    if uri != "/api/v1/auth/heartbeat" {
        tracing::info!("[HTTP] {method} {uri} -> {status} ({ms} ms)");
    }
    resp
}

pub fn build_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        // Health & Public
        .route("/api/v1/health", get(auth_api::health))
        .route("/api/v1/system/license", get(auth_api::license_status))
        .route("/api/v1/system/activate", post(auth_api::activate_system))
        .route("/api/v1/workstations/public", get(auth_api::public_workstations))
        .route("/api/v1/terminals/me", get(auth_api::terminal_identity))
        .route("/api/v1/admin/terminals", get(admin_api::list_terminals))
        .route("/api/v1/admin/terminals/:client_id", post(admin_api::rename_terminal))
        // Auth & Session
        .route("/api/v1/auth/login", post(auth_api::login))
        .route("/api/v1/auth/logout", post(auth_api::logout))
        .route("/api/v1/auth/heartbeat", post(auth_api::heartbeat))
        .route("/api/v1/auth/me", get(auth_api::me))
        .route("/api/v1/auth/switch-workstation", post(auth_api::switch_workstation))
        .route("/api/v1/users/directory", get(auth_api::users_directory))
        // MES Core & SMED
        .route("/api/v1/mes/operations", get(mes_api::list_operations))
        .route("/api/v1/mes/active-jobs", get(mes_api::list_active_jobs))
        .route("/api/v1/mes/jobs/start", post(mes_api::start_job))
        .route("/api/v1/mes/operations/:id/attach-crew", post(mes_api::attach_crew))
        .route("/api/v1/mes/jobs/detach", post(mes_api::detach_operator))
        .route("/api/v1/mes/jobs/:id", delete(mes_api::remove_job))
        .route("/api/v1/mes/jobs/:id/setup/start", post(mes_api::start_setup))
        .route("/api/v1/mes/jobs/:id/setup/finish", post(mes_api::finish_setup))
        .route("/api/v1/mes/setups", get(mes_api::list_setups))
        .route("/api/v1/mes/downtime/start", post(mes_api::start_downtime))
        .route("/api/v1/mes/downtime/stop", post(mes_api::stop_downtime))
        .route("/api/v1/mes/downtimes", get(mes_api::list_downtimes))
        .route("/api/v1/mes/downtime-reasons", get(mes_api::list_downtime_reasons))
        .route("/api/v1/mes/scrap-reasons", get(mes_api::list_scrap_reasons))
        .route("/api/v1/mes/operations/:id/bom", get(mes_api::get_bom))
        .route("/api/v1/mes/report", post(mes_api::report_production))
        // OLM
        .route("/api/v1/olm/clock-in", post(olm_api::clock_in))
        .route("/api/v1/olm/clock-out", post(olm_api::clock_out))
        .route("/api/v1/olm/attendance", get(olm_api::list_attendance))
        .route("/api/v1/olm/anomalies", get(olm_api::list_anomalies))
        .route("/api/v1/olm/anomalies/:id/resolve", post(olm_api::resolve_anomaly))
        .route("/api/v1/olm/gate-event", post(olm_api::gate_event))
        .route("/api/v1/olm/gate-simulate", post(olm_api::gate_simulate))
        // Self-Learning Takt, Tickets, Comments, Drawings, Printers, Inventory
        .route("/api/v1/takt/proposals", get(features_api::list_takt_proposals))
        .route("/api/v1/takt/proposals/:id/approve", post(features_api::approve_takt_proposal))
        .route("/api/v1/takt/proposals/:id/reject", post(features_api::reject_takt_proposal))
        .route("/api/v1/tickets", get(features_api::list_tickets).post(features_api::create_ticket))
        .route("/api/v1/tickets/:id/status", patch(features_api::update_ticket_status))
        .route("/api/v1/comments", get(features_api::list_comments).post(features_api::create_comment))
        .route("/api/v1/drawings", get(features_api::list_drawings))
        .route("/api/v1/drawings/upload", post(features_api::upload_drawing))
        .route("/api/v1/drawings/:id/content", get(features_api::get_drawing_content))
        .route("/api/v1/drawings/shared-config", get(features_api::get_shared_drawings_config).put(features_api::set_shared_drawings_config))
        .route("/api/v1/drawings/shared-browse", get(features_api::browse_shared_drawings))
        .route("/api/v1/drawings/shared-file", get(features_api::download_shared_drawing))
        .route("/api/v1/printers", get(features_api::list_printers).post(features_api::create_printer))
        .route("/api/v1/printers/:id/probe", post(features_api::probe_printer))
        .route("/api/v1/printers/print-label", post(features_api::print_label))
        .route("/api/v1/printers/print-pallet", post(features_api::print_pallet_label))
        .route("/api/v1/inventory/lots", get(features_api::list_inventory_lots))
        .route("/api/v1/inventory/alerts", get(features_api::list_low_stock_alerts))
        .route("/api/v1/inventory/transfer", post(features_api::transfer_inventory))
        .route("/api/v1/inventory/receive", post(features_api::receive_inventory))
        // Napi Műszakvezetői Feladatterv (opcionális) + Leltározás & Android Zebra
        .route("/api/v1/mes/daily-tasks", get(warehouse_ops_api::list_daily_tasks).post(warehouse_ops_api::create_daily_task))
        .route("/api/v1/mes/daily-tasks/toggle-enabled", post(warehouse_ops_api::toggle_daily_tasks_enabled))
        .route("/api/v1/mes/daily-tasks/:id", patch(warehouse_ops_api::update_daily_task).delete(warehouse_ops_api::delete_daily_task))
        .route("/api/v1/inventory/lookup", get(warehouse_ops_api::barcode_lookup))
        .route("/api/v1/inventory/stocktakes", get(warehouse_ops_api::list_stocktakes).post(warehouse_ops_api::create_stocktake))
        .route("/api/v1/inventory/stocktakes/:id", get(warehouse_ops_api::get_stocktake_detail).delete(warehouse_ops_api::delete_stocktake))
        .route("/api/v1/inventory/stocktakes/:id/scan", post(warehouse_ops_api::scan_stocktake))
        .route("/api/v1/inventory/stocktakes/:id/close", post(warehouse_ops_api::close_stocktake))
        .route("/scanner", get(warehouse_ops_api::zebra_scanner_page))
        .route("/zebra", get(warehouse_ops_api::zebra_scanner_page))
        // Analytics, Admin CRUD, CSV & Audit
        .route("/api/v1/analytics/overview", get(admin_api::analytics_overview))
        .route("/api/v1/analytics/capacity", get(extended_api::workstation_capacity))
        .route("/api/v1/analytics/workstations-live", get(admin_api::workstations_live))
        .route("/api/v1/analytics/flow-map", get(admin_api::flow_map_snapshot))
        .route("/api/v1/analytics/flow-layout", put(admin_api::save_flow_layout))
        .route("/api/v1/floor-map", get(admin_api::list_floor_map_elements).put(admin_api::save_floor_map_elements))
        .route("/api/v1/analytics/plant-supervision", get(admin_api::plant_supervision))
        .route("/api/v1/admin/settings", get(admin_api::get_settings).put(admin_api::update_settings))
        .route("/api/v1/admin/plants", get(admin_api::list_plants).post(admin_api::upsert_plant))
        .route("/api/v1/admin/plants/:code", delete(admin_api::delete_plant))
        .route("/api/v1/admin/halls", get(admin_api::list_halls).post(admin_api::upsert_hall))
        .route("/api/v1/admin/halls/:code", delete(admin_api::delete_hall))
        .route("/api/v1/admin/workstations", get(admin_api::list_workstations).post(admin_api::upsert_workstation))
        .route("/api/v1/admin/workstations/:code", delete(admin_api::delete_workstation))
        .route("/api/v1/admin/operators", get(admin_api::list_operators).post(admin_api::create_operator))
        .route("/api/v1/admin/operators/qr-sheet", get(admin_api::get_operators_qr_sheet))
        .route("/api/v1/admin/operators/:code", delete(admin_api::delete_operator))
        .route("/api/v1/admin/operators/:code/qr-card", get(admin_api::get_operator_qr_card))
        .route("/api/v1/admin/operators/:code/qr-token", post(admin_api::regenerate_operator_qr_token))
        .route("/api/v1/admin/operators/:code/print-qr", post(admin_api::print_operator_qr))
        .route("/api/v1/admin/roles", get(admin_api::list_roles).post(admin_api::upsert_role))
        .route("/api/v1/admin/roles/:code", delete(admin_api::delete_role))
        .route("/api/v1/admin/permissions-catalog", get(admin_api::permissions_catalog))
        .route("/api/v1/admin/items", get(admin_api::list_items).post(admin_api::upsert_item))
        .route("/api/v1/admin/items/:code", delete(admin_api::delete_item))
        .route("/api/v1/items/:code/negative-stock", patch(admin_api::toggle_item_negative_stock))
        .route("/api/v1/admin/work-orders", get(admin_api::list_work_orders).post(admin_api::upsert_work_order))
        .route("/api/v1/admin/work-orders/:gyr_id", delete(admin_api::delete_work_order))
        .route("/api/v1/admin/operations", post(admin_api::upsert_operation))
        .route("/api/v1/admin/operations/:id", delete(admin_api::delete_operation))
        .route("/api/v1/admin/bom", get(admin_api::list_bom).post(admin_api::upsert_bom))
        .route("/api/v1/admin/bom/:gyr_id/:op_number/:comp_code", delete(admin_api::delete_bom))
        .route("/api/v1/admin/shifts", get(admin_api::list_shifts).post(admin_api::create_shift))
        .route("/api/v1/admin/shifts/:code", delete(admin_api::delete_shift))
        .route("/api/v1/admin/breaks", get(admin_api::list_breaks).post(admin_api::create_break))
        .route("/api/v1/admin/breaks/:id", delete(admin_api::delete_break))
        .route("/api/v1/admin/downtime-reasons", get(admin_api::list_all_downtime_reasons).post(admin_api::upsert_downtime_reason))
        .route("/api/v1/admin/downtime-reasons/:code", delete(admin_api::delete_downtime_reason))
        .route("/api/v1/admin/scrap-reasons", get(admin_api::list_all_scrap_reasons).post(admin_api::upsert_scrap_reason))
        .route("/api/v1/admin/scrap-reasons/:code", delete(admin_api::delete_scrap_reason))
        .route("/api/v1/admin/printers/:id", delete(admin_api::delete_printer))
        .route("/api/v1/admin/csv/entities", get(admin_api::csv_entities))
        .route("/api/v1/admin/csv/template/:entity", get(admin_api::csv_template))
        .route("/api/v1/admin/csv/export/:entity", get(admin_api::csv_export))
        .route("/api/v1/admin/csv/import/:entity", post(admin_api::csv_import))
        .route("/api/v1/admin/qad/import", post(admin_api::qad_combined_import))
        .route("/api/v1/admin/audit", get(admin_api::list_audit))
        .route("/api/v1/admin/audit/verify", get(admin_api::verify_audit))
        .route("/api/v1/admin/server-logs", get(admin_api::get_server_logs))
        // Backup, ERP Watch Folder, MEO FAI, Traceability, Tooling, Competencies
        .route("/api/v1/admin/backups", get(extended_api::list_backups))
        .route("/api/v1/admin/backups/run", post(extended_api::run_backup))
        .route("/api/v1/admin/erp-sync", get(extended_api::get_erp_sync).put(extended_api::update_erp_config))
        .route("/api/v1/admin/erp-sync/run", post(extended_api::run_erp_sync))
        .route("/api/v1/mes/fai", get(extended_api::list_fai))
        .route("/api/v1/mes/fai/approve", post(extended_api::approve_fai))
        .route("/api/v1/mes/operations/:id/priority", post(extended_api::set_operation_priority))
        .route("/api/v1/mes/shift-handover", get(extended_api::list_shift_handovers).post(extended_api::create_shift_handover))
        .route("/api/v1/mes/shift-handover/:id/accept", post(extended_api::accept_shift_handover))
        .route("/api/v1/meo/specs", get(extended_api::list_meo_specs).post(extended_api::upsert_meo_spec))
        .route("/api/v1/meo/specs/:id", delete(extended_api::delete_meo_spec))
        .route("/api/v1/meo/scrap-pareto", get(extended_api::scrap_pareto))
        .route("/api/v1/meo/holds", get(extended_api::list_quality_holds).post(extended_api::create_quality_hold))
        .route("/api/v1/meo/holds/:id/release", post(extended_api::release_quality_hold))
        .route("/api/v1/meo/related", get(extended_api::related_hold_candidates))
        .route("/api/v1/meo/targets", get(extended_api::list_meo_targets))
        .route("/api/v1/meo/calls", get(extended_api::list_meo_calls).post(extended_api::create_meo_call))
        .route("/api/v1/meo/calls/:id/claim", post(extended_api::claim_meo_call))
        .route("/api/v1/meo/calls/:id/release", post(extended_api::release_meo_call))
        .route("/api/v1/meo/calls/:id/complete", post(extended_api::complete_meo_call))
        .route("/api/v1/meo/calls/:id/cancel", post(extended_api::cancel_meo_call))
        .route("/api/v1/tmk/pm-schedules", get(extended_api::list_pm_schedules).post(extended_api::upsert_pm_schedule))
        .route("/api/v1/tmk/pm-schedules/:id/complete", post(extended_api::complete_pm_schedule))
        .route("/api/v1/tmk/pm-schedules/:id/spawn-ticket", post(extended_api::spawn_pm_ticket))
        .route("/api/v1/inventory/trace", get(extended_api::trace_lot))
        .route("/api/v1/admin/tooling", get(extended_api::list_tooling).post(extended_api::upsert_tooling))
        .route("/api/v1/admin/tooling/:id", delete(extended_api::delete_tooling))
        .route("/api/v1/admin/competencies", get(extended_api::list_competencies).post(extended_api::upsert_competency))
        .route("/api/v1/admin/competencies/:id", delete(extended_api::delete_competency))
        .route("/api/v1/mes/downtimes/:id/approve", post(extended_api::approve_downtime))
        // LAN Client Auto-Updater & AI Module
        .route("/api/v1/ui-theme/default", get(extended_api::get_default_ui_theme))
        .route("/api/v1/admin/ui-theme", put(extended_api::put_default_ui_theme))
        .route("/api/v1/updates/manifest", get(extended_api::update_manifest))
        .route("/api/v1/updates/client.exe", get(extended_api::download_client_exe))
        .route("/api/v1/admin/updates/publish", post(extended_api::publish_update))
        .route("/api/v1/admin/updates/rollback", post(extended_api::rollback_update))
        .route("/api/v1/ai/config", get(extended_api::get_ai_config).put(extended_api::put_ai_config))
        .route("/api/v1/ai/chat", post(extended_api::ai_chat))
        .route("/api/v1/ai/history", get(extended_api::list_ai_history))
        .route("/api/v1/ai/proposals", get(extended_api::list_ai_proposals))
        .route("/api/v1/ai/proposals/:id/build", post(extended_api::build_ai_proposal))
        .route("/api/v1/ai/proposals/:id/deploy", post(extended_api::deploy_ai_proposal))
        // Real-Time WebSocket
        .route("/ws", get(ws_api::ws_handler))
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), offline_idempotency))
        .layer(middleware::from_fn_with_state(state.clone(), license_enforcement))
        .layer(middleware::from_fn(http_access_log))
        .layer(cors)
        .with_state(state)
}
