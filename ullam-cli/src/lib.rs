use std::path::PathBuf;

use ullam_preprocessor::VehicleType;

pub mod ir;
pub mod llm;

#[derive(clap_derive::Parser)]
#[non_exhaustive]
pub struct Args {
    /// The path to the model
    #[command(subcommand)]
    pub command: Subcommand,
    /// Save analyzing result into app dir
    #[arg(short, long, required = false, global = true, default_value_t = false)]
    pub save: bool,
    #[arg(short = 'i', long, global = true, required = false)]
    pub ardupilot_file: Option<PathBuf>,
    #[arg(long, required = false, global = true, default_value_t = VehicleType::Plane)]
    pub vehicle_type: VehicleType,

    /// Reasoning effort hint for reasoning-capable models.
    #[arg(long, global = true, required = false, default_value = "none")]
    pub reasoning_effort: ReasoningEffort,

    #[arg(long, global = true, required = false, default_value_t = default_log_level())]
    pub log_level: tracing::Level,
}

fn default_log_level() -> tracing::Level {
    if cfg!(debug_assertions) {
        tracing::Level::DEBUG
    } else {
        tracing::Level::INFO
    }
}

#[derive(clap_derive::Subcommand)]
pub enum Subcommand {
    /// Full processing of BIN file with analysis by LLM of choice
    #[clap(name = "llm")]
    #[command(subcommand)]
    Llm(Backend),
    /// Process BIN file and output only results of pre-processing stage to manual analysis
    #[clap(name = "ir")]
    IR {
        /// File for outputing result, if not specified will print result to stdout
        #[arg(short, long, required = false)]
        output: Option<PathBuf>,
    },
}

#[derive(clap_derive::Subcommand, Debug, Clone)]
pub enum Backend {
    /// Use an already downloaded model
    Local {
        /// The path to the model.
        #[arg(required = true)]
        path: PathBuf,
    },
    /// Download a model from huggingface (or use a cached version)
    #[clap(name = "hf-model")]
    HuggingFace {
        /// the model name.
        #[arg(required = false, default_value_t = String::from("Ministral-3-14B-Reasoning-2512-Q4_K_M.gguf"))]
        model: String,
        /// owner of the repo
        #[arg(required = false, default_value_t = String::from("mistralai"))]
        owner: String,
        /// the repo containing the model.
        #[arg(required = false, default_value_t = String::from("Ministral-3-14B-Reasoning-2512-GGUF"))]
        repo: String,
    },
    /// Use a remote OpenAI-compatible provider
    #[clap(name = "remote")]
    Remote {
        /// API key for the remote provider
        #[arg(required = true)]
        api_key: String,
        /// Base URL of the OpenAI-compatible API (for example <https://api.openai.com/v1>)
        #[arg(required = true)]
        url: String,
        /// Model name to request from the provider
        #[arg(default_value_t = String::from("gpt-4o-mini"))]
        model: String,
    },
}

#[derive(clap_derive::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningEffort {
    None,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl From<ReasoningEffort> for ullam_common::llm::ReasoningEffort {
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
