use ullam_common::llm::{LlmBackend, Model};

/// Placeholder for a future remote LLM backend.
///
/// The interface is already wired through [`ullam_common::llm::LlmBackend`],
/// but the remote implementation is not available yet.
#[derive(Debug, Default, Clone, Copy)]
pub struct RemoteLlm;

#[allow(clippy::unused_async, clippy::unused_async_trait_impl)]
impl LlmBackend for RemoteLlm {
    async fn download(&self) -> anyhow::Result<()> {
        anyhow::bail!("remote LLM backend is not implemented yet")
    }

    async fn load(&self, _model: Model) -> anyhow::Result<()> {
        anyhow::bail!("remote LLM backend is not implemented yet")
    }

    async fn unload(&self) -> anyhow::Result<()> {
        anyhow::bail!("remote LLM backend is not implemented yet")
    }

    async fn generate<T>(&self, _system_prompt: &str, _user_prompt: &str) -> anyhow::Result<T>
    where
        T: schemars::JsonSchema + serde::de::DeserializeOwned,
    {
        anyhow::bail!("remote LLM backend is not implemented yet")
    }
}
