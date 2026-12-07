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

/// Unified interface implemented by every LLM backend.
///
/// Backends are expected to manage their own resources (server process, HTTP
/// client, model files) and expose the same lifecycle to the CLI.
#[allow(async_fn_in_trait)]
pub trait LlmBackend {
    /// Make sure all runtime dependencies required by the backend are present.
    async fn download(&self) -> anyhow::Result<()>;

    /// Load the given model and make the backend ready to generate.
    async fn load(&self, model: Model) -> anyhow::Result<()>;

    /// Stop the backend and release its resources.
    async fn unload(&self) -> anyhow::Result<()>;

    /// Generate a structured response for the given prompts.
    async fn generate<T>(&self, system_prompt: &str, user_prompt: &str) -> anyhow::Result<T>
    where
        T: JsonSchema + DeserializeOwned;
}
