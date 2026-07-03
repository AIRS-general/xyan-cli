//! SQLite-backed persistence for sessions, messages, approvals, and other
//! agent runtime records, including schema initialization.

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions};
use uuid::Uuid;

#[derive(Debug, Clone)]
/// Wraps the SQLite connection pool used for durable agent state.
pub struct StateStore {
    /// Shared async connection pool used by all persistence operations.
    pool: SqlitePool,
}

impl StateStore {
    /// Opens or creates the SQLite database at the given path and runs schema
    /// setup.
    ///
    /// The returned store is ready for use immediately because this function
    /// establishes the connection pool and applies all built-in migrations
    /// before returning.
    pub async fn open(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let pool = SqlitePool::connect_with(options).await?;
        let store = Self { pool };
        store.migrate().await?;
        Ok(store)
    }

    /// Applies the built-in schema statements needed by the current store
    /// version.
    ///
    /// Each SQL statement in [`MIGRATIONS`] is executed in order. The schema
    /// uses `create table if not exists`, so rerunning migration is safe during
    /// normal startup.
    pub async fn migrate(&self) -> anyhow::Result<()> {
        for statement in MIGRATIONS {
            sqlx::query(statement).execute(&self.pool).await?;
        }
        Ok(())
    }

    /// Creates a new session record for the provided workspace root.
    ///
    /// The session ID is generated locally, and both creation and update
    /// timestamps are initialized to the current UTC time.
    pub async fn create_session(&self, workspace_root: &str) -> anyhow::Result<Uuid> {
        let id = Uuid::new_v4();
        sqlx::query(
            "insert into sessions (id, workspace_root, created_at, updated_at) values (?, ?, ?, ?)",
        )
        .bind(id.to_string())
        .bind(workspace_root)
        .bind(Utc::now())
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Persists one chat message for an existing session.
    ///
    /// A fresh message ID and creation timestamp are generated for each insert.
    pub async fn insert_message(
        &self,
        session_id: Uuid,
        role: &str,
        content: &str,
    ) -> anyhow::Result<()> {
        sqlx::query("insert into messages (id, session_id, role, content, created_at) values (?, ?, ?, ?, ?)")
            .bind(Uuid::new_v4().to_string())
            .bind(session_id.to_string())
            .bind(role)
            .bind(content)
            .bind(Utc::now())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Summarizes a stored session for listing and resume workflows.
pub struct SessionSummary {
    /// Identifies the session.
    pub id: Uuid,
    /// Stores the workspace associated with the session.
    pub workspace_root: String,
    /// Records when the session was created.
    pub created_at: DateTime<Utc>,
    /// Records when the session was last updated.
    pub updated_at: DateTime<Utc>,
}

/// Ordered SQL schema statements applied when initializing a store.
///
/// These statements define the baseline tables required for sessions,
/// messages, tool calls, approvals, and related runtime records.
const MIGRATIONS: &[&str] = &[
    "create table if not exists workspaces (
        id text primary key,
        root text not null unique,
        created_at text not null
    )",
    "create table if not exists sessions (
        id text primary key,
        workspace_root text not null,
        title text,
        created_at text not null,
        updated_at text not null
    )",
    "create table if not exists messages (
        id text primary key,
        session_id text not null,
        role text not null,
        content text not null,
        created_at text not null,
        foreign key(session_id) references sessions(id)
    )",
    "create table if not exists tool_calls (
        id text primary key,
        session_id text not null,
        name text not null,
        input_json text not null,
        output text,
        created_at text not null,
        foreign key(session_id) references sessions(id)
    )",
    "create table if not exists approvals (
        id text primary key,
        tool_call_id text,
        decision text not null,
        request_json text not null,
        created_at text not null,
        foreign key(tool_call_id) references tool_calls(id)
    )",
];
