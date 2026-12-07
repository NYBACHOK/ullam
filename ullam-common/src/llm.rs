use std::path::PathBuf;

use schemars::JsonSchema;
use serde::de::DeserializeOwned;

/// Specification of the model that a backend should load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Model {
    /// Use an already downloaded model.
    Local(PathBuf),
    /// Download a model from `HuggingFace` (or use a cached version).
    HuggingFace {
        model: String,
        owner: String,
        repo: String,
    },
}

/// Optional reasoning effort hint for reasoning-capable models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReasoningEffort {
    /// Do not request a specific reasoning effort.
    #[default]
    None,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl From<ReasoningEffort> for async_openai::types::chat::ReasoningEffort {
    fn from(value: ReasoningEffort) -> Self {
        match value {
            ReasoningEffort::None => Self::None,
            ReasoningEffort::Minimal => Self::Minimal,
            ReasoningEffort::Low => Self::Low,
            ReasoningEffort::Medium => Self::Medium,
            ReasoningEffort::High => Self::High,
            ReasoningEffort::Xhigh => Self::Xhigh,
            ReasoningEffort::Max => Self::Max,
        }
    }
}

/// Unified interface implemented by every LLM backend.
///
/// Backends are expected to manage their own resources (server process, HTTP
/// client, model files) and expose the same lifecycle to the CLI.
pub trait LlmBackend {
    /// Make sure all runtime dependencies required by the backend are present.
    fn download(&self) -> impl Future<Output = anyhow::Result<()>>;

    /// Load the configured model and make the backend ready to generate.
    fn load(&self) -> impl Future<Output = anyhow::Result<()>>;

    /// Stop the backend and release its resources.
    fn unload(&self) -> impl Future<Output = anyhow::Result<()>>;

    /// Generate a structured response for the given prompts.
    fn generate<T>(
        &self,
        system_prompt: &str,
        user_prompt: &str,
    ) -> impl Future<Output = anyhow::Result<T>>
    where
        T: JsonSchema + DeserializeOwned;
}
