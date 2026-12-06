use crate::api::auth_api::upsert_terminal_seen;
use crate::audit::record_audit;
use crate::auth::PeerIp;
use crate::state::AppState;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    response::IntoResponse,
};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use nexus_core::models::WsEvent;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct WsQuery {
    pub operator_id: Option<i64>,
    pub workstation: Option<String>,
    pub client_id: Option<String>,
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    PeerIp(ip_address): PeerIp,
    State(state): State<AppState>,
    Query(q): Query<WsQuery>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state, q, ip_address))
}

async fn handle_socket(socket: WebSocket, state: AppState, q: WsQuery, ip_address: String) {
    let client_id = q.client_id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let ws_name = q.workstation.clone().unwrap_or_else(|| "-".into());
    tracing::info!(
        "[WS_CONNECT] client_id={} ip={} operator_id={:?} workstation={}",
        client_id,
        ip_address,
        q.operator_id,
        ws_name
    );
    let _ = upsert_terminal_seen(
        &state,
        &client_id,
        &ip_address,
        None,
        q.workstation.as_deref(),
        None,
        None,
    )
    .await;
    let _ = record_audit(
        &state,
        q.operator_id,
        None,
        &ip_address,
        "WS_CONNECT",
        "ws_clients",
        &client_id,
        None,
        Some(format!(r#"{{"workstation":"{ws_name}","ip":"{ip_address}"}}"#)),
    )
    .await;

    state
        .ws_hub
        .register_client(
            client_id.clone(),
            q.operator_id,
            q.workstation.clone(),
            ip_address.clone(),
        )
        .await;

    let mut rx = state.ws_hub.subscribe();
    let (mut sender, mut receiver) = socket.split();

    let count = state.ws_hub.connected_count().await;
    if let Ok(welcome) = serde_json::to_string(&WsEvent::Connected {
        server_time: Utc::now(),
        connected_clients: count,
    }) {
        let _ = sender.send(Message::Text(welcome)).await;
    }

    let send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if sender.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    let recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            if let Message::Close(_) = msg {
                break;
            }
        }
    });

    tokio::select! {
        _ = send_task => {},
        _ = recv_task => {},
    }

    state.ws_hub.unregister_client(&client_id).await;
    tracing::info!(
        "[WS_DISCONNECT] client_id={} operator_id={:?} workstation={}",
        client_id,
        q.operator_id,
        ws_name
    );
    let _ = record_audit(
        &state,
        q.operator_id,
        None,
        "ws",
        "WS_DISCONNECT",
        "ws_clients",
        &client_id,
        None,
        Some(format!(r#"{{"workstation":"{ws_name}"}}"#)),
    )
    .await;
}
