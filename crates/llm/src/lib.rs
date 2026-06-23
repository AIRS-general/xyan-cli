use std::pin::Pin;

use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use xyan_core::{ChatMessage, ChatRequest, ChatRole, ChatStream, ModelEvent, ModelProvider};

#[derive(Debug, Clone)]
pub struct OllamaProvider {
    client: Client,
    base_url: String,
}

impl OllamaProvider {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

impl ModelProvider for OllamaProvider {
    fn stream_chat<'a>(
        &'a self,
        request: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<ChatStream>> + Send + 'a>> {
        Box::pin(async move {
            let ollama_request = OllamaChatRequest::from(request);
            let response = self
                .client
                .post(format!("{}/api/chat", self.base_url))
                .json(&ollama_request)
                .send()
                .await?
                .error_for_status()?;

            let mut bytes = response.bytes_stream();
            let stream = async_stream::stream! {
                let mut buffer = Vec::<u8>::new();

                while let Some(chunk) = bytes.next().await {
                    match chunk {
                        Ok(chunk) => {
                            buffer.extend_from_slice(&chunk);

                            while let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') {
                                let line: Vec<u8> = buffer.drain(..=newline).collect();
                                let line = String::from_utf8_lossy(&line);
                                let line = line.trim();

                                if line.is_empty() {
                                    continue;
                                }

                                match serde_json::from_str::<OllamaChatResponse>(line) {
                                    Ok(event) => {
                                        if let Some(message) = event.message {
                                            if !message.content.is_empty() {
                                                yield ModelEvent::AssistantTextDelta(message.content);
                                            }
                                        }

                                        if event.done {
                                            yield ModelEvent::AssistantComplete;
                                            return;
                                        }
                                    }
                                    Err(error) => yield ModelEvent::Error(error.to_string()),
                                }
                            }
                        }
                        Err(error) => {
                            yield ModelEvent::Error(error.to_string());
                            return;
                        }
                    }
                }

                if !buffer.is_empty() {
                    let line = String::from_utf8_lossy(&buffer);
                    let line = line.trim();
                    if let Ok(event) = serde_json::from_str::<OllamaChatResponse>(line) {
                        if let Some(message) = event.message {
                            if !message.content.is_empty() {
                                yield ModelEvent::AssistantTextDelta(message.content);
                            }
                        }
                    }
                }

                yield ModelEvent::AssistantComplete;
            };

            Ok(Box::pin(stream) as ChatStream)
        })
    }
}

#[derive(Debug, Serialize)]
struct OllamaChatRequest {
    model: String,
    messages: Vec<OllamaMessage>,
    stream: bool,
}

impl From<ChatRequest> for OllamaChatRequest {
    fn from(value: ChatRequest) -> Self {
        Self {
            model: value.model,
            messages: value
                .messages
                .into_iter()
                .map(OllamaMessage::from)
                .collect(),
            stream: true,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct OllamaMessage {
    role: String,
    content: String,
}

impl From<ChatMessage> for OllamaMessage {
    fn from(value: ChatMessage) -> Self {
        let role = match value.role {
            ChatRole::System => "system",
            ChatRole::User => "user",
            ChatRole::Assistant => "assistant",
            ChatRole::Tool => "tool",
        };

        Self {
            role: role.to_string(),
            content: value.content,
        }
    }
}

#[derive(Debug, Deserialize)]
struct OllamaChatResponse {
    message: Option<OllamaMessage>,
    #[serde(default)]
    done: bool,
}
