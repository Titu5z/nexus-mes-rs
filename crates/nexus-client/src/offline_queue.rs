use crate::api_client::ApiClient;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;

const QUEUE_FILE: &str = "offline_queue.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineQueueItem {
    pub path: String,
    pub body_json: serde_json::Value,
    pub label: String,
    pub queued_at: String,
}

#[derive(Default)]
pub struct OfflineQueue {
    pub items: Vec<OfflineQueueItem>,
}

impl OfflineQueue {
    pub fn load() -> Self {
        let items = fs::read_to_string(QUEUE_FILE)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { items }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.items) {
            let _ = fs::write(QUEUE_FILE, json);
        }
    }

    pub fn enqueue(&mut self, path: &str, body_json: serde_json::Value, label: impl Into<String>) {
        self.items.push(OfflineQueueItem {
            path: path.to_string(),
            body_json,
            label: label.into(),
            queued_at: Utc::now().to_rfc3339(),
        });
        self.save();
    }

    pub fn flush(&mut self, api: &ApiClient) -> (usize, Option<String>) {
        if self.items.is_empty() || api.token.is_none() {
            return (0, None);
        }
        let mut sent = 0usize;
        let mut remaining = Vec::new();
        let mut first_err = None;
        for (idx, item) in self.items.iter().enumerate() {
            match api.post::<_, serde_json::Value>(&item.path, &item.body_json) {
                Ok(_) => sent += 1,
                Err(e) => {
                    first_err = Some(e);
                    remaining.extend(self.items[idx..].iter().cloned());
                    break;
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
