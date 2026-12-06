use crate::api_client::ApiClient;
use chrono::Utc;
use nexus_core::models::{
    ActiveJobDto, DowntimeReasonDto, LoginResponse, OperationQueueDto, ScrapReasonDto,
    WorkstationDto,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

const QUEUE_FILE: &str = "offline_queue.json";
const CACHE_FILE: &str = "offline_cache.json";
static EVENT_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn is_network_error(err: &str) -> bool {
    err.starts_with("Hálózati hiba:")
        || err.contains("connection refused")
        || err.contains("timed out")
        || err.contains("dns error")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineQueueItem {
    #[serde(default)]
    pub event_id: String,
    pub path: String,
    pub body_json: serde_json::Value,
    pub label: String,
    pub queued_at: String,
    #[serde(default)]
    pub temp_job_id: Option<i64>,
}

#[derive(Default)]
pub struct OfflineQueue {
    pub items: Vec<OfflineQueueItem>,
}

impl OfflineQueue {
    pub fn load() -> Self {
        let mut items: Vec<OfflineQueueItem> = fs::read_to_string(QUEUE_FILE)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        for (i, it) in items.iter_mut().enumerate() {
            if it.event_id.trim().is_empty() {
                it.event_id = format!("OFF-LEGACY-{i}");
            }
        }
        Self { items }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.items) {
            let _ = fs::write(QUEUE_FILE, json);
        }
    }

    pub fn enqueue_with_temp(
        &mut self,
        path: &str,
        body_json: serde_json::Value,
        label: impl Into<String>,
        temp_job_id: Option<i64>,
    ) {
        let seq = EVENT_SEQ.fetch_add(1, Ordering::Relaxed);
        let event_id = format!("OFF-{}-{seq}", Utc::now().timestamp_millis());
        self.items.push(OfflineQueueItem {
            event_id,
            path: path.to_string(),
            body_json,
            label: label.into(),
            queued_at: Utc::now().to_rfc3339(),
            temp_job_id,
        });
        self.save();
    }

    /// Replays all pending offline mutations sequentially and maps temporary negative job IDs
    /// created offline to real server active_job_id values.
    pub fn flush(&mut self, api: &ApiClient) -> (usize, Option<String>) {
        if self.items.is_empty() || api.token.is_none() {
            return (0, None);
        }
        let mut sent = 0usize;
        let mut remaining = Vec::new();
        let mut first_err = None;
        let mut temp_id_map: HashMap<i64, i64> = HashMap::new();

        for (idx, orig_item) in self.items.iter().enumerate() {
            let mut item = orig_item.clone();
            // Rewrite path/body references to any temp_job_id resolved earlier in this batch
            for (tmp_id, real_id) in &temp_id_map {
                let needle = format!("/jobs/{tmp_id}/");
                if item.path.contains(&needle) {
                    item.path = item.path.replace(&needle, &format!("/jobs/{real_id}/"));
                }
                if item
                    .body_json
                    .get("active_job_id")
                    .and_then(|v| v.as_i64())
                    == Some(*tmp_id)
                {
                    item.body_json["active_job_id"] = serde_json::json!(*real_id);
                }
            }

            let ev_id = if item.event_id.is_empty() {
                None
            } else {
                Some(item.event_id.as_str())
            };

            match api.post_with_event_id::<_, serde_json::Value>(&item.path, &item.body_json, ev_id) {
                Ok(resp_val) => {
                    if let Some(tmp_id) = item.temp_job_id {
                        if let Some(real_id) = resp_val.get("id").and_then(|v| v.as_i64()) {
                            temp_id_map.insert(tmp_id, real_id);
                        }
                    }
                    sent += 1;
                }
                Err(e) => {
                    // Network error stops flush so ordering is preserved; business conflict skips after reporting
                    if is_network_error(&e) {
                        first_err = Some(e);
                        remaining.extend(self.items[idx..].iter().cloned());
                        break;
                    } else {
                        first_err = Some(format!("'{}' egyeztetési hiba: {e}", item.label));
                    }
                }
            }
        }
        if sent > 0 || remaining.len() != self.items.len() {
            self.items = remaining;
            self.save();
        }
        (sent, first_err)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedProfile {
    pub username: String,
    pub secret_sha256: String,
    pub login_response: LoginResponse,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OfflineCache {
    pub workstations: Vec<WorkstationDto>,
    pub operations: Vec<OperationQueueDto>,
    pub active_jobs: Vec<ActiveJobDto>,
    pub downtime_reasons: Vec<DowntimeReasonDto>,
    pub scrap_reasons: Vec<ScrapReasonDto>,
    pub terminal_name: Option<String>,
    pub profiles: Vec<CachedProfile>,
    pub updated_at: String,
}

impl OfflineCache {
    pub fn load() -> Self {
        fs::read_to_string(CACHE_FILE)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(CACHE_FILE, json);
        }
    }

    pub fn remember_login(&mut self, username: &str, secret: &str, resp: &LoginResponse) {
        let norm_u = username.trim().to_lowercase();
        let hash = hash_offline_secret(&norm_u, secret.trim());
        self.profiles.retain(|p| p.username != norm_u);
        self.profiles.push(CachedProfile {
            username: norm_u,
            secret_sha256: hash,
            login_response: resp.clone(),
        });
        if resp.terminal_name.is_some() {
            self.terminal_name = resp.terminal_name.clone();
        }
        self.updated_at = Utc::now().to_rfc3339();
        self.save();
    }

    pub fn verify_offline_login(&self, username: &str, secret: &str) -> Option<LoginResponse> {
        let norm_u = username.trim().to_lowercase();
        let hash = hash_offline_secret(&norm_u, secret.trim());
        self.profiles
            .iter()
            .find(|p| (p.username == norm_u || p.login_response.operator.code.to_lowercase() == norm_u) && p.secret_sha256 == hash)
            .map(|p| p.login_response.clone())
    }
}

fn hash_offline_secret(username: &str, secret: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"NEXUS_OFFLINE_SALT_v32:");
    h.update(username.as_bytes());
    h.update(b":");
    h.update(secret.as_bytes());
    hex::encode(h.finalize())
}
