use futures_util::StreamExt;
use nexus_core::models::*;
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio_tungstenite::connect_async;

#[derive(Clone)]
pub struct ApiClient {
    pub rt: Arc<Runtime>,
    pub http: Client,
    pub base_url: String,
    pub token: Option<String>,
    pub client_instance_id: String,
}

impl ApiClient {
    pub fn new(base_url: String, client_instance_id: String) -> Self {
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("Tokio runtime"),
        );
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("HTTP client");
        Self {
            rt,
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            token: None,
            client_instance_id,
        }
    }

    pub fn set_base_url(&mut self, url: &str) {
        self.base_url = url.trim_end_matches('/').to_string();
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.get(&url);
        if let Some(tok) = &self.token {
            req = req.bearer_auth(tok);
        }
        self.rt.block_on(async move {
            let resp = req.send().await.map_err(|e| format!("Hálózati hiba: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(extract_error(status.as_u16(), &txt));
            }
            resp.json::<T>()
                .await
                .map_err(|e| format!("JSON feldolgozási hiba: {e}"))
        })
    }

    pub fn get_text(&self, path: &str) -> Result<String, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.get(&url);
        if let Some(tok) = &self.token {
            req = req.bearer_auth(tok);
        }
        self.rt.block_on(async move {
            let resp = req.send().await.map_err(|e| format!("Hálózati hiba: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(extract_error(status.as_u16(), &txt));
            }
            resp.text().await.map_err(|e| format!("Szöveg hiba: {e}"))
        })
    }

    pub fn get_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.get(&url);
        if let Some(tok) = &self.token {
            req = req.bearer_auth(tok);
        }
        self.rt.block_on(async move {
            let resp = req.send().await.map_err(|e| format!("Hálózati hiba: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(extract_error(status.as_u16(), &txt));
            }
            resp.bytes()
                .await
                .map(|b| b.to_vec())
                .map_err(|e| format!("Bájt olvasási hiba: {e}"))
        })
    }

    pub fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, String> {
        self.post_with_opts(path, body, 10, None)
    }

    pub fn post_with_event_id<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        event_id: Option<&str>,
    ) -> Result<T, String> {
        self.post_with_opts(path, body, 10, event_id)
    }

    pub fn post_long<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        timeout_secs: u64,
    ) -> Result<T, String> {
        self.post_with_opts(path, body, timeout_secs, None)
    }

    fn post_with_opts<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        timeout_secs: u64,
        event_id: Option<&str>,
    ) -> Result<T, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self
            .http
            .post(&url)
            .timeout(std::time::Duration::from_secs(timeout_secs))
            .json(body);
        if let Some(ev) = event_id {
            req = req.header("X-Client-Event-Id", ev);
        }
        if let Some(tok) = &self.token {
            req = req.bearer_auth(tok);
        }
        self.rt.block_on(async move {
            let resp = req.send().await.map_err(|e| format!("Hálózati hiba: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(extract_error(status.as_u16(), &txt));
            }
            resp.json::<T>()
                .await
                .map_err(|e| format!("JSON feldolgozási hiba: {e}"))
        })
    }

    pub fn put<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.put(&url).json(body);
        if let Some(tok) = &self.token {
            req = req.bearer_auth(tok);
        }
        self.rt.block_on(async move {
            let resp = req.send().await.map_err(|e| format!("Hálózati hiba: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(extract_error(status.as_u16(), &txt));
            }
            resp.json::<T>()
                .await
                .map_err(|e| format!("JSON feldolgozási hiba: {e}"))
        })
    }

    pub fn patch<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.patch(&url).json(body);
        if let Some(tok) = &self.token {
            req = req.bearer_auth(tok);
        }
        self.rt.block_on(async move {
            let resp = req.send().await.map_err(|e| format!("Hálózati hiba: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(extract_error(status.as_u16(), &txt));
            }
            resp.json::<T>()
                .await
                .map_err(|e| format!("JSON feldolgozási hiba: {e}"))
        })
    }

    pub fn delete<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.delete(&url);
        if let Some(tok) = &self.token {
            req = req.bearer_auth(tok);
        }
        self.rt.block_on(async move {
            let resp = req.send().await.map_err(|e| format!("Hálózati hiba: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(extract_error(status.as_u16(), &txt));
            }
            resp.json::<T>()
                .await
                .map_err(|e| format!("JSON feldolgozási hiba: {e}"))
        })
    }

    pub fn check_health(&self) -> bool {
        let url = format!("{}/api/v1/health", self.base_url);
        let http = self.http.clone();
        self.rt.block_on(async move {
            match http.get(&url).send().await {
                Ok(r) => r.status().is_success(),
                Err(_) => false,
            }
        })
    }

    /// Starts a persistent WebSocket listener + Heartbeat background task.
    pub fn start_ws_and_heartbeat(
        &self,
        operator_id: i64,
        workstation: String,
        egui_ctx: egui::Context,
    ) -> (Receiver<WsEvent>, Sender<()>) {
        let (ev_tx, ev_rx) = mpsc::channel::<WsEvent>();
        let (stop_tx, mut stop_rx) = tokio::sync::oneshot::channel::<()>();
        let (hb_stop_tx, hb_stop_rx) = mpsc::channel::<()>();

        let ws_base = self
            .base_url
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1);
        let ws_url = format!(
            "{ws_base}/ws?operator_id={operator_id}&workstation={}&client_id={}",
            urlencoding::encode(&workstation),
            urlencoding::encode(&self.client_instance_id)
        );

        let http = self.http.clone();
        let hb_url = format!(
            "{}/api/v1/auth/heartbeat?client_id={}&workstation={}",
            self.base_url,
            urlencoding::encode(&self.client_instance_id),
            urlencoding::encode(&workstation),
        );
        let token = self.token.clone().unwrap_or_default();
        let ev_tx_hb = ev_tx.clone();
        let egui_ctx_hb = egui_ctx.clone();
        let cid_hb = self.client_instance_id.clone();

        self.rt.spawn(async move {
            // Heartbeat loop (also detects session supersede / 401 kickout and terminal rename!)
            let hb_task = tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(6));
                loop {
                    interval.tick().await;
                    if hb_stop_rx.try_recv().is_ok() {
                        break;
                    }
                    match http
                        .post(&hb_url)
                        .bearer_auth(&token)
                        .json(&serde_json::json!({}))
                        .send()
                        .await
                    {
                        Ok(resp) => {
                            let st = resp.status();
                            if st == reqwest::StatusCode::UNAUTHORIZED {
                                let txt = resp.text().await.unwrap_or_default();
                                let reason = extract_error(401, &txt);
                                let _ = ev_tx_hb.send(WsEvent::ForceLogout {
                                    operator_id,
                                    reason,
                                });
                                egui_ctx_hb.request_repaint();
                                break;
                            } else if st.is_success() {
                                if let Ok(v) = resp.json::<serde_json::Value>().await {
                                    if let Some(tname) = v.get("terminal_name").and_then(|x| x.as_str()) {
                                        let _ = ev_tx_hb.send(WsEvent::TerminalRenamed {
                                            client_instance_id: cid_hb.clone(),
                                            custom_name: Some(tname.to_string()),
                                            workstation_code: None,
                                        });
                                    }
                                }
                            }
                        }
                        Err(_) => {}
                    }
                }
            });

            // Reconnecting WebSocket loop
            loop {
                tokio::select! {
                    _ = &mut stop_rx => break,
                    conn = connect_async(&ws_url) => {
                        match conn {
                            Ok((ws_stream, _)) => {
                                let (_, mut read) = ws_stream.split();
                                while let Some(msg_res) = read.next().await {
                                    if let Ok(tokio_tungstenite::tungstenite::Message::Text(txt)) = msg_res {
                                        if let Ok(ev) = serde_json::from_str::<WsEvent>(&txt) {
                                            let _ = ev_tx.send(ev);
                                            egui_ctx.request_repaint();
                                        }
                                    }
                                }
                                let _ = ev_tx.send(WsEvent::ConnectionLost {
                                    operator_id,
                                    workstation_code: workstation.clone(),
                                });
                                egui_ctx.request_repaint();
                            }
                            Err(_) => {
                                let _ = ev_tx.send(WsEvent::ConnectionLost {
                                    operator_id,
                                    workstation_code: workstation.clone(),
                                });
                                egui_ctx.request_repaint();
                            }
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            hb_task.abort();
            let _ = stop_tx;
        });

        (ev_rx, hb_stop_tx)
    }
}

fn extract_error(code: u16, body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
            return err.to_string();
        }
    }
    format!("HTTP {code}: {body}")
}
