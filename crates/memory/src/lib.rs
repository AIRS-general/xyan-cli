//! Memory data models and simple search helpers for storing reusable agent
//! facts, preferences, and summaries.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Defines how broadly a memory entry should apply.
pub enum MemoryScope {
    /// Applies across all workspaces and sessions.
    Global,
    /// Applies to the current workspace regardless of session.
    Workspace,
    /// Applies only to the current conversation session.
    Session,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Categorizes the semantic purpose of a memory entry.
pub enum MemoryKind {
    /// Stores a user preference or stylistic choice.
    Preference,
    /// Stores a project-specific fact or invariant.
    ProjectFact,
    /// Stores a condensed summary of previous activity.
    Summary,
    /// Stores an instruction that should influence future behavior.
    Instruction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// Tracks where a memory entry came from.
pub struct MemorySource {
    /// Links the memory to a session when it originated from one.
    pub session_id: Option<Uuid>,
    /// Links the memory to a workspace when applicable.
    pub workspace_root: Option<PathBuf>,
    /// Stores a free-form note about the memory source.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// Represents one persisted fact, summary, or preference for later recall.
pub struct MemoryEntry {
    /// Uniquely identifies the entry.
    pub id: Uuid,
    /// Determines the visibility scope of the entry.
    pub scope: MemoryScope,
    /// Describes the kind of information stored in the entry.
    pub kind: MemoryKind,
    /// Stores the actual memory text.
    pub content: String,
    /// Records where the entry originated.
    pub source: MemorySource,
    /// Records when the entry was first created.
    pub created_at: DateTime<Utc>,
    /// Records the last update time for the entry.
    pub updated_at: DateTime<Utc>,
}

impl MemoryEntry {
    /// Creates a new memory entry with fresh timestamps and a generated ID.
    pub fn new(
        scope: MemoryScope,
        kind: MemoryKind,
        content: impl Into<String>,
        source: MemorySource,
    ) -> Self {
        let now = Utc::now();

        Self {
            id: Uuid::new_v4(),
            scope,
            kind,
            content: content.into(),
            source,
            created_at: now,
            updated_at: now,
        }
    }
}

#[derive(Debug, Default)]
/// Provides simple in-memory search over memory entries.
pub struct MemoryStore;

impl MemoryStore {
    /// Creates an empty memory store helper.
    pub fn new() -> Self {
        Self
    }

    /// Returns entries whose content contains the query text, case-insensitively.
    ///
    /// An empty or whitespace-only query returns all entries unchanged.
    pub fn search<'a>(&self, entries: &'a [MemoryEntry], query: &str) -> Vec<&'a MemoryEntry> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return entries.iter().collect();
        }

        entries
            .iter()
            .filter(|entry| entry.content.to_lowercase().contains(&query))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_memory_content() {
        let store = MemoryStore::new();
        let entries = vec![MemoryEntry::new(
            MemoryScope::Global,
            MemoryKind::Preference,
            "Prefer small diffs",
            MemorySource {
                session_id: None,
                workspace_root: None,
                note: None,
            },
        )];

        assert_eq!(store.search(&entries, "small").len(), 1);
        assert!(store.search(&entries, "missing").is_empty());
    }
}
