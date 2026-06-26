//! Core agent abstractions and execution flow, including chat protocol types,
//! session state, the model provider trait, and prompt execution.

use std::future::Future;
use std::pin::Pin;

use futures_core::Stream;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type ChatStream = Pin<Box<dyn Stream<Item = ModelEvent> + Send>>;

pub trait ModelProvider: Send + Sync {
    fn stream_chat<'a>(
        &'a self,
        request: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<ChatStream>> + Send + 'a>>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelEvent {
    AssistantTextDelta(String),
    AssistantComplete,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct AgentSession {
    pub id: Uuid,
    pub messages: Vec<ChatMessage>,
}

impl Default for AgentSession {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            messages: vec![ChatMessage {
                role: ChatRole::System,
                content: system_prompt(),
            }],
        }
    }
}

pub struct Agent<P> {
    provider: P,
    model: String,
    session: AgentSession,
}

impl<P> Agent<P>
where
    P: ModelProvider,
{
    pub fn new(provider: P, model: impl Into<String>) -> Self {
        Self {
            provider,
            model: model.into(),
            session: AgentSession::default(),
        }
    }

    pub async fn exec(&mut self, prompt: impl Into<String>) -> anyhow::Result<String> {
        self.session.messages.push(ChatMessage {
            role: ChatRole::User,
            content: prompt.into(),
        });

        let request = ChatRequest {
            model: self.model.clone(),
            messages: self.session.messages.clone(),
        };

        let mut stream = self.provider.stream_chat(request).await?;
        let mut output = String::new();

        while let Some(event) = stream.next().await {
            match event {
                ModelEvent::AssistantTextDelta(delta) => output.push_str(&delta),
                ModelEvent::AssistantComplete => break,
                ModelEvent::Error(message) => anyhow::bail!(message),
            }
        }

        self.session.messages.push(ChatMessage {
            role: ChatRole::Assistant,
            content: output.clone(),
        });

        Ok(output)
    }
}

pub fn system_prompt() -> String {
    "You are a local coding agent. Be concise, inspect before editing, and ask for approval before mutating files or running shell commands.".to_string()
}
