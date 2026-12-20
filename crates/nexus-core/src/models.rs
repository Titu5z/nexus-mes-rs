use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OlmMode {
    Disabled,
    OptionalSoft,
    StrictAutoKickout,
}

impl OlmMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            OlmMode::Disabled => "DISABLED",
            OlmMode::OptionalSoft => "OPTIONAL_SOFT",
            OlmMode::StrictAutoKickout => "STRICT_AUTO_KICKOUT",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "DISABLED" => OlmMode::Disabled,
            "OPTIONAL_SOFT" => OlmMode::OptionalSoft,
            _ => OlmMode::StrictAutoKickout,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username_or_code: String,
    pub password_or_pin: String,
    pub workstation_code: Option<String>,
    pub client_instance_id: Option<String>,
    pub device_info: Option<String>,
    pub auto_olm_clock_in: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub token: String,
    pub session_id: i64,
    pub operator: OperatorDto,
    pub permissions: Vec<String>,
    pub olm_mode: OlmMode,
    pub olm_active_attendance: Option<AttendanceDto>,
    #[serde(default)]
    pub terminal_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperatorDto {
    pub id: i64,
    pub code: String,
    pub full_name: String,
    pub rfid_card_uid: Option<String>,
    pub role_code: String,
    pub default_plant_code: Option<String>,
    pub wage_grade: Option<String>,
    pub custom_permissions: Vec<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperatorDirectoryDto {
    pub id: i64,
    pub code: String,
    pub full_name: String,
    pub rfid_card_uid: Option<String>,
    pub role_code: String,
    pub default_plant_code: Option<String>,
    pub custom_permissions: Vec<String>,
    pub active: bool,
    pub olm_clocked_in: bool,
    pub busy_in_job: bool,
    pub current_workstation: Option<String>,
    pub current_job_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleDto {
    pub code: String,
    pub name: String,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HallDto {
    pub code: String,
    pub name: String,
    pub plant_code: String,
    pub olm_mode_override: Option<String>,
    #[serde(default)]
    pub flow_x: i32,
    #[serde(default)]
    pub flow_y: i32,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlantDto {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub flow_x: i32,
    #[serde(default)]
    pub flow_y: i32,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkstationDto {
    pub code: String,
    pub name: String,
    pub plant_code: String,
    pub hall_code: Option<String>,
    pub flow_x: i32,
    pub flow_y: i32,
    pub allow_parallel_jobs: bool,
    #[serde(default)]
    pub require_competency: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineDto {
    pub code: String,
    pub name: String,
    pub workstation_code: String,
    pub status: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDto {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub allow_negative_stock: bool,
    pub total_free_stock: f64,
    #[serde(default)]
    pub min_stock_qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkOrderDto {
    pub gyr_id: String,
    pub gyr_number: String,
    pub item_code: String,
    pub item_name: Option<String>,
    pub ordered_qty: f64,
    pub due_date: String,
    pub status: String,
    pub radan_sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationUpsertDto {
    pub id: Option<i64>,
    pub gyr_id: String,
    pub op_number: i32,
    pub op_name: String,
    pub workstation_code: String,
    pub machine_code: Option<String>,
    pub is_key_op: bool,
    pub std_time_sec_per_unit: f64,
    pub planned_setup_sec: f64,
    pub open_qty: f64,
    pub status: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomComponentUpsertDto {
    pub gyr_id: String,
    pub op_number: i32,
    pub component_item_code: String,
    pub qty_per_unit: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftDto {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub start_hhmm: String,
    pub end_hhmm: String,
    pub planned_minutes: i32,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakDto {
    pub id: i64,
    pub hall_code: Option<String>,
    pub shift_code: Option<String>,
    pub name: String,
    pub start_hhmm: String,
    pub end_hhmm: String,
    pub is_paid: bool,
    pub auto_deduct: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceDto {
    pub id: i64,
    pub operator_id: i64,
    pub operator_code: String,
    pub operator_name: String,
    pub shift_code: String,
    pub clock_in_at: DateTime<Utc>,
    pub clock_out_at: Option<DateTime<Utc>>,
    pub total_seconds: i64,
    pub status: String,
    pub close_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OlmClockOutRequest {
    pub operator_id: Option<i64>,
    pub reason: Option<String>,
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OlmClockOutResponse {
    pub status: String,
    pub message: String,
    pub kicked_job_ids: Vec<i64>,
    pub total_worked_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OlmAnomalyDto {
    pub id: i64,
    pub operator_id: i64,
    pub operator_code: String,
    pub operator_name: String,
    pub attendance_id: i64,
    pub operation_id: Option<i64>,
    pub gyr_number: Option<String>,
    pub anomaly_type: String,
    pub lost_seconds: i64,
    pub resolved: bool,
    pub resolved_by: Option<String>,
    pub resolution_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomSummaryDto {
    pub component_item_code: String,
    pub component_item_name: String,
    pub unit: String,
    pub qty_per_unit: f64,
    pub required_for_open_qty: f64,
    pub available_stock: f64,
    pub allow_negative_stock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationQueueDto {
    pub id: i64,
    pub gyr_id: String,
    pub gyr_number: String,
    pub op_number: i32,
    pub op_name: String,
    pub item_code: String,
    pub item_name: String,
    pub unit: String,
    pub workstation_code: String,
    pub machine_code: Option<String>,
    pub due_date: String,
    pub ordered_qty: f64,
    pub open_qty: f64,
    pub completed_qty: f64,
    pub scrap_qty: f64,
    pub status: String,
    pub radan_sent: bool,
    pub is_key_op: bool,
    pub std_time_sec_per_unit: f64,
    pub planned_setup_sec: f64,
    pub active_operators: Vec<String>,
    pub bom_summary: Vec<BomSummaryDto>,
    pub notes: Option<String>,
    #[serde(default)]
    pub fai_passed: bool,
    #[serde(default)]
    pub quality_hold_reason: Option<String>,
    #[serde(default = "default_prio_rank")]
    pub priority_rank: i32,
    #[serde(default)]
    pub is_urgent: bool,
}

fn default_prio_rank() -> i32 {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoOperatorInfo {
    pub active_job_id: i64,
    pub operator_id: i64,
    pub operator_code: String,
    pub operator_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveJobDto {
    pub id: i64,
    pub operation_id: i64,
    pub operator_id: i64,
    pub operator_code: String,
    pub gyr_id: String,
    pub gyr_number: String,
    pub op_number: i32,
    pub op_name: String,
    pub workstation_code: String,
    pub item_code: String,
    pub item_name: String,
    pub open_qty: f64,
    pub completed_qty: f64,
    pub scrap_qty: f64,
    pub started_at: DateTime<Utc>,
    pub paused_seconds: i64,
    pub status: String,
    pub active_downtime_reason: Option<String>,
    pub active_setup_id: Option<i64>,
    pub setup_started_at: Option<DateTime<Utc>>,
    pub planned_setup_sec: f64,
    pub co_operators: Vec<String>,
    pub crew: Vec<CoOperatorInfo>,
    pub bom_summary: Vec<BomSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartJobRequest {
    pub operation_id: i64,
    pub workstation_code: Option<String>,
    #[serde(default)]
    pub co_operator_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachCrewRequest {
    pub operator_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetachOperatorRequest {
    pub active_job_id: i64,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub scrap_reason_code: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomRequirementDto {
    pub component_item_code: String,
    pub component_item_name: String,
    pub unit: String,
    pub qty_per_unit: f64,
    pub allow_negative_stock: bool,
    pub total_free_stock: f64,
    pub available_lots: Vec<InventoryLotDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryLotDto {
    pub id: i64,
    pub item_code: String,
    pub item_name: Option<String>,
    pub warehouse_code: String,
    pub lot_ref: String,
    pub free_qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LotConsumptionInput {
    pub lot_id: i64,
    pub qty: f64,
    pub scrap_qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportProductionRequest {
    pub active_job_id: i64,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub scrap_reason_code: Option<String>,
    pub notes: Option<String>,
    pub consumptions: Vec<LotConsumptionInput>,
    pub close_job: bool,
    #[serde(default)]
    pub receive_to_warehouse: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportProductionResponse {
    pub report_id: i64,
    pub net_duration_seconds: i64,
    pub break_deducted_seconds: i64,
    pub downtime_deducted_seconds: i64,
    pub setup_deducted_seconds: i64,
    pub unit_takt_seconds: Option<f64>,
    pub new_open_qty: f64,
    pub generated_takt_proposal: Option<TaktProposalDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DowntimeReasonDto {
    pub code: String,
    pub description: String,
    pub category: String,
    pub is_planned: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapReasonDto {
    pub code: String,
    pub description: String,
    pub category: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartDowntimeRequest {
    pub active_job_id: Option<i64>,
    pub workstation_code: String,
    pub reason_code: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DowntimeLogDto {
    pub id: i64,
    pub operator_id: i64,
    pub operator_code: String,
    pub workstation_code: String,
    pub operation_id: Option<i64>,
    pub reason_code: String,
    pub reason_description: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_seconds: i64,
    pub auto_closed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupLogDto {
    pub id: i64,
    pub operation_id: i64,
    pub operator_id: i64,
    pub operator_code: String,
    pub workstation_code: String,
    pub gyr_number: String,
    pub op_name: String,
    pub planned_sec: f64,
    pub actual_sec: i64,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaktProposalDto {
    pub id: i64,
    pub operation_template_key: String,
    pub item_code: String,
    pub op_number: i32,
    pub op_name: String,
    pub proposal_kind: String,
    pub configured_sec: f64,
    pub learned_sec: f64,
    pub deviation_percent: f64,
    pub sample_count: i64,
    pub status: String,
    pub decided_by: Option<String>,
    pub decision_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterDto {
    pub id: i64,
    pub name: String,
    pub ip_address: String,
    pub port: u16,
    pub protocol: String,
    pub default_workstation: Option<String>,
    pub username: Option<String>,
    pub has_password: bool,
    pub online: bool,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintLabelRequest {
    pub printer_id: i64,
    pub operation_id: i64,
    pub qty: f64,
    pub lot_ref: Option<String>,
    pub copies: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TicketDto {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub category: String,
    pub priority: String,
    pub status: String,
    pub workstation_code: Option<String>,
    pub machine_code: Option<String>,
    pub operation_id: Option<i64>,
    pub downtime_log_id: Option<i64>,
    pub reporter_code: String,
    pub assignee_code: Option<String>,
    pub mttr_seconds: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub closed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentDto {
    pub id: i64,
    pub entity_type: String,
    pub entity_id: String,
    pub author_code: String,
    pub author_name: String,
    pub body: String,
    pub is_pinned_warning: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingDto {
    pub id: i64,
    pub item_code: String,
    pub op_number: Option<i32>,
    pub version_tag: String,
    pub file_name: String,
    pub mime_type: String,
    pub file_size: i64,
    pub uploaded_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogDto {
    pub id: i64,
    pub timestamp_ms: i64,
    pub actor_code: Option<String>,
    pub source_ip: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: String,
    pub old_json: Option<String>,
    pub new_json: Option<String>,
    pub prev_hash: String,
    pub row_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditVerifyResponse {
    pub valid: bool,
    pub checked_rows: usize,
    pub first_corrupted_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvImportRequest {
    pub csv_content: String,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvErrorItem {
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvImportResult {
    pub entity: String,
    pub dry_run: bool,
    pub total_rows: usize,
    pub valid_rows: usize,
    pub inserted: usize,
    pub updated: usize,
    pub errors: Vec<CsvErrorItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkstationLiveStatusDto {
    pub workstation_code: String,
    pub workstation_name: String,
    pub plant_code: String,
    pub hall_code: Option<String>,
    pub flow_x: i32,
    pub flow_y: i32,
    pub state: String,
    pub active_operators: Vec<String>,
    pub active_gyr: Option<String>,
    pub active_op_name: Option<String>,
    pub active_started_at: Option<DateTime<Utc>>,
    pub downtime_reason: Option<String>,
    pub open_tickets_count: i64,
    pub connected_clients: usize,
    pub daily_oee: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DowntimeParetoItem {
    pub reason_code: String,
    pub description: String,
    pub total_seconds: i64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapAnalyticsItem {
    pub reason_code: String,
    pub description: String,
    pub total_scrap_qty: f64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmedAnalyticsItem {
    pub workstation_code: String,
    pub setup_count: i64,
    pub avg_planned_sec: f64,
    pub avg_actual_sec: f64,
    pub total_loss_sec: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineMaintenanceKpi {
    pub workstation_code: String,
    pub ticket_count: i64,
    pub resolved_count: i64,
    pub avg_mttr_seconds: f64,
    pub avg_mtbf_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeatmapCell {
    pub hour: u32,
    pub shift_code: String,
    pub productive_minutes: f64,
    pub downtime_minutes: f64,
    pub efficiency_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperatorStatsItem {
    pub operator_id: i64,
    pub operator_code: String,
    pub full_name: String,
    pub role_code: String,
    pub reports_count: i64,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub scrap_pct: f64,
    pub productive_sec: i64,
    pub setup_sec: i64,
    pub downtime_sec: i64,
    pub olm_present_sec: i64,
    pub unaccounted_sec: i64,
    pub efficiency_pct: f64,
    pub anomalies_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HallStatsItem {
    pub hall_code: String,
    pub hall_name: String,
    pub plant_code: String,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub productive_sec: i64,
    pub setup_sec: i64,
    pub downtime_sec: i64,
    pub oee_pct: f64,
    pub active_operators_count: i64,
    pub open_tickets_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkstationStatsItem {
    pub workstation_code: String,
    pub workstation_name: String,
    pub hall_code: Option<String>,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub productive_sec: i64,
    pub setup_sec: i64,
    pub downtime_sec: i64,
    pub oee_pct: f64,
    pub open_tickets_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsOverviewDto {
    pub availability_pct: f64,
    pub performance_pct: f64,
    pub quality_pct: f64,
    pub oee_pct: f64,
    pub total_good_qty: f64,
    pub total_scrap_qty: f64,
    pub total_productive_sec: i64,
    pub total_setup_sec: i64,
    pub total_downtime_sec: i64,
    pub total_olm_present_sec: i64,
    pub unaccounted_sec: i64,
    pub open_anomalies: i64,
    pub pending_takt_proposals: i64,
    pub downtime_pareto: Vec<DowntimeParetoItem>,
    pub scrap_breakdown: Vec<ScrapAnalyticsItem>,
    pub smed_stats: Vec<SmedAnalyticsItem>,
    pub maintenance_kpis: Vec<MachineMaintenanceKpi>,
    pub hourly_heatmap: Vec<HeatmapCell>,
    pub operator_stats: Vec<OperatorStatsItem>,
    pub hall_stats: Vec<HallStatsItem>,
    pub workstation_stats: Vec<WorkstationStatsItem>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSettingsDto {
    pub olm_mode: OlmMode,
    pub takt_min_samples: usize,
    pub takt_threshold_percent: f64,
    pub heartbeat_timeout_sec: i64,
    pub max_shift_hours: i64,
    #[serde(default)]
    pub olm_inbound_api_key: String,
    #[serde(default)]
    pub olm_external_api_url: String,
    #[serde(default)]
    pub olm_external_api_key: String,
    #[serde(default = "default_true")]
    pub olm_auto_close_jobs_on_gate_exit: bool,
    #[serde(default = "default_true")]
    pub daily_task_plan_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OlmGateEventRequest {
    /// "CHECK_IN" vagy "CHECK_OUT"
    pub event_type: String,
    pub operator_code: Option<String>,
    pub rfid_card_uid: Option<String>,
    pub shift_code: Option<String>,
    pub gate_id: Option<String>,
    /// Opcionális API kulcs a törzsben, ha nem X-OLM-API-Key headerben érkezik
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OlmGateEventResponse {
    pub status: String,
    pub event_type: String,
    pub operator_code: String,
    pub operator_name: String,
    pub closed_jobs_zero_qty: Vec<i64>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwitchWorkstationRequest {
    pub workstation_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlantWorkerDetailDto {
    pub operator_id: i64,
    pub code: String,
    pub full_name: String,
    pub role_code: String,
    pub default_plant_code: Option<String>,
    pub active: bool,
    pub olm_clocked_in: bool,
    pub olm_clock_in_at: Option<DateTime<Utc>>,
    pub current_workstation: Option<String>,
    pub current_hall: Option<String>,
    pub active_jobs_summary: Vec<String>,
    pub reports_count: i64,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub productive_sec: i64,
    pub downtime_sec: i64,
    pub anomalies_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlantReportHistoryDto {
    pub id: i64,
    pub reported_at: DateTime<Utc>,
    pub gyr_number: String,
    pub item_code: String,
    pub item_name: String,
    pub op_number: i32,
    pub op_name: String,
    pub workstation_code: String,
    pub hall_code: Option<String>,
    pub operator_code: String,
    pub operator_name: String,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub net_duration_seconds: i64,
    pub report_type: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlantSupervisionDto {
    pub plant_code: Option<String>,
    pub plant_name: Option<String>,
    pub workers: Vec<PlantWorkerDetailDto>,
    pub active_jobs: Vec<ActiveJobDto>,
    pub reported_jobs: Vec<PlantReportHistoryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperatorQrCardDto {
    pub operator_code: String,
    pub full_name: String,
    pub role_code: String,
    pub qr_payload: String,
    pub zpl_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfoDto {
    pub file_name: String,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErpSyncStatusDto {
    pub watch_enabled: bool,
    pub inbox_dir: String,
    pub outbox_dir: String,
    pub pending_inbox_files: Vec<String>,
    pub outbox_files_count: usize,
    pub last_sync_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaiRecordDto {
    pub id: i64,
    pub operation_id: i64,
    pub gyr_id: String,
    pub gyr_number: Option<String>,
    pub op_name: Option<String>,
    #[serde(default)]
    pub item_code: Option<String>,
    #[serde(default)]
    pub item_name: Option<String>,
    pub workstation_code: String,
    pub inspector_code: String,
    pub inspector_name: String,
    #[serde(default = "default_inspection_kind")]
    pub inspection_kind: String,
    #[serde(default = "default_sample_qty")]
    pub sample_qty: f64,
    #[serde(default)]
    pub defect_qty: f64,
    pub measured_value: String,
    pub tolerance_note: Option<String>,
    pub passed: bool,
    #[serde(default)]
    pub ticket_id: Option<i64>,
    #[serde(default)]
    pub hold_id: Option<i64>,
    #[serde(default)]
    pub measurements: Vec<MeoMeasurementDto>,
    pub approved_at: DateTime<Utc>,
}

fn default_inspection_kind() -> String {
    "FIRST_ARTICLE".into()
}

fn default_sample_qty() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApproveFaiRequest {
    pub operation_id: i64,
    pub workstation_code: String,
    #[serde(default)]
    pub inspection_kind: Option<String>,
    #[serde(default)]
    pub sample_qty: Option<f64>,
    #[serde(default)]
    pub defect_qty: Option<f64>,
    pub measured_value: String,
    pub tolerance_note: Option<String>,
    pub passed: bool,
    /// Opcionális PIN vagy QR jóváhagyás MEO/műszakvezető számára
    pub approver_pin_or_qr: Option<String>,
    #[serde(default)]
    pub create_ticket: bool,
    #[serde(default)]
    pub place_hold: bool,
    #[serde(default)]
    pub hold_scope_type: Option<String>,
    #[serde(default)]
    pub cascade_related: bool,
    #[serde(default)]
    pub measurements: Vec<MeoMeasurementInput>,
    #[serde(default)]
    pub meo_request_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeoSpecPointDto {
    pub id: i64,
    pub item_code: String,
    pub op_number: Option<i32>,
    pub param_name: String,
    pub nominal_val: f64,
    pub min_val: f64,
    pub max_val: f64,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertMeoSpecPointRequest {
    pub item_code: String,
    pub op_number: Option<i32>,
    pub param_name: String,
    pub nominal_val: f64,
    pub min_val: f64,
    pub max_val: f64,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeoMeasurementInput {
    pub param_name: String,
    pub nominal_val: f64,
    pub min_val: f64,
    pub max_val: f64,
    pub measured_val: f64,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeoMeasurementDto {
    pub id: i64,
    pub fai_record_id: i64,
    pub param_name: String,
    pub nominal_val: f64,
    pub min_val: f64,
    pub max_val: f64,
    pub measured_val: f64,
    pub unit: String,
    pub in_tolerance: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapParetoItemDto {
    pub reason_code: String,
    pub reason_desc: String,
    pub scrap_qty: f64,
    pub report_count: i64,
    pub share_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftHandoverDto {
    pub id: i64,
    pub shift_code: String,
    pub plant_code: Option<String>,
    pub from_operator_code: String,
    pub from_operator_name: String,
    pub open_ops_count: i64,
    pub partial_ops_count: i64,
    pub active_holds_count: i64,
    pub open_tickets_count: i64,
    pub pending_downtimes_count: i64,
    pub good_qty_last_shift: f64,
    pub scrap_qty_last_shift: f64,
    pub summary_text: String,
    pub notes: String,
    pub status: String, // "PENDING_ACCEPT" | "ACCEPTED"
    pub handed_over_at: DateTime<Utc>,
    pub accepted_by_code: Option<String>,
    pub accepted_by_name: Option<String>,
    pub accepted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateShiftHandoverRequest {
    pub shift_code: String,
    pub plant_code: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetOperationPriorityRequest {
    pub priority_rank: i32,
    pub is_urgent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkstationCapacityDto {
    pub workstation_code: String,
    pub workstation_name: String,
    pub plant_code: String,
    pub open_ops_count: i64,
    pub urgent_ops_count: i64,
    pub open_work_hours: f64,
    pub setup_hours: f64,
    pub total_load_hours: f64,
    pub weekly_capacity_hours: f64,
    pub utilization_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmScheduleDto {
    pub id: i64,
    pub machine_code: String,
    pub workstation_code: String,
    pub title: String,
    pub interval_type: String, // "DAYS" | "CYCLES"
    pub interval_value: i64,
    pub current_cycles: i64,
    pub last_done_cycles: i64,
    pub next_due_cycles: i64,
    pub last_done_at: Option<String>,
    pub next_due_date: Option<String>,
    pub due_status: String, // "OK" | "DUE_SOON" | "OVERDUE"
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertPmScheduleRequest {
    pub machine_code: String,
    pub workstation_code: String,
    pub title: String,
    pub interval_type: String,
    pub interval_value: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LowStockAlertDto {
    pub item_code: String,
    pub item_name: String,
    pub unit: String,
    pub total_free_stock: f64,
    pub min_stock_qty: f64,
    pub deficit_qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintPalletLabelRequest {
    pub printer_id: i64,
    pub pallet_code: Option<String>,
    pub customer_name: Option<String>,
    pub gyr_numbers: String,
    pub items_summary: String,
    pub total_qty: f64,
    #[serde(default = "default_pallet_copies")]
    pub copies: u32,
}

fn default_pallet_copies() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QadImportResultDto {
    pub dry_run: bool,
    pub delimiter_detected: String,
    pub total_rows: usize,
    pub valid_rows: usize,
    pub items_upserted: usize,
    pub work_orders_upserted: usize,
    pub operations_upserted: usize,
    pub errors: Vec<CsvErrorItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityHoldDto {
    pub id: i64,
    pub scope_type: String, // "ITEM" | "WORK_ORDER" | "OPERATION" | "LOT"
    pub scope_ref: String,
    pub display_label: String,
    pub reason: String,
    pub severity: String, // "HOLD" | "SCRAP_RISK"
    pub parent_hold_id: Option<i64>,
    pub related_ticket_id: Option<i64>,
    pub status: String, // "ACTIVE" | "RELEASED"
    pub created_by_code: String,
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
    pub released_by_code: Option<String>,
    pub released_by_name: Option<String>,
    pub release_note: Option<String>,
    pub released_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateHoldTargetDto {
    pub scope_type: String,
    pub scope_ref: String,
    pub display_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateQualityHoldRequest {
    pub scope_type: String,
    pub scope_ref: String,
    pub display_label: Option<String>,
    pub reason: String,
    pub severity: Option<String>,
    #[serde(default)]
    pub create_ticket: bool,
    #[serde(default)]
    pub related_targets: Vec<CreateHoldTargetDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseQualityHoldRequest {
    pub release_note: Option<String>,
    #[serde(default = "default_true_bool")]
    pub release_children: bool,
}

fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelatedHoldCandidateDto {
    pub scope_type: String,
    pub scope_ref: String,
    pub display_label: String,
    pub relation_reason: String,
    pub already_held: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolingItemDto {
    pub id: i64,
    pub tool_code: String,
    pub name: String,
    pub workstation_code: Option<String>,
    pub calibration_due: Option<String>,
    pub max_cycles: i64,
    pub current_cycles: i64,
    pub status: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompetencyDto {
    pub id: i64,
    pub operator_id: i64,
    pub operator_code: String,
    pub operator_name: String,
    pub workstation_code: String,
    pub level_name: String,
    pub certified_until: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertCompetencyRequest {
    pub operator_id: i64,
    pub workstation_code: String,
    pub level_name: String,
    pub certified_until: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LotTraceStepDto {
    pub stage: String,
    pub reference: String,
    pub item_code: String,
    pub qty: f64,
    pub actor: String,
    pub workstation_or_wh: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LotTraceResultDto {
    pub query: String,
    pub current_stock: Vec<InventoryLotDto>,
    pub forward_and_backward_steps: Vec<LotTraceStepDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientUpdateManifestDto {
    pub available: bool,
    pub version: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub published_at: String,
    pub release_notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiThemeConfigDto {
    pub default_theme_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfigDto {
    pub enabled: bool,
    /// "LOCAL_GGUF" | "OPENROUTER"
    pub provider: String,
    pub gguf_path: String,
    pub llama_cli_path: String,
    pub local_url: String,
    pub openrouter_api_key: String,
    pub openrouter_model: String,
    pub allow_shift_lead: bool,
    pub allow_dev_code_mode: bool,
    pub source_workspace_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiChatRequest {
    pub prompt: String,
    /// "ASK" | "DEV_PATCH"
    pub mode: String,
    pub target_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiChatResponse {
    pub provider_used: String,
    pub reply: String,
    pub proposal_id: Option<i64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiPatchProposalDto {
    pub id: i64,
    pub author_code: String,
    pub request_text: String,
    pub ai_summary: String,
    pub target_file: Option<String>,
    pub patch_preview: String,
    pub status: String,
    pub build_output: Option<String>,
    pub created_at: DateTime<Utc>,
    pub deployed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowNodePosDto {
    /// "CENTER" | "PLANT" | "HALL" | "WORKSTATION"
    pub kind: String,
    pub code: String,
    pub flow_x: i32,
    pub flow_y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveFlowLayoutRequest {
    pub nodes: Vec<FlowNodePosDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveProcessItemDto {
    pub operation_id: i64,
    pub gyr_number: String,
    pub item_code: String,
    pub item_name: String,
    pub op_number: i32,
    pub op_name: String,
    pub workstation_code: String,
    pub workstation_name: String,
    pub plant_code: String,
    pub hall_code: Option<String>,
    pub hall_name: Option<String>,
    pub status: String,
    pub workers: Vec<String>,
    pub workers_count: usize,
    pub started_at: DateTime<Utc>,
    pub downtime_reason: Option<String>,
    pub good_qty: f64,
    pub scrap_qty: f64,
    pub open_qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowMapSnapshotDto {
    pub center_x: i32,
    pub center_y: i32,
    pub plants: Vec<PlantDto>,
    pub halls: Vec<HallDto>,
    pub workstations: Vec<WorkstationLiveStatusDto>,
    pub live_processes: Vec<LiveProcessItemDto>,
    pub lan_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalInfoDto {
    pub client_instance_id: String,
    pub custom_name: Option<String>,
    pub ip_address: String,
    pub device_info: String,
    pub workstation_code: Option<String>,
    pub last_operator_code: Option<String>,
    pub last_operator_name: Option<String>,
    pub online: bool,
    pub last_seen_at: String,
    pub first_seen_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalIdentityDto {
    pub client_instance_id: String,
    pub custom_name: Option<String>,
    pub workstation_code: Option<String>,
    pub ip_address: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameTerminalRequest {
    pub custom_name: String,
    pub workstation_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintOperatorQrRequest {
    pub printer_id: i64,
    #[serde(default = "default_qr_copies")]
    pub copies: u32,
}

fn default_qr_copies() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedDrawingsConfigDto {
    pub shared_dir: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedDrawingEntryDto {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub ext: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedBrowseResponseDto {
    pub shared_dir: String,
    pub current_subpath: String,
    pub configured: bool,
    pub entries: Vec<SharedDrawingEntryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloorMapElementDto {
    #[serde(default)]
    pub id: i64,
    pub kind: String, // "LINE", "BOX", "DOOR", "WINDOW", "EMERGENCY_EXIT", "AIRLOCK", "MACHINE", "TERMINAL", "LABEL"
    #[serde(default)]
    pub label: String,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub x2: f32,
    #[serde(default)]
    pub y2: f32,
    #[serde(default = "default_elem_w")]
    pub w: f32,
    #[serde(default = "default_elem_h")]
    pub h: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default = "default_elem_color")]
    pub color_hex: String,
    #[serde(default = "default_stroke_w")]
    pub stroke_width: f32,
    #[serde(default)]
    pub linked_code: Option<String>,
    #[serde(default)]
    pub layer_order: i32,
}

fn default_elem_w() -> f32 { 110.0 }
fn default_elem_h() -> f32 { 60.0 }
fn default_elem_color() -> String { "#38BDF8".into() }
fn default_stroke_w() -> f32 { 2.0 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveFloorMapElementsRequest {
    pub elements: Vec<FloorMapElementDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "payload")]
pub enum WsEvent {
    #[serde(rename = "CONNECTED")]
    Connected { server_time: DateTime<Utc>, connected_clients: usize },
    #[serde(rename = "FORCE_LOGOUT")]
    ForceLogout { operator_id: i64, reason: String },
    #[serde(rename = "SESSION_SUPERSEDED")]
    SessionSuperseded {
        operator_id: i64,
        session_id: i64,
        new_client_instance_id: String,
        new_terminal_name: String,
        new_workstation_code: String,
        new_ip: String,
        reason: String,
    },
    #[serde(rename = "TERMINAL_RENAMED")]
    TerminalRenamed {
        client_instance_id: String,
        custom_name: Option<String>,
        workstation_code: Option<String>,
    },
    #[serde(rename = "OLM_CLOCKOUT")]
    OlmClockOut { operator_id: i64, kicked_jobs_count: usize, has_anomaly: bool },
    #[serde(rename = "MES_UPDATED")]
    MesUpdated { workstation_code: String, action: String },
    #[serde(rename = "TAKT_PROPOSAL_CREATED")]
    TaktProposalCreated { proposal_id: i64, key: String, deviation_pct: f64 },
    #[serde(rename = "TICKET_UPDATED")]
    TicketUpdated { ticket_id: i64, priority: String, status: String },
    #[serde(rename = "COMMENT_ADDED")]
    CommentAdded { entity_type: String, entity_id: String, is_pinned_warning: bool },
    #[serde(rename = "PRINTER_STATUS")]
    PrinterStatus { printer_id: i64, online: bool },
    #[serde(rename = "CONNECTION_LOST")]
    ConnectionLost { operator_id: i64, workstation_code: String },
    #[serde(rename = "MEO_CALL_UPDATED")]
    MeoCallUpdated {
        request_id: i64,
        action: String,
        gyr_number: String,
        workstation_code: String,
        priority: String,
        actor_name: String,
        status: String,
    },
    #[serde(rename = "DAILY_TASKS_UPDATED")]
    DailyTasksUpdated {
        plant_code: String,
        operator_id: i64,
        work_date: String,
    },
    #[serde(rename = "STOCKTAKE_UPDATED")]
    StocktakeUpdated {
        session_id: i64,
        action: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeoCallDto {
    pub id: i64,
    pub scope_type: String, // "OPERATION" | "WORK_ORDER"
    pub gyr_id: String,
    pub gyr_number: String,
    pub operation_id: Option<i64>,
    pub op_number: Option<i32>,
    pub op_name: Option<String>,
    pub item_code: String,
    pub item_name: String,
    pub workstation_code: String,
    pub terminal_name: String,
    pub priority: String, // "NORMAL" | "URGENT" | "CRITICAL"
    pub reason: String,
    pub requested_by_operator_id: i64,
    pub requested_by_code: String,
    pub requested_by_name: String,
    pub requested_at: DateTime<Utc>,
    pub status: String, // "OPEN" | "CLAIMED" | "COMPLETED" | "CANCELLED"
    pub claimed_by_operator_id: Option<i64>,
    pub claimed_by_code: Option<String>,
    pub claimed_by_name: Option<String>,
    pub claimed_at: Option<DateTime<Utc>>,
    pub fai_record_id: Option<i64>,
    pub resolution_status: Option<String>, // "PASSED" | "FAILED" | "HOLD"
    pub resolution_note: Option<String>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMeoCallRequest {
    pub scope_type: String,
    pub gyr_id: String,
    pub operation_id: Option<i64>,
    pub workstation_code: Option<String>,
    pub terminal_name: Option<String>,
    pub priority: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteMeoCallRequest {
    pub resolution_status: String,
    pub resolution_note: String,
    pub fai_record_id: Option<i64>,
}

// === v3.10.0: OPCIONÁLIS NAPI MŰSZAKVEZETŐI FELADATTERV & LELTÁROZÁS (ANDROID ZEBRA) ===

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyOperatorTaskDto {
    pub id: i64,
    pub work_date: String,
    pub plant_code: String,
    pub operator_id: i64,
    pub operator_code: String,
    pub operator_name: String,
    pub operation_id: Option<i64>,
    pub gyr_id: Option<String>,
    pub gyr_number: Option<String>,
    pub item_code: Option<String>,
    pub item_name: Option<String>,
    pub op_number: Option<i32>,
    pub op_name: Option<String>,
    pub workstation_code: Option<String>,
    pub open_qty: Option<f64>,
    pub completed_qty: Option<f64>,
    pub title: String,
    pub target_qty: Option<f64>,
    pub notes: String,
    pub seq_order: i32,
    pub status: String, // "PENDING" | "IN_PROGRESS" | "DONE" | "SKIPPED"
    pub assigned_by_code: String,
    pub assigned_by_name: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyTasksOverviewDto {
    pub enabled: bool,
    pub work_date: String,
    pub tasks: Vec<DailyOperatorTaskDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDailyTaskRequest {
    pub work_date: Option<String>,
    pub plant_code: Option<String>,
    pub operator_id: i64,
    pub operation_id: Option<i64>,
    pub title: Option<String>,
    pub target_qty: Option<f64>,
    pub notes: Option<String>,
    pub seq_order: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateDailyTaskRequest {
    pub status: Option<String>,
    pub seq_order: Option<i32>,
    pub target_qty: Option<f64>,
    pub notes: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StocktakeSessionDto {
    pub id: i64,
    pub code: String,
    pub title: String,
    pub warehouse_code: Option<String>,
    pub status: String, // "OPEN" | "CLOSED" | "CANCELLED"
    pub notes: String,
    pub created_by_code: String,
    pub created_at: String,
    pub closed_by_code: Option<String>,
    pub closed_at: Option<String>,
    pub total_items: i64,
    pub counted_items: i64,
    pub discrepancy_items: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StocktakeItemDto {
    pub id: i64,
    pub session_id: i64,
    pub item_code: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse_code: String,
    pub lot_ref: String,
    pub expected_qty: f64,
    pub counted_qty: Option<f64>,
    pub variance_qty: Option<f64>,
    pub last_scanned_at: Option<String>,
    pub last_scanned_by: Option<String>,
    pub scanner_device: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StocktakeDetailDto {
    pub session: StocktakeSessionDto,
    pub items: Vec<StocktakeItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateStocktakeRequest {
    pub title: String,
    pub warehouse_code: Option<String>,
    pub notes: Option<String>,
    #[serde(default = "default_true")]
    pub preload_lots: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanStocktakeRequest {
    pub barcode_or_item: String,
    pub warehouse_code: Option<String>,
    pub lot_ref: Option<String>,
    pub qty: f64,
    /// "ADD" (alapértelmezett, hozzáad az aktuális számláláshoz) vagy "SET" (felülírja a számlált mennyiséget)
    pub mode: Option<String>,
    pub scanner_device: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseStocktakeRequest {
    #[serde(default = "default_true")]
    pub apply_adjustments: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarcodeLookupDto {
    pub barcode: String,
    pub found: bool,
    pub item: Option<ItemDto>,
    pub matched_warehouse: Option<String>,
    pub matched_lot_ref: Option<String>,
    pub lots: Vec<InventoryLotDto>,
    pub warehouses: Vec<String>,
}
