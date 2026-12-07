use std::{
    fs::File,
    path::{Path, PathBuf},
};

use anyhow::Context;
use clap::CommandFactory;
use ullam_common::{
    APP_DATA_DIR, get_pre_processing_config,
    llm::{LlmBackend, Model},
};
use ullam_llm_local_llama::LocalLlama;
use ullam_llm_remote::RemoteLlm;
use ullam_preprocessor::VehicleType;

use crate::{Args, Backend, ReasoningEffort};

pub async fn process(
    backend: Backend,
    ardupilot_file: PathBuf,
    venicle_type: VehicleType,
    reasoning_effort: ReasoningEffort,
    save: bool,
) -> anyhow::Result<()> {
    match &backend {
        Backend::Local { path } if !path.ends_with(".gguf") => {
            Args::command()
                .error(
                    clap::error::ErrorKind::InvalidValue,
                    "Model file should be in `gguf` format",
                )
                .exit();
        }
        _ => (),
    }

    let dir = APP_DATA_DIR
        .join(format!("analyze_resylts_{}", time::UtcDateTime::now()).replace(' ', "_"));
    if save && !dir.exists() {
        std::fs::create_dir_all(&dir)?;
    }

    let config = get_pre_processing_config()?;

    let logs =
        ullam_parser::LogReader::new(File::open(&ardupilot_file).context("opening logs file")?);

    let processed = ullam_preprocessor::process_with_config(
        logs.into_iter().filter_map(std::result::Result::ok),
        config,
        venicle_type,
    );

    if save {
        let path = dir.join("preprocessing.json");

        tracing::info!("saving preprocessing results into: {}", path.display());

        let _ = std::fs::write(
            path,
            serde_json::to_string_pretty(&processed).expect("never fails"),
        )
        .inspect_err(|e| tracing::error!(error = ?e, "failed to save intermediate representation"));
    }

    let processed = processed.to_string();
    let reasoning_effort = ullam_common::llm::ReasoningEffort::from(reasoning_effort);

    match backend {
        Backend::Local { path } => {
            run_local(Model::Local(path), reasoning_effort, &processed, save, &dir).await
        }
        Backend::HuggingFace { model, owner, repo } => {
            run_local(
                Model::HuggingFace { model, owner, repo },
                reasoning_effort,
                &processed,
                save,
                &dir,
            )
            .await
        }
        Backend::Remote {
            api_key,
            url,
            model,
        } => {
            let backend = RemoteLlm::new(api_key, url, model, reasoning_effort);

            analyze(&backend, &processed, save, &dir).await
        }
    }
}

async fn run_local(
    model: Model,
    reasoning_effort: ullam_common::llm::ReasoningEffort,
    processed: &str,
    save: bool,
    dir: &Path,
) -> anyhow::Result<()> {
    let backend = LocalLlama::new(model, reasoning_effort);

    backend.download().await?;
    backend.load().await?;

    analyze(&backend, processed, save, dir).await
}

async fn analyze<B: LlmBackend>(
    backend: &B,
    processed: &str,
    save: bool,
    dir: &Path,
) -> anyhow::Result<()> {
    let aggregation_result = backend
        .generate::<ullam_llm::aggregate::FlightAggregation>(ullam_llm::AGGREGATE_PROMPT, processed)
        .await
        .context("aggregation stage")?;

    if save {
        let path = dir.join("aggregation.json");

        tracing::info!("saving aggregation results into: {}", path.display());

        let _ = std::fs::write(
            path,
            serde_json::to_string_pretty(&aggregation_result).expect("never fails"),
        )
        .inspect_err(|e| tracing::error!(error = ?e, "failed to save intermediate representation"));
    }

    let analyze_result = backend
        .generate::<ullam_llm::analysis::FlightAnalysis>(
            ullam_llm::ANALYZE_PROMPT,
            &aggregation_result.to_string(),
        )
        .await
        .context("analyze stage")?;

    if save {
        let path = dir.join("analysis.json");

        tracing::info!("saving analysis results into: {}", path.display());

        let _ = std::fs::write(
            path,
            serde_json::to_string_pretty(&analyze_result).expect("never fails"),
        )
        .inspect_err(|e| tracing::error!(error = ?e, "failed to save intermediate representation"));
    }

    println!("{analyze_result}");

    Ok(())
}
