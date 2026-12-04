use crate::models::{
    ChatMessage, HealthResponse, InstallEvent, LocalBarPreferences, ModelInfo, ModelsListResponse,
    StreamEvent, MODEL_ID,
};
use futures::StreamExt;
use reqwest::Client;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;

const DEFAULT_SERVICE_URL: &str = "http://127.0.0.1:11435";

#[derive(Debug, Clone)]
pub enum ProbeResult {
    Ready {
        resource_warning: Option<String>,
    },
    LoadingModel,
    ModelNotInstalled,
    ServiceUnavailable(String),
}

#[derive(Debug, Clone)]
pub struct DucklingAiClient {
    base_url: String,
    client: Client,
    auth_token: Option<String>,
}

impl DucklingAiClient {
    pub fn new() -> Result<Self, String> {
        let base_url = resolve_service_url()?;
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| format!("Failed to initialize local HTTP client: {e}"))?;
        let auth_token = load_local_auth_token();

        Ok(Self {
            base_url,
            client,
            auth_token,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(token) = &self.auth_token {
            req.bearer_auth(token)
        } else {
            req
        }
    }

    /// Check ducklingAI Services availability and Max-1-Small readiness.
    pub async fn probe(&self) -> ProbeResult {
        // 1. Check service health
        let health = match self.fetch_health().await {
            Ok(h) => h,
            Err(reason) => return ProbeResult::ServiceUnavailable(reason),
        };

        // 2. Check Max-1-Small status
        match self.fetch_max_1_small_status().await {
            Ok(Some(info)) => {
                if !info.is_installed() {
                    ProbeResult::ModelNotInstalled
                } else if info.is_loading() {
                    ProbeResult::LoadingModel
                } else {
                    ProbeResult::Ready {
                        resource_warning: health.resource_warning,
                    }
                }
            }
            Ok(None) => ProbeResult::ModelNotInstalled,
            Err(reason) => ProbeResult::ServiceUnavailable(reason),
        }
    }

    async fn fetch_health(&self) -> Result<HealthResponse, String> {
        let candidates = [
            format!("{}/health", self.base_url),
            format!("{}/v1/health", self.base_url),
        ];

        let mut last_err = String::new();
        for url in &candidates {
            let req = self.apply_auth(self.client.get(url));
            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    let parsed = resp
                        .json::<HealthResponse>()
                        .await
                        .unwrap_or(HealthResponse {
                            status: "ok".to_string(),
                            version: None,
                            resource_warning: None,
                        });
                    if parsed.status.eq_ignore_ascii_case("error")
                        || parsed.status.eq_ignore_ascii_case("unavailable")
                    {
                        return Err("ducklingAI Services reported an unhealthy state.".to_string());
                    }
                    return Ok(parsed);
                }
                Ok(resp) if resp.status().as_u16() == 404 => {
                    last_err = "Health endpoint not found".to_string();
                    continue;
                }
                Ok(resp) => {
                    return Err(format!(
                        "ducklingAI Services returned HTTP {}",
                        resp.status().as_u16()
                    ));
                }
                Err(err) => {
                    last_err = humanize_reqwest_error(&err);
                }
            }
        }

