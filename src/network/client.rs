use crate::network::protocol::*;
use reqwest::Client;
use std::time::Duration;

pub struct NetworkClient {
    client: Client,
}

impl NetworkClient {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("Failed to create HTTP client");

        Self { client }
    }

    /// Send clipboard to another device
    pub async fn send_clipboard(
        &self,
        target_ip: &str,
        port: u16,
        request: ClipboardTransferRequest,
    ) -> Result<ClipboardTransferResponse, String> {
        let url = format!("http://{}:{}/clipboard", target_ip, port);

        let response = self
            .client
            .post(&url)
            .json(&request)
            .send()
            .await
            .map_err(|e| format!("Failed to send request: {}", e))?;

        let status = response.status();
        let body: ClipboardTransferResponse = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        if status.is_success() || status.as_u16() == 202 {
            Ok(body)
        } else {
            Err(body.message.unwrap_or_else(|| "Unknown error".to_string()))
        }
    }

    /// Check if a peer is reachable
    pub async fn check_peer(&self, target_ip: &str, port: u16) -> Result<bool, String> {
        let url = format!("http://{}:{}/health", target_ip, port);

        match self.client.get(&url).send().await {
            Ok(response) => Ok(response.status().is_success()),
            Err(_) => Ok(false),
        }
    }

    /// Get peer device info
    pub async fn get_peer_info(
        &self,
        target_ip: &str,
        port: u16,
    ) -> Result<DeviceInfoResponse, String> {
        let url = format!("http://{}:{}/info", target_ip, port);

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Failed to connect: {}", e))?;

        response
            .json()
            .await
            .map_err(|e| format!("Failed to parse response: {}", e))
    }
}

impl Default for NetworkClient {
    fn default() -> Self {
        Self::new()
    }
}
