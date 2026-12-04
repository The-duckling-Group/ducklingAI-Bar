use serde::{Deserialize, Serialize};

pub const MODEL_ID: &str = "max-1-small";
pub const MODEL_DISPLAY_NAME: &str = "Max-1-Small";
pub const MODEL_PARAMS_LABEL: &str = "4B Local Model";

#[derive(Debug, Clone, PartialEq)]
pub enum ServiceState {
    Checking,
    Unavailable {
        reason: String,
    },
    SetupRequired {
        first_launch: bool,
    },
    Installing {
        stage: String,
        progress: Option<f32>,
    },
    LoadingModel,
    Ready,
    DismissedWithoutAi,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct Exchange {
    pub prompt: String,
    pub response: String,
    pub streaming: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HealthResponse {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub version: Option<String>,
    #[serde(default)]
    pub resource_warning: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelsListResponse {
    #[serde(default)]
    pub data: Vec<ModelInfo>,
    #[serde(default)]
    pub models: Vec<ModelInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub installed: Option<bool>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub progress: Option<f32>,
}

impl ModelInfo {
    pub fn is_max_1_small(&self) -> bool {
        let id = self.id.to_ascii_lowercase();
        let name = self
            .name
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        id == MODEL_ID || name == MODEL_ID || id == "max_1_small"
    }

    pub fn is_installed(&self) -> bool {
        if let Some(installed) = self.installed {
            return installed;
        }
        matches!(
            self.status.as_deref().map(|s| s.to_ascii_lowercase()).as_deref(),
            Some("ready" | "loaded" | "installed" | "loading" | "idle")
        )
    }

    pub fn is_loading(&self) -> bool {
        matches!(
            self.status.as_deref().map(|s| s.to_ascii_lowercase()).as_deref(),
            Some("loading" | "warming")
        )
    }
}

#[derive(Debug, Clone)]
pub enum StreamEvent {
    Delta(String),
    Done,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum InstallEvent {
    Progress { stage: String, progress: Option<f32> },
    Completed,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalBarPreferences {
    /// Only tracks whether the user has seen the first-launch welcome screen.
    /// Conversations are NEVER stored.
    pub first_launch_seen: bool,
}
