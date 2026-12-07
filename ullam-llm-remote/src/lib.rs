use anyhow::Context;
use async_openai::{
    Client as OpenAIClient,
    config::OpenAIConfig,
    types::chat::{
        ChatCompletionRequestSystemMessageArgs, ChatCompletionRequestUserMessageArgs,
        CreateChatCompletionRequestArgs, ResponseFormat, ResponseFormatJsonSchema,
    },
};
use ullam_common::llm::{LlmBackend, ReasoningEffort as LlmReasoningEffort};

/// LLM backend for remote OpenAI-compatible providers.
pub struct RemoteLlm {
    client: OpenAIClient<OpenAIConfig>,
    model: String,
    reasoning_effort: LlmReasoningEffort,
}

impl RemoteLlm {
    /// Create a remote backend for an OpenAI-compatible API.
    ///
    /// `url` must point to the API base (for example `https://api.openai.com/v1`).
    #[must_use]
    pub fn new(
        api_key: impl Into<String>,
        url: impl Into<String>,
        model: impl Into<String>,
        reasoning_effort: LlmReasoningEffort,
    ) -> Self {
        let config = OpenAIConfig::new().with_api_base(url).with_api_key(api_key);

        Self {
            client: OpenAIClient::with_config(config),
            model: model.into(),
            reasoning_effort,
        }
    }
}

impl LlmBackend for RemoteLlm {
    fn download(&self) -> impl Future<Output = anyhow::Result<()>> {
        std::future::ready(Ok(()))
    }

    fn load(&self) -> impl Future<Output = anyhow::Result<()>> {
        std::future::ready(Ok(()))
    }

    fn unload(&self) -> impl Future<Output = anyhow::Result<()>> {
        std::future::ready(Ok(()))
    }

    async fn generate<T>(&self, system_prompt: &str, user_prompt: &str) -> anyhow::Result<T>
    where
        T: schemars::JsonSchema + serde::de::DeserializeOwned,
    {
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
            .model(self.model.clone())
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
