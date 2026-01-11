use crate::clipboard::ClipboardEntry;
use crate::events::EventEmitter;
use crate::network::protocol::*;
use crate::protocol::EngineEvent;
use crate::settings::{is_trusted, update_last_seen, TrustedDevice};
use crate::state::EngineState;
use axum::{
    extract::{ConnectInfo, Extension},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::cors::{Any, CorsLayer};

/// Shared state for the network server
pub struct ServerState<E: EventEmitter> {
    pub engine_state: Arc<EngineState>,
    pub emitter: Arc<E>,
    pub pending_transfers: RwLock<HashMap<String, PendingClipboard>>,
    pub approved_tokens: RwLock<HashMap<String, bool>>,
}

pub struct NetworkServer<E: EventEmitter> {
    port: u16,
    state: Arc<ServerState<E>>,
}

impl<E: EventEmitter> NetworkServer<E> {
    pub fn new(port: u16, engine_state: Arc<EngineState>, emitter: Arc<E>) -> Self {
        Self {
            port,
            state: Arc::new(ServerState {
                engine_state,
                emitter,
                pending_transfers: RwLock::new(HashMap::new()),
                approved_tokens: RwLock::new(HashMap::new()),
            }),
        }
    }

    pub async fn start(self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let cors = CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers(Any);

        let app = Router::new()
            .route("/clipboard", post(receive_clipboard::<E>))
            .route("/clipboard/approve", post(approve_transfer::<E>))
            .route("/clipboard/reject", post(reject_transfer::<E>))
            .route("/health", get(health_check))
            .route("/info", get(device_info::<E>))
            .layer(cors)
            .layer(Extension(self.state.clone()));

        let addr = SocketAddr::from(([0, 0, 0, 0], self.port));
        log::info!("Network server listening on {}", addr);

        let listener = tokio::net::TcpListener::bind(addr).await?;
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await?;

        Ok(())
    }

    /// Get the server state for approval handling
    pub fn state(&self) -> Arc<ServerState<E>> {
        self.state.clone()
    }
}

/// Receive clipboard from another device
async fn receive_clipboard<E: EventEmitter>(
    Extension(state): Extension<Arc<ServerState<E>>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(request): Json<ClipboardTransferRequest>,
) -> Result<Json<ClipboardTransferResponse>, StatusCode> {
    let sender_ip = addr.ip().to_string();

    // Check if sender is trusted
    let trusted = {
        let devices = state
            .engine_state
            .trusted_devices
            .read()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        is_trusted(&devices, &sender_ip)
    };

    if trusted {
        // Update last seen for trusted device
        {
            let mut devices = state
                .engine_state
                .trusted_devices
                .write()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            update_last_seen(&mut devices, &sender_ip);
        }

        match accept_clipboard(&state, &request).await {
            Ok(_) => Ok(Json(ClipboardTransferResponse {
                accepted: true,
                message: None,
                status: TransferStatus::Accepted,
            })),
            Err(e) => Ok(Json(ClipboardTransferResponse {
                accepted: false,
                message: Some(e),
                status: TransferStatus::Error,
            })),
        }
    } else {
        // Queue for approval
        let pending = PendingClipboard {
            request: request.clone(),
            received_at: chrono::Utc::now().timestamp_millis(),
        };

        // Store pending transfer
        {
            let mut pending_transfers = state.pending_transfers.write().await;
            pending_transfers.insert(request.id.clone(), pending.clone());
        }

        // Emit event via the EventEmitter trait
        if let Err(e) = state
            .emitter
            .emit(EngineEvent::ClipboardApprovalNeeded(pending))
        {
            log::error!("Failed to emit approval event: {}", e);
        }

        Ok(Json(ClipboardTransferResponse {
            accepted: false,
            message: Some("Awaiting user approval".to_string()),
            status: TransferStatus::Pending,
        }))
    }
}

/// Accept a clipboard transfer (internal, called after user approval)
async fn accept_clipboard<E: EventEmitter>(
    state: &ServerState<E>,
    request: &ClipboardTransferRequest,
) -> Result<(), String> {
    let settings = state
        .engine_state
        .settings
        .read()
        .map_err(|e| e.to_string())?;

    // Convert transfer content to clipboard content
    let content = request.content.to_clipboard_content(
        &state.engine_state.images_dir,
        settings.max_image_size_bytes(),
    )?;

    // Create clipboard entry
    let mut entry = match &content {
        crate::clipboard::ClipboardContent::Text(text) => ClipboardEntry::new_text(text.clone()),
        crate::clipboard::ClipboardContent::Image(img) => ClipboardEntry::new_image(img.clone()),
    };

    // Set source as remote
    entry.source = crate::clipboard::ClipboardSource::Remote {
        device_name: request.sender_device_name.clone(),
        ip: request.sender_ip.clone(),
    };

    // Save to database
    {
        let db = state
            .engine_state
            .database
            .lock()
            .map_err(|e| e.to_string())?;
        db.insert_entry(&entry).map_err(|e| e.to_string())?;
    }

    // Set system clipboard
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    match &content {
        crate::clipboard::ClipboardContent::Text(text) => {
            clipboard.set_text(text).map_err(|e| e.to_string())?;
        }
        crate::clipboard::ClipboardContent::Image(img_data) => {
            let path = state.engine_state.images_dir.join(&img_data.filename);
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();

            let image_data = arboard::ImageData {
                width: width as usize,
                height: height as usize,
                bytes: std::borrow::Cow::Owned(rgba.into_raw()),
            };
            clipboard
                .set_image(image_data)
                .map_err(|e| e.to_string())?;
        }
    }

    // Emit event via the EventEmitter trait
    if let Err(e) = state.emitter.emit(EngineEvent::ClipboardReceived(entry)) {
        log::error!("Failed to emit clipboard-received event: {}", e);
    }

    Ok(())
}

/// Approve transfer request (from API call)
#[derive(serde::Deserialize)]
struct ApproveRequest {
    id: String,
    trust_device: bool,
}

async fn approve_transfer<E: EventEmitter>(
    Extension(state): Extension<Arc<ServerState<E>>>,
    Json(req): Json<ApproveRequest>,
) -> Result<Json<ClipboardTransferResponse>, StatusCode> {
    // Get pending transfer
    let pending = {
        let mut pending_transfers = state.pending_transfers.write().await;
        pending_transfers.remove(&req.id)
    };

    let Some(pending) = pending else {
        return Ok(Json(ClipboardTransferResponse {
            accepted: false,
            message: Some("Transfer not found or expired".to_string()),
            status: TransferStatus::Error,
        }));
    };

    // Add to trusted devices if requested
    if req.trust_device {
        if let Ok(mut devices) = state.engine_state.trusted_devices.write() {
            let device = TrustedDevice {
                ip: pending.request.sender_ip.clone(),
                device_name: pending.request.sender_device_name.clone(),
                added_at: chrono::Utc::now().timestamp_millis(),
                last_seen: Some(chrono::Utc::now().timestamp_millis()),
            };
            devices.retain(|d| d.ip != device.ip);
            devices.push(device);
        }
    }

    // Accept the clipboard
    match accept_clipboard(&state, &pending.request).await {
        Ok(_) => {
            // Mark as approved
            let mut approved = state.approved_tokens.write().await;
            approved.insert(req.id, true);

            Ok(Json(ClipboardTransferResponse {
                accepted: true,
                message: None,
                status: TransferStatus::Accepted,
            }))
        }
        Err(e) => Ok(Json(ClipboardTransferResponse {
            accepted: false,
            message: Some(e),
            status: TransferStatus::Error,
        })),
    }
}

/// Reject transfer request (from API call)
#[derive(serde::Deserialize)]
struct RejectRequest {
    id: String,
}

async fn reject_transfer<E: EventEmitter>(
    Extension(state): Extension<Arc<ServerState<E>>>,
    Json(req): Json<RejectRequest>,
) -> Result<Json<ClipboardTransferResponse>, StatusCode> {
    // Remove pending transfer
    {
        let mut pending_transfers = state.pending_transfers.write().await;
        pending_transfers.remove(&req.id);
    }

    // Mark as rejected
    {
        let mut approved = state.approved_tokens.write().await;
        approved.insert(req.id, false);
    }

    Ok(Json(ClipboardTransferResponse {
        accepted: false,
        message: Some("Transfer rejected by user".to_string()),
        status: TransferStatus::Rejected,
    }))
}

/// Health check endpoint
async fn health_check() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        app: "gosh-clipboard".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

/// Device info endpoint
async fn device_info<E: EventEmitter>(
    Extension(state): Extension<Arc<ServerState<E>>>,
) -> Json<DeviceInfoResponse> {
    let device_name = state
        .engine_state
        .settings
        .read()
        .map(|s| s.device_name.clone())
        .unwrap_or_else(|_| "Unknown".to_string());

    Json(DeviceInfoResponse {
        device_name,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    })
}
