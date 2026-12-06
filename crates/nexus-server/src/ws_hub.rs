use nexus_core::models::WsEvent;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};

#[derive(Debug, Clone)]
pub struct ConnectedClientInfo {
    pub client_id: String,
    pub operator_id: Option<i64>,
    pub workstation_code: Option<String>,
    pub ip_address: String,
}

pub struct WsHub {
    tx: broadcast::Sender<String>,
    clients: Arc<RwLock<HashMap<String, ConnectedClientInfo>>>,
}

impl WsHub {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(512);
        Self {
            tx,
            clients: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.tx.subscribe()
    }

    pub async fn register_client(
        &self,
        client_id: String,
        operator_id: Option<i64>,
        workstation_code: Option<String>,
        ip_address: String,
    ) {
        let mut map = self.clients.write().await;
        map.insert(
            client_id.clone(),
            ConnectedClientInfo {
                client_id,
                operator_id,
                workstation_code,
                ip_address,
            },
        );
    }

    pub async fn connected_clients_snapshot(&self) -> HashMap<String, ConnectedClientInfo> {
        self.clients.read().await.clone()
    }

    pub async fn unregister_client(&self, client_id: &str) {
        let mut map = self.clients.write().await;
        map.remove(client_id);
    }

    pub async fn connected_count(&self) -> usize {
        self.clients.read().await.len()
    }

    pub async fn clients_by_workstation(&self) -> HashMap<String, usize> {
        let map = self.clients.read().await;
        let mut counts = HashMap::new();
        for info in map.values() {
            if let Some(ws) = &info.workstation_code {
                *counts.entry(ws.clone()).or_insert(0) += 1;
            }
        }
        counts
    }

    pub fn broadcast(&self, event: WsEvent) {
        if let Ok(json) = serde_json::to_string(&event) {
            let _ = self.tx.send(json);
        }
    }

    pub fn force_logout_operator(&self, operator_id: i64, reason: impl Into<String>) {
        self.broadcast(WsEvent::ForceLogout {
            operator_id,
            reason: reason.into(),
        });
    }
}
