use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub tls: TlsConfig,
    pub olm: OlmConfig,
    pub takt_learning: TaktConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub vault_dir: String,
    pub master_key_file: String,
    pub jwt_secret_file: String,
    pub jwt_expiry_hours: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TlsConfig {
    pub enabled: bool,
    pub cert_path: String,
    pub key_path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OlmConfig {
    pub default_mode: String,
    pub max_shift_hours: i64,
    pub heartbeat_timeout_sec: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TaktConfig {
    pub min_samples: usize,
    pub deviation_threshold_percent: f64,
    pub auto_recheck_after_reject_samples: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                host: "0.0.0.0".into(),
                port: 8080,
                database_url: "sqlite://data/nexus_mes.db?mode=rwc".into(),
                vault_dir: "vault".into(),
                master_key_file: "vault/master.key".into(),
                jwt_secret_file: "vault/jwt.secret".into(),
                jwt_expiry_hours: 16,
            },
            tls: TlsConfig {
                enabled: false,
                cert_path: "vault/certs/server.crt".into(),
                key_path: "vault/certs/server.key".into(),
            },
            olm: OlmConfig {
                default_mode: "STRICT_AUTO_KICKOUT".into(),
                max_shift_hours: 12,
                heartbeat_timeout_sec: 300,
            },
            takt_learning: TaktConfig {
                min_samples: 5,
                deviation_threshold_percent: 10.0,
                auto_recheck_after_reject_samples: 10,
            },
        }
    }
}

impl AppConfig {
    pub fn load(path: &Path) -> Self {
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(cfg) = toml::from_str::<AppConfig>(&raw) {
                    return cfg;
                }
            }
        }
        Self::default()
    }
}
