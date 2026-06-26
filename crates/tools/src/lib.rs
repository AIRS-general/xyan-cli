//! Tool safety types and workspace-scoped helpers for file reads, directory
//! listing, shell execution, approvals, and output truncation.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::time;

pub const DEFAULT_OUTPUT_LIMIT: usize = 24_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolSafety {
    ReadOnly,
    WorkspaceWrite,
    ShellCommand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalDecision {
    Approved,
    Denied,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub tool_name: String,
    pub exact_action: String,
    pub target_files: Vec<PathBuf>,
    pub working_directory: PathBuf,
    pub risk_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub success: bool,
    pub output: String,
}

pub trait Tool {
    type Input;

    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn safety(&self) -> ToolSafety;
}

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

pub fn shell_approval_request(workspace_root: &Path, command: &str) -> ApprovalRequest {
    ApprovalRequest {
        tool_name: "shell_command".to_string(),
        exact_action: command.to_string(),
        target_files: Vec::new(),
        working_directory: workspace_root.to_path_buf(),
        risk_label: "runs arbitrary shell command".to_string(),
    }
}

pub fn denied_result() -> ToolResult {
    ToolResult {
        success: false,
        output: "user denied approval".to_string(),
    }
}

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
