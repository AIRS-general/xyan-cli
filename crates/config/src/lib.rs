//! Configuration loading, defaults, and path helpers for global/workspace
//! settings, environment overrides, and log file locations.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_MODEL: &str = "qwen2.5-coder:7b";
pub const DEFAULT_LLAMA_BASE_URL: &str = "http://localhost:8080";
pub const DEFAULT_MAX_CONTEXT_BYTES: usize = 120_000;
pub const DEFAULT_SHELL_TIMEOUT_SECONDS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    Prompt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub model: String,
    pub llama_base_url: String,
    pub workspace_root: Option<PathBuf>,
    pub approval_mode: ApprovalMode,
    pub max_context_bytes: usize,
    pub shell_timeout_seconds: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ConfigOverrides {
    pub model: Option<String>,
    pub workspace_root: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct PartialConfig {
    model: Option<String>,
    llama_base_url: Option<String>,
    workspace_root: Option<PathBuf>,
    approval_mode: Option<ApprovalMode>,
    max_context_bytes: Option<usize>,
    shell_timeout_seconds: Option<u64>,
}

impl Config {
    pub fn load(overrides: ConfigOverrides) -> anyhow::Result<Self> {
        let home_config = read_optional_config(&global_config_path())?;
        let workspace_config = read_optional_config(&workspace_config_path()?)?;

        let merged = merge_partial(home_config, workspace_config);
        let env_model = env::var("XYAN_MODEL")
            .ok()
            .filter(|value| !value.trim().is_empty());

        Ok(Self {
            model: overrides
                .model
                .or(merged.model)
                .or(env_model)
                .unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            llama_base_url: merged
                .llama_base_url
                .unwrap_or_else(|| DEFAULT_LLAMA_BASE_URL.to_string()),
            workspace_root: overrides.workspace_root.or(merged.workspace_root),
            approval_mode: merged.approval_mode.unwrap_or(ApprovalMode::Prompt),
            max_context_bytes: merged
                .max_context_bytes
                .unwrap_or(DEFAULT_MAX_CONTEXT_BYTES),
            shell_timeout_seconds: merged
                .shell_timeout_seconds
                .unwrap_or(DEFAULT_SHELL_TIMEOUT_SECONDS),
        })
    }
}

pub fn global_config_path() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".xyan")
        .join("config.toml")
}

pub fn workspace_config_path() -> anyhow::Result<PathBuf> {
    Ok(env::current_dir()?.join(".xyan").join("config.toml"))
}

pub fn log_file_path() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".xyan")
        .join("logs")
        .join("xyan.log")
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

fn read_optional_config(path: &Path) -> anyhow::Result<PartialConfig> {
    if !path.exists() {
        return Ok(PartialConfig::default());
    }

    let content = fs::read_to_string(path)?;
    Ok(toml::from_str(&content)?)
}

fn merge_partial(base: PartialConfig, override_config: PartialConfig) -> PartialConfig {
    PartialConfig {
        model: override_config.model.or(base.model),
        llama_base_url: override_config.llama_base_url.or(base.llama_base_url),
        workspace_root: override_config.workspace_root.or(base.workspace_root),
        approval_mode: override_config.approval_mode.or(base.approval_mode),
        max_context_bytes: override_config.max_context_bytes.or(base.max_context_bytes),
        shell_timeout_seconds: override_config
            .shell_timeout_seconds
            .or(base.shell_timeout_seconds),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let cfg = Config {
            model: DEFAULT_MODEL.to_string(),
            llama_base_url: DEFAULT_LLAMA_BASE_URL.to_string(),
            workspace_root: None,
            approval_mode: ApprovalMode::Prompt,
            max_context_bytes: DEFAULT_MAX_CONTEXT_BYTES,
            shell_timeout_seconds: DEFAULT_SHELL_TIMEOUT_SECONDS,
        };

        assert_eq!(cfg.model, "qwen2.5-coder:7b");
        assert_eq!(cfg.approval_mode, ApprovalMode::Prompt);
    }
}
