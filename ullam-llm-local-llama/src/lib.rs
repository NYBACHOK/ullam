use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::Context;
use async_openai::{
    Client as OpenAIClient,
    config::OpenAIConfig,
    types::chat::{
        ChatCompletionRequestSystemMessageArgs, ChatCompletionRequestUserMessageArgs,
        CreateChatCompletionRequestArgs, ResponseFormat, ResponseFormatJsonSchema,
    },
};
use tokio::process::Child;
use ullam_common::{
    APP_DATA_DIR,
    hf_progress_logger::ChunkProgressLogger,
    llm::{LlmBackend, Model, ReasoningEffort as LlmReasoningEffort},
};

mod download;
mod gh_release_reader;
mod serve;

pub const LLM_DATA_DIR: &str = "llm";
pub const LLM_MODELS_DIR: &str = "models";

pub(crate) const LLM_PORT: u16 = 9931;

const LLM_API_BASE: &str = "http://localhost:9931/v1";
const TIMEOUT: Duration = Duration::from_mins(1);

pub struct LocalLlama {
    data_dir: PathBuf,
    model: Model,
    reasoning_effort: LlmReasoningEffort,
    child: Mutex<Option<Child>>,
    is_loaded: AtomicBool,
    client: OpenAIClient<OpenAIConfig>,
}

impl LocalLlama {
    #[must_use]
    pub fn new(model: Model, reasoning_effort: LlmReasoningEffort) -> Self {
        Self::with_data_dir(APP_DATA_DIR.join(LLM_DATA_DIR), model, reasoning_effort)
    }

    #[must_use]
    pub fn with_data_dir(
        dir: impl Into<PathBuf>,
        model: Model,
        reasoning_effort: LlmReasoningEffort,
    ) -> Self {
        let config = OpenAIConfig::new()
            .with_api_base(LLM_API_BASE)
            .with_api_key("not-needed-for-local");

        Self {
            data_dir: dir.into(),
            model,
            reasoning_effort,
            child: Mutex::new(None),
            is_loaded: AtomicBool::new(false),
            client: OpenAIClient::with_config(config),
        }
    }

    fn child_lock(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Option<Child>>> {
        self.child.lock().map_err(|_| {
            anyhow::anyhow!("POISONED LOCK: Failed to acquire LLM_CHILD_PROCESS mutex lock")
        })
    }

    async fn wait_until_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        let start = Instant::now();

        tracing::info!("Waiting for LLM server to start");

        while start.elapsed() < timeout {
            if self.client.models().list().await.is_ok() {
                tokio::time::sleep(Duration::from_secs(6)).await;

                tracing::info!("LLM engine is fully loaded and accepting requests");
                return Ok(());
            }
        }

        anyhow::bail!("Timed out waiting for LLM server readiness")
    }
}

impl LlmBackend for LocalLlama {
    async fn download(&self) -> anyhow::Result<()> {
        let binary = serve::binary_location(&self.data_dir);

        if tokio::fs::try_exists(&binary)
            .await
            .with_context(|| format!("failed to check whether {} exists", binary.display()))?
        {
            tracing::debug!(binary = %binary.display(), "llama server binary is already present");
            return Ok(());
        }

        tracing::warn!(binary = %binary.display(), "llama bin not found, downloading new");

        let cache_dir = dirs::config_local_dir().unwrap_or_else(std::env::temp_dir);

        create_dir_if_not_exists(&cache_dir)
            .await
            .with_context(|| format!("failed to create cache dir: {}", cache_dir.display()))?;

        create_dir_if_not_exists(&self.data_dir)
            .await
            .with_context(|| format!("failed to create target dir: {}", self.data_dir.display()))?;

        download::download(cache_dir, &self.data_dir).await?;

        Ok(())
    }

    async fn load(&self) -> anyhow::Result<()> {
        let model_path = get_or_load(self.model.clone()).await?;

        {
            let mut child = self.child_lock()?;

            if child.is_none() {
                let process = serve::llama_serve(&self.data_dir, model_path)?;
                *child = Some(process);
            } else {
                tracing::warn!("Tried to init new server instance while old is still running");
            }
        }

        self.is_loaded.store(true, Ordering::SeqCst);

        self.wait_until_ready(TIMEOUT).await?;

        Ok(())
    }

    async fn unload(&self) -> anyhow::Result<()> {
        let child = self.child_lock()?.take();

        if let Some(mut child) = child {
            let _ = child.kill().await;
        }

        self.is_loaded.store(false, Ordering::SeqCst);

        Ok(())
    }

    async fn generate<T>(&self, system_prompt: &str, user_prompt: &str) -> anyhow::Result<T>
    where
        T: schemars::JsonSchema + serde::de::DeserializeOwned,
    {
        if !self.is_loaded.load(Ordering::SeqCst) {
            anyhow::bail!("You need to start llm engine first");
        }

        let response_format = ResponseFormat::JsonSchema {
            json_schema: ResponseFormatJsonSchema {
                name: "flight_analysis".to_string(),
                description: Some("Evidence-based analysis of an ArduPilot flight log".to_string()),
                schema: serde_json::to_value(schemars::schema_for!(T)).expect("never fails"),
                strict: Some(true),
            },
        };

        let mut request = CreateChatCompletionRequestArgs::default();
        request
            .messages([
                ChatCompletionRequestSystemMessageArgs::default()
                    .content(system_prompt)
                    .build()?
                    .into(),
                ChatCompletionRequestUserMessageArgs::default()
                    .content(user_prompt)
                    .build()?
                    .into(),
            ])
            .response_format(response_format)
            .reasoning_effort(self.reasoning_effort);

        let request = request.build()?;

        let mut response = self.client.chat().create(request).await?;

        let msg = response
            .choices
            .pop()
            .and_then(|c| c.message.content.clone())
            .ok_or_else(|| {
                anyhow::anyhow!("failed to retrieve any choice content from model response")
            })?;

        serde_json::from_str(&msg).context("deserialization of response")
    }
}

async fn create_dir_if_not_exists(path: &Path) -> std::io::Result<()> {
    if !tokio::fs::try_exists(path).await? {
        tokio::fs::create_dir_all(path).await?;
    }
    Ok(())
}

async fn get_or_load(model: Model) -> anyhow::Result<PathBuf> {
    fn check_is_gguf(name: impl AsRef<str>) -> anyhow::Result<()> {
        if !name.as_ref().ends_with(".gguf") {
            return Err(anyhow::anyhow!("Not a GGUF model"));
        }

        Ok(())
    }

    match model {
        Model::Local(path) => {
            check_is_gguf(path.to_string_lossy())?;

            Ok(path)
        }
        Model::HuggingFace { model, owner, repo } => {
            check_is_gguf(&model)?;

            hf_hub::HFClientBuilder::new()
                .build()
                .with_context(|| "unable to create huggingface api")?
                .model(owner, repo)
                .download_file()
                .filename(model)
                .progress(ChunkProgressLogger::default())
                .send()
                .await
                .with_context(|| "unable to download model")
        }
    }
}
