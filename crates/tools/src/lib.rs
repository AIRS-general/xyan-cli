//! Tool safety types and workspace-scoped helpers for file reads, directory
//! listing, shell execution, approvals, and output truncation.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::time;

/// Default maximum number of bytes returned from tool output capture.
pub const DEFAULT_OUTPUT_LIMIT: usize = 24_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
/// Classifies tools by their safety level and approval requirements.
pub enum ToolSafety {
    /// Indicates a read-only action that can run immediately.
    ReadOnly,
    /// Indicates a workspace-confined write that requires approval.
    WorkspaceWrite,
    /// Indicates a shell command execution that requires approval.
    ShellCommand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
/// Captures the user's decision for a pending approval request.
pub enum ApprovalDecision {
    /// Allows the pending action to execute.
    Approved,
    /// Rejects the pending action.
    Denied,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Describes a mutating tool action that must be approved by the user.
pub struct ApprovalRequest {
    /// Names the tool requesting approval.
    pub tool_name: String,
    /// Stores the exact command or write action being proposed.
    pub exact_action: String,
    /// Lists files that may be changed by the tool, when known.
    pub target_files: Vec<PathBuf>,
    /// Records the working directory from which the tool would run.
    pub working_directory: PathBuf,
    /// Summarizes the main risk in user-facing language.
    pub risk_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Represents the normalized result returned by a tool invocation.
pub struct ToolResult {
    /// Indicates whether the tool completed successfully.
    pub success: bool,
    /// Stores the captured textual output from the tool.
    pub output: String,
}

/// Provides shared metadata implemented by concrete tool types.
pub trait Tool {
    /// Declares the input payload type accepted by the tool.
    type Input;

    /// Returns the stable tool name used in logs and approvals.
    fn name(&self) -> &'static str;
    /// Returns a short human-readable description of the tool.
    fn description(&self) -> &'static str;
    /// Returns the tool's safety classification.
    fn safety(&self) -> ToolSafety;
}

/// Verifies that a path stays within the active workspace root.
///
/// Relative paths are resolved against `workspace_root`. Absolute paths are
/// accepted only when their parent directory remains inside the canonicalized
/// workspace root.
pub fn ensure_within_workspace(workspace_root: &Path, path: &Path) -> anyhow::Result<PathBuf> {
    let root = workspace_root.canonicalize()?;
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        workspace_root.join(path)
    };

    let parent = candidate
        .parent()
        .unwrap_or(workspace_root)
        .canonicalize()
        .unwrap_or(root.clone());

    if !parent.starts_with(&root) {
        anyhow::bail!("path escapes workspace root: {}", candidate.display());
    }

    Ok(candidate)
}

/// Reads a UTF-8 text file from the workspace and truncates the output.
pub async fn read_file(
    workspace_root: &Path,
    path: &Path,
    limit: usize,
) -> anyhow::Result<ToolResult> {
    let path = ensure_within_workspace(workspace_root, path)?;
    let content = tokio::fs::read_to_string(&path).await?;
    Ok(ToolResult {
        success: true,
        output: truncate(&content, limit),
    })
}

/// Lists the direct contents of a workspace directory.
pub async fn list_directory(workspace_root: &Path, path: &Path) -> anyhow::Result<ToolResult> {
    let path = ensure_within_workspace(workspace_root, path)?;
    let mut entries = tokio::fs::read_dir(&path).await?;
    let mut output = String::new();

    while let Some(entry) = entries.next_entry().await? {
        output.push_str(&entry.file_name().to_string_lossy());
        if entry.file_type().await?.is_dir() {
            output.push('/');
        }
        output.push('\n');
    }

    Ok(ToolResult {
        success: true,
        output,
    })
}

/// Runs a shell command in the workspace and captures combined output.
pub async fn shell_command(
    workspace_root: &Path,
    command: &str,
    timeout_seconds: u64,
    output_limit: usize,
) -> anyhow::Result<ToolResult> {
    let child = Command::new("/bin/zsh")
        .arg("-lc")
        .arg(command)
        .current_dir(workspace_root)
        .kill_on_drop(true)
        .output();

    let output = time::timeout(Duration::from_secs(timeout_seconds), child).await??;
    let mut combined = String::new();
    combined.push_str(&String::from_utf8_lossy(&output.stdout));
    combined.push_str(&String::from_utf8_lossy(&output.stderr));

    Ok(ToolResult {
        success: output.status.success(),
        output: truncate(&combined, output_limit),
    })
}

/// Builds an approval request for a shell command that has not run yet.
pub fn shell_approval_request(workspace_root: &Path, command: &str) -> ApprovalRequest {
    ApprovalRequest {
        tool_name: "shell_command".to_string(),
        exact_action: command.to_string(),
        target_files: Vec::new(),
        working_directory: workspace_root.to_path_buf(),
        risk_label: "runs arbitrary shell command".to_string(),
    }
}

/// Returns the standard result used when the user rejects an action.
pub fn denied_result() -> ToolResult {
    ToolResult {
        success: false,
        output: "user denied approval".to_string(),
    }
}

/// Truncates a string to the provided byte limit and appends a marker.
pub fn truncate(value: &str, limit: usize) -> String {
    if value.len() <= limit {
        return value.to_string();
    }

    let mut output = value[..limit].to_string();
    output.push_str("\n[truncated]");
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_with_marker() {
        assert_eq!(truncate("abcdef", 3), "abc\n[truncated]");
    }
}
