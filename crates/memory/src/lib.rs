//! Memory data models and simple search helpers for storing reusable agent
//! facts, preferences, and summaries.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryScope {
    Global,
    Workspace,
    Session,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    Preference,
    ProjectFact,
    Summary,
    Instruction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySource {
    pub session_id: Option<Uuid>,
    pub workspace_root: Option<PathBuf>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: Uuid,
    pub scope: MemoryScope,
    pub kind: MemoryKind,
    pub content: String,
    pub source: MemorySource,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl MemoryEntry {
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
pub struct MemoryStore;

impl MemoryStore {
    pub fn new() -> Self {
        Self
    }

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
