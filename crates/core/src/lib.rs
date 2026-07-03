//! Core agent abstractions and execution flow, including chat protocol types,
//! session state, the model provider trait, and prompt execution.

use std::future::future;
use std::pin::Pin;

use futures_core::Stream;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Boxes the asynchronous stream of model events returned by a provider.
// type alias: a heap-allocated stream of `ModelEvent`s that is safe to move across threads
pub type ChatStream = Pin<Box<dyn Stream<Item = ModelEvent> + Send>>;

/// Defines the async chat streaming contract implemented by model backends.
///
/// A provider receives the full chat request and returns a stream of model
/// events, typically a sequence of text deltas followed by completion.
pub trait ModelProvider: Send + Sync {
    /// Starts a streaming chat request for the supplied conversation state.
    // the return type is a heap-allocated stream of model events that is safe to move
    //   across threads. It cannot live longer than self.
    fn stream_chat<'a>(
        &'a self,
        request: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<ChatStream>> + Send + 'a>>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Represents one chat completion request sent to a model provider.
pub struct ChatRequest {
    /// Selects the concrete model to run for this request.
    pub model: String,
    /// Contains the ordered conversation history visible to the model.
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Represents a single message in the chat transcript.
pub struct ChatMessage {
    /// Identifies who produced the message.
    pub role: ChatRole,
    /// Stores the plain-text message body.
    pub content: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
/// Enumerates the supported chat roles used in prompts and transcripts.
pub enum ChatRole {
    /// Provides system-level instructions that shape model behavior.
    System,
    /// Represents end-user input.
    User,
    /// Represents model-generated assistant output.
    Assistant,
    /// Reserves a role for future tool-generated messages.
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Describes incremental output events emitted by a streaming model response.
pub enum ModelEvent {
    /// Appends a fragment of assistant text to the in-progress response.
    AssistantTextDelta(String),
    /// Signals that the assistant response has finished successfully.
    AssistantComplete,
    /// Reports a terminal error while generating the response.
    Error(String),
}

#[derive(Debug, Clone)]
/// Stores the current in-memory session state for one agent conversation.
pub struct AgentSession {
    /// Uniquely identifies the session instance.
    pub id: Uuid,
    /// Holds all messages accumulated so far, including the system prompt.
    pub messages: Vec<ChatMessage>,
}

impl Default for AgentSession {
    /// Creates a fresh session with a new ID and the default system prompt
    /// inserted as the first message.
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

/// Coordinates prompt execution, session state, and model streaming.
pub struct Agent<P> {
    /// Provides the backend-specific streaming chat implementation.
    provider: P,
    /// Stores the configured model identifier used for each request.
    model: String,
    /// Holds the in-memory conversation transcript for the current session.
    session: AgentSession,
}

impl<P> Agent<P>
where
    P: ModelProvider,
{
    /// Creates a new agent backed by the given model provider and model name.
    ///
    /// The agent starts with an empty session history except for the default
    /// system prompt inserted by [`AgentSession::default`].
    pub fn new(provider: P, model: impl Into<String>) -> Self {
        Self {
            provider,
            model: model.into(),
            session: AgentSession::default(),
        }
    }

    /// Executes a single user prompt and returns the assistant's full reply.
    ///
    /// The prompt is appended to the session history, streamed through the
    /// provider, and the final assistant message is stored back into the
    /// session once generation completes.
    pub async fn exec(&mut self, prompt: impl Into<String>) -> anyhow::Result<String> {
        // Record the user's prompt so the provider sees the latest conversation state.
        self.session.messages.push(ChatMessage {
            role: ChatRole::User,
            content: prompt.into(),
        });

        // Build a request snapshot from the current model selection and message history.
        let request = ChatRequest {
            model: self.model.clone(),
            messages: self.session.messages.clone(),
        };

        // Ask the provider to start streaming model events for this turn.
        let mut stream = self.provider.stream_chat(request).await?;
        // Accumulate text deltas into the final assistant reply.
        let mut output = String::new();

        // Read streamed events until the provider signals completion or an error occurs.
        while let Some(event) = stream.next().await {
            match event {
                ModelEvent::AssistantTextDelta(delta) => output.push_str(&delta),
                ModelEvent::AssistantComplete => break,
                ModelEvent::Error(message) => anyhow::bail!(message),
            }
        }

        // Persist the completed assistant message back into the session transcript.
        self.session.messages.push(ChatMessage {
            role: ChatRole::Assistant,
            content: output.clone(),
        });

        Ok(output)
    }
}

/// Returns the default system prompt inserted into every new agent session.
///
/// This prompt establishes the assistant's baseline behavior before any user
/// messages are added to the conversation history.
pub fn system_prompt() -> String {
    "You are a local AI assistant. Be concise, inspect before editing, and ask for approval before mutating files or running shell commands.".to_string()
}