        Err(if last_err.is_empty() {
            "Could not reach ducklingAI Services on localhost.".to_string()
        } else {
            last_err
        })
    }

    async fn fetch_max_1_small_status(&self) -> Result<Option<ModelInfo>, String> {
        let model_url = format!("{}/v1/models/{}", self.base_url, MODEL_ID);
        let resp = self
            .apply_auth(self.client.get(&model_url))
            .send()
            .await
            .map_err(|e| humanize_reqwest_error(&e))?;

        if resp.status().is_success() {
            let info = resp
                .json::<ModelInfo>()
                .await
                .map_err(|e| format!("Invalid model status payload: {e}"))?;
            return Ok(Some(info));
        }

        if resp.status().as_u16() == 404 {
            // Fall back to listing /v1/models
            let list_url = format!("{}/v1/models", self.base_url);
            let list_resp = self
                .apply_auth(self.client.get(&list_url))
                .send()
                .await
                .map_err(|e| humanize_reqwest_error(&e))?;

            if list_resp.status().as_u16() == 404 {
                return Ok(None);
            }
            if !list_resp.status().is_success() {
                return Err(format!(
                    "Model query failed with HTTP {}",
                    list_resp.status().as_u16()
                ));
            }

            let list = list_resp
                .json::<ModelsListResponse>()
                .await
                .map_err(|e| format!("Invalid models list payload: {e}"))?;

            let found = list
                .data
                .into_iter()
                .chain(list.models.into_iter())
                .find(|m| m.is_max_1_small());
            return Ok(found);
        }

        Err(format!(
            "Model status check returned HTTP {}",
            resp.status().as_u16()
        ))
    }

    /// Explicitly install Max-1-Small via ducklingAI Services (never called without user consent).
    pub async fn install_max_1_small(&self, tx: mpsc::UnboundedSender<InstallEvent>) {
        let url = format!("{}/v1/models/install", self.base_url);
        let req = self
            .apply_auth(self.client.post(&url))
            .json(&json!({ "model": MODEL_ID }));

        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(InstallEvent::Failed(humanize_reqwest_error(&e)));
                return;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            let msg = extract_error_message(&body)
                .unwrap_or_else(|| format!("Installation failed with HTTP {status}"));
            let _ = tx.send(InstallEvent::Failed(msg));
            return;
        }

        let is_sse = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|ct| ct.contains("text/event-stream"))
            .unwrap_or(false);

        if is_sse {
            let mut stream = resp.bytes_stream();
            let mut buffer = String::new();
            while let Some(chunk) = stream.next().await {
                match chunk {
                    Ok(bytes) => {
                        buffer.push_str(&String::from_utf8_lossy(&bytes));
                        while let Some(pos) = buffer.find('\n') {
                            let line = buffer[..pos].trim().to_string();
                            buffer.drain(..=pos);
                            if let Some(data) = line.strip_prefix("data:") {
                                let data = data.trim();
                                if data == "[DONE]" {
                                    let _ = tx.send(InstallEvent::Completed);
                                    return;
                                }
                                if let Ok(val) = serde_json::from_str::<Value>(data) {
                                    if let Some(err) = val.get("error").and_then(|e| e.as_str()) {
                                        let _ = tx.send(InstallEvent::Failed(err.to_string()));
                                        return;
                                    }
                                    let stage = val
                                        .get("stage")
                                        .or_else(|| val.get("status"))
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("Installing Max-1-Small...")
                                        .to_string();
                                    let progress = val
                                        .get("progress")
                                        .and_then(|p| p.as_f64())
                                        .map(|p| (p as f32).clamp(0.0, 1.0));
                                    if stage.eq_ignore_ascii_case("ready")
                                        || stage.eq_ignore_ascii_case("completed")
                                    {
                                        let _ = tx.send(InstallEvent::Completed);
                                        return;
                                    }
                                    let _ = tx.send(InstallEvent::Progress { stage, progress });
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(InstallEvent::Failed(humanize_reqwest_error(&e)));
                        return;
                    }
                }
            }
        }

        // Poll model readiness if installation endpoint returned immediately or stream ended
        for _ in 0..300 {
            match self.fetch_max_1_small_status().await {
                Ok(Some(info)) => {
                    if info.is_installed() && !info.is_loading() {
                        let _ = tx.send(InstallEvent::Completed);
                        return;
                    }
                    let stage = info
                        .status
                        .clone()
                        .unwrap_or_else(|| "Downloading Max-1-Small...".to_string());
                    let _ = tx.send(InstallEvent::Progress {
                        stage,
                        progress: info.progress,
                    });
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = tx.send(InstallEvent::Failed(e));
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        let _ = tx.send(InstallEvent::Failed(
            "Timed out waiting for Max-1-Small installation to finish.".to_string(),
        ));
    }

    /// Stream a chat completion from ducklingAI Services using Max-1-Small.
    pub async fn stream_chat(
        &self,
        messages: Vec<ChatMessage>,
        tx: mpsc::UnboundedSender<StreamEvent>,
    ) {
        let url = format!("{}/v1/chat/completions", self.base_url);
        let payload = json!({
            "model": MODEL_ID,
            "messages": messages,
            "stream": true
        });

        let resp = match self
            .apply_auth(self.client.post(&url))
            .json(&payload)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(StreamEvent::Error(humanize_reqwest_error(&e)));
                return;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            let msg = match status {
                429 => "ducklingAI Services is busy (resource limit reached). Please wait a moment and try again.".to_string(),
                503 => extract_error_message(&body).unwrap_or_else(|| {
                    "Max-1-Small is currently loading or unavailable due to system resource limits.".to_string()
                }),
                _ => extract_error_message(&body)
                    .unwrap_or_else(|| format!("ducklingAI Services error (HTTP {status})")),
            };
            let _ = tx.send(StreamEvent::Error(msg));
            return;
        }

        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();

        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    buffer.push_str(&String::from_utf8_lossy(&bytes));
                    while let Some(pos) = buffer.find('\n') {
                        let line = buffer[..pos].trim().to_string();
                        buffer.drain(..=pos);

                        if line.is_empty() || line.starts_with(':') {
                            continue;
                        }

                        if let Some(data) = line.strip_prefix("data:") {
                            let data = data.trim();
                            if data == "[DONE]" {
                                let _ = tx.send(StreamEvent::Done);
                                return;
                            }
                            if let Ok(val) = serde_json::from_str::<Value>(data) {
                                if let Some(err) = val
                                    .get("error")
                                    .and_then(|e| e.get("message").or(Some(e)))
                                    .and_then(|m| m.as_str())
                                {
                                    let _ = tx.send(StreamEvent::Error(err.to_string()));
                                    return;
                                }
                                if let Some(delta) = extract_delta_text(&val) {
                                    if !delta.is_empty() {
                                        let _ = tx.send(StreamEvent::Delta(delta));
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(StreamEvent::Error(humanize_reqwest_error(&e)));
                    return;
                }
            }
        }

        let _ = tx.send(StreamEvent::Done);
    }
}

fn extract_delta_text(val: &Value) -> Option<String> {
    // OpenAI-compatible SSE: choices[0].delta.content
    if let Some(content) = val
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("delta"))
        .and_then(|d| d.get("content"))
        .and_then(|s| s.as_str())
    {
        return Some(content.to_string());
    }

    // Fallback: choices[0].text or top-level delta/content
    if let Some(content) = val
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("text"))
        .and_then(|s| s.as_str())
    {
        return Some(content.to_string());
    }

    val.get("delta")
        .or_else(|| val.get("content"))
        .and_then(|s| s.as_str())
        .map(|s| s.to_string())
}

fn extract_error_message(body: &str) -> Option<String> {
    let val = serde_json::from_str::<Value>(body).ok()?;
    val.get("error")
        .and_then(|e| e.get("message").or(Some(e)))
        .or_else(|| val.get("message"))
        .and_then(|m| m.as_str())
        .map(|s| s.to_string())
}

fn humanize_reqwest_error(err: &reqwest::Error) -> String {
    if err.is_connect() {
        "ducklingAI Services is not running or unreachable on localhost.".to_string()
    } else if err.is_timeout() {
        "Timed out waiting for ducklingAI Services.".to_string()
    } else {
        format!("Local service communication error: {err}")
    }
}

fn resolve_service_url() -> Result<String, String> {
    let raw = std::env::var("DUCKLINGAI_SERVICES_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_SERVICE_URL.to_string());

    let trimmed = raw.trim().trim_end_matches('/').to_string();
    if !is_loopback_url(&trimmed) {
        return Err(
            "Blocked non-local service URL. ducklingAI Bar only communicates with local ducklingAI Services."
                .to_string(),
        );
    }
    Ok(trimmed)
}

/// Enforce strict local-only communication (no cloud / external AI providers).
pub fn is_loopback_url(url: &str) -> bool {
    let without_scheme = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or("");
    let host_port = without_scheme.split('/').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or("")
    };

    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn load_local_auth_token() -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        candidates.push(PathBuf::from(runtime_dir).join("ducklingai/auth.token"));
    }
    if let Some(data_dir) = dirs::data_local_dir() {
        candidates.push(data_dir.join("ducklingai/auth.token"));
    }
    if let Some(config_dir) = dirs::config_dir() {
        candidates.push(config_dir.join("ducklingai/auth.token"));
    }

    for path in candidates {
        if let Ok(token) = std::fs::read_to_string(path) {
            let trimmed = token.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn prefs_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("ducklingai-bar/preferences.json"))
}

pub fn load_preferences() -> LocalBarPreferences {
    let Some(path) = prefs_path() else {
        return LocalBarPreferences::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_preferences(prefs: &LocalBarPreferences) {
    let Some(path) = prefs_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = std::fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::is_loopback_url;

    #[test]
    fn loopback_guard_allows_local_only() {
        assert!(is_loopback_url("http://127.0.0.1:11435"));
        assert!(is_loopback_url("http://localhost:11435"));
        assert!(is_loopback_url("http://[::1]:11435"));
        assert!(!is_loopback_url("https://api.openai.com/v1"));
        assert!(!is_loopback_url("http://192.168.1.50:11435"));
        assert!(!is_loopback_url("not-a-url"));
    }
}
