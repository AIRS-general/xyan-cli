//! SQLite-backed persistence for sessions, messages, approvals, and other
//! agent runtime records, including schema initialization.

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct StateStore {
    pool: SqlitePool,
}

impl StateStore {
    pub async fn open(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let pool = SqlitePool::connect_with(options).await?;
        let store = Self { pool };
        store.migrate().await?;
        Ok(store)
    }

    pub async fn migrate(&self) -> anyhow::Result<()> {
        for statement in MIGRATIONS {
            sqlx::query(statement).execute(&self.pool).await?;
        }
        Ok(())
    }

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
pub struct SessionSummary {
    pub id: Uuid,
    pub workspace_root: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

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
