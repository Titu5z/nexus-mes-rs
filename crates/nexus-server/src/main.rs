mod api;
mod audit;
mod auth;
mod config;
mod db;
mod error;
mod license;
mod network;
mod services;
mod state;
mod ws_hub;

use crate::config::AppConfig;
use crate::services::watchdog::spawn_watchdog;
use crate::state::AppState;
use crate::ws_hub::WsHub;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use nexus_core::crypto::CryptoVault;
use rand::RngCore;
use std::fs::{self, OpenOptions};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::Mutex;
use tracing_subscriber::fmt::writer::MakeWriterExt;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn load_or_init_jwt_secret(path: &Path) -> anyhow::Result<String> {
    if let Ok(env_secret) = std::env::var("NEXUS_JWT_SECRET") {
        if !env_secret.trim().is_empty() {
            return Ok(env_secret);
        }
    }
    if path.exists() {
        return Ok(fs::read_to_string(path)?.trim().to_string());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut bytes = [0u8; 48];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let secret = B64.encode(bytes);
    fs::write(path, &secret)?;
    Ok(secret)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    fs::create_dir_all("logs")?;
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("[{}] PANIC: {info}\n", chrono::Utc::now().to_rfc3339());
        let _ = OpenOptions::new()
            .create(true)
            .append(true)
            .open("logs/server_crash.log")
            .and_then(|mut f| std::io::Write::write_all(&mut f, msg.as_bytes()));
        eprintln!("{msg}");
    }));
    let log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("logs/mes_server.log")?;
    let shared_writer = std::io::stdout.and(StdMutex::new(log_file));

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "nexus_server=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer().with_writer(shared_writer).with_ansi(false))
        .init();

    let cfg_path = Path::new("config.toml");
    let config = AppConfig::load(cfg_path);

    let vault = CryptoVault::load_or_init(Path::new(&config.server.master_key_file))
        .map_err(anyhow::Error::msg)?;
    let jwt_secret = load_or_init_jwt_secret(Path::new(&config.server.jwt_secret_file))?;
    let license = license::LicenseGuard::load_and_prompt(
        Path::new(&config.server.vault_dir),
        vault.clone(),
    );

    let pool = db::init_db(&config, &vault).await?;
    let ws_hub = Arc::new(WsHub::new());

    let state = AppState {
        db: pool,
        vault,
        config: config.clone(),
        jwt_secret,
        ws_hub,
        audit_lock: Arc::new(Mutex::new(())),
        license: license.clone(),
    };

    let shutdown_pool = state.db.clone();
    spawn_watchdog(state.clone());
    license::spawn_license_ticker(license);

    let app = api::build_router(state);
    let addr: SocketAddr = format!("{}:{}", config.server.host, config.server.port).parse()?;
    let lan_ips = network::detect_lan_ipv4_addresses();
    tracing::info!("================================================================");
    tracing::info!("  MES KÖZPONTI SZERVER (Készítette: Titusz&AG)");
    tracing::info!("  Offline LAN üzemmód: nincs internet-függőség, OLM vezérlés kizárólag a szerveren");
    tracing::info!("  Bind:             http://{addr}");
    for ip in &lan_ips {
        tracing::info!("  LAN API (Kliensek): http://{ip}:{}", config.server.port);
        tracing::info!("  LAN WebSocket:      ws://{ip}:{}/ws", config.server.port);
    }
    if lan_ips.is_empty() {
        tracing::info!("  Helyi API:        http://127.0.0.1:{}", config.server.port);
    }
    tracing::info!("  Alapértelmezett felhasználók:");
    tracing::info!("    admin / admin123 (Rendszer Admin)");
    tracing::info!("    vezeto / vezeto123 (Műszakvezető)");
    tracing::info!("    kg-78 / 1234 (Operátor - LASZLO VIKTOR TITUSZ)");
    tracing::info!("    kg-51 / 1234 (Operátor - Nagy István)");
    tracing::info!("================================================================");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = tokio::signal::ctrl_c().await;
        tracing::info!("Leállítási jelzés érkezett — SQLite WAL checkpoint és tiszta leállás...");
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&shutdown_pool)
            .await;
    })
    .await?;
    Ok(())
}
