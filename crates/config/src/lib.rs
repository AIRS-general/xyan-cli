//! Configuration loading, defaults, and path helpers for global/workspace
//! settings, environment overrides, and log file locations.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Default model identifier used when no override or config value is present.
pub const DEFAULT_MODEL: &str = "qwen2.5-coder:7b";
/// Default llama.cpp-compatible server endpoint used by the provider layer.
pub const DEFAULT_LLAMA_BASE_URL: &str = "http://localhost:8080";
/// Default upper bound for how much context is collected for a prompt.
pub const DEFAULT_MAX_CONTEXT_BYTES: usize = 120_000;
/// Default shell timeout, in seconds, for tool execution.
pub const DEFAULT_SHELL_TIMEOUT_SECONDS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Controls when tool execution requires an explicit user decision.
pub enum ApprovalMode {
    /// Prompts the user before allowing any mutating action to proceed.
    Prompt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// Stores the fully resolved runtime configuration for the agent.
pub struct Config {
    /// Selects the model identifier passed to the active provider.
    pub model: String,
    /// Points at the base URL of the local llama.cpp-compatible server.
    pub llama_base_url: String,
    /// Optionally overrides the workspace root used by tools and state.
    pub workspace_root: Option<PathBuf>,
    /// Defines how approval gates are enforced for mutating actions.
    pub approval_mode: ApprovalMode,
    /// Caps how much workspace context is sent to the model at once.
    pub max_context_bytes: usize,
    /// Limits shell command execution time before the process is aborted.
    pub shell_timeout_seconds: u64,
}

#[derive(Debug, Clone, Default)]
/// Holds one-shot CLI overrides applied before falling back to config files.
pub struct ConfigOverrides {
    /// Overrides the configured model for the current invocation only.
    pub model: Option<String>,
    /// Overrides the workspace root for the current invocation only.
    pub workspace_root: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Deserialize)]
/// Represents a partially specified config file before defaults are applied.
///
/// Each field is optional so global and workspace TOML files can be parsed
/// independently and then merged according to the crate's precedence rules.
struct PartialConfig {
    model: Option<String>,
    llama_base_url: Option<String>,
    workspace_root: Option<PathBuf>,
    approval_mode: Option<ApprovalMode>,
    max_context_bytes: Option<usize>,
    shell_timeout_seconds: Option<u64>,
}

impl Config {
    /// Loads configuration using the project's documented precedence rules.
    ///
    /// Precedence order:
    /// 1. CLI overrides
    /// 2. Workspace config
    /// 3. Global config
    /// 4. `XYAN_MODEL`
    /// 5. Built-in defaults
    pub fn load(overrides: ConfigOverrides) -> anyhow::Result<Self> {
        // Load global config
        let home_config = read_optional_config(&global_config_path())?;
        // Load workspace config
        let workspace_config = read_optional_config(&workspace_config_path()?)?;

        // Merge global and workspace config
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

/// Returns the path of the user's global Xyan config file.
pub fn global_config_path() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".xyan")
        .join("config.toml")
}

/// Returns the path of the workspace-local Xyan config file.
pub fn workspace_config_path() -> anyhow::Result<PathBuf> {
    Ok(env::current_dir()?.join(".xyan").join("config.toml"))
}

/// Returns the path of the default log file used by the CLI.
pub fn log_file_path() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".xyan")
        .join("logs")
        .join("xyan.log")
}

/// Returns the current user's home directory from the `HOME` environment
/// variable when available.
///
/// This helper preserves non-UTF-8 paths by reading the value as an OS-native
/// string before converting it into a [`PathBuf`].
fn home_dir() -> Option<PathBuf> {
    // Read the user's HOME environment variable if it is available.
    // `var_os` returns an OS-native string so non-UTF-8 paths are preserved.
    // .map(PathBuf::from) converts `Option<OsString>` into `Option<PathBuf>`
    env::var_os("HOME").map(PathBuf::from)
}

/// Reads a TOML config file if it exists, otherwise returns an empty
/// [`PartialConfig`].
///
/// Missing files are treated as "no overrides" rather than errors so callers
/// can apply the normal precedence chain across optional config locations.
fn read_optional_config(path: &Path) -> anyhow::Result<PartialConfig> {
    if !path.exists() {
        return Ok(PartialConfig::default());
    }

    let content = fs::read_to_string(path)?;
    Ok(toml::from_str(&content)?)
}

/// Merges two partial configurations, giving precedence to `override_config`.
///
/// For each field, a value from `override_config` wins when present; otherwise
/// the corresponding value from `base` is preserved.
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
