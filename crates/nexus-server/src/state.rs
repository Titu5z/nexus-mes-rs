use crate::config::AppConfig;
use crate::license::LicenseGuard;
use crate::ws_hub::WsHub;
use nexus_core::crypto::CryptoVault;
use sqlx::SqlitePool;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub vault: CryptoVault,
    pub config: AppConfig,
    pub jwt_secret: String,
    pub ws_hub: Arc<WsHub>,
    pub audit_lock: Arc<Mutex<()>>,
    pub license: Arc<LicenseGuard>,
}
