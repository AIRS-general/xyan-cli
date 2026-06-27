//! llama.cpp-backed model provider that converts streaming chat completions
//! into the core agent event stream.

use std::pin::Pin;

use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use xyan_core::{ChatMessage, ChatRequest, ChatRole, ChatStream, ModelEvent, ModelProvider};

#[derive(Debug, Clone)]
/// Implements the `ModelProvider` trait against a llama.cpp-compatible API.
pub struct LlamaCppProvider {
    client: Client,
    base_url: String,
}

impl LlamaCppProvider {
    /// Creates a provider pointed at the given llama.cpp server base URL.
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

impl ModelProvider for LlamaCppProvider {
    fn stream_chat<'a>(
        &'a self,
        request: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<ChatStream>> + Send + 'a>> {
        Box::pin(async move {
            let llama_request = LlamaCppChatRequest::from(request);
            let response = self
                .client
                .post(format!("{}/v1/chat/completions", self.base_url))
                .header("Accept", "text/event-stream")
                .json(&llama_request)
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
                                let line = line.trim_end();

                                if line.is_empty() {
                                    continue;
                                }

                                match parse_sse_payload(line) {
                                    Ok(Some(SseEvent::TextDelta(content))) => {
                                        yield ModelEvent::AssistantTextDelta(content);
                                    }
                                    Ok(Some(SseEvent::Done)) => {
                                        yield ModelEvent::AssistantComplete;
                                        return;
                                    }
                                    Ok(None) => {}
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
                    if let Ok(Some(SseEvent::TextDelta(content))) = parse_sse_payload(line) {
                        yield ModelEvent::AssistantTextDelta(content);
                    }
                }

                yield ModelEvent::AssistantComplete;
            };

            Ok(Box::pin(stream) as ChatStream)
        })
    }
}

#[derive(Debug, Serialize)]
struct LlamaCppChatRequest {
    model: String,
    messages: Vec<LlamaCppMessage>,
    stream: bool,
}

impl From<ChatRequest> for LlamaCppChatRequest {
    fn from(value: ChatRequest) -> Self {
        Self {
            model: value.model,
            messages: value
                .messages
                .into_iter()
                .map(LlamaCppMessage::from)
                .collect(),
            stream: true,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct LlamaCppMessage {
    role: String,
    content: String,
}

impl From<ChatMessage> for LlamaCppMessage {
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
struct ChatCompletionChunk {
    #[serde(default)]
    choices: Vec<ChatCompletionChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionChoice {
    #[serde(default)]
    delta: ChatCompletionDelta,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ChatCompletionDelta {
    content: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum SseEvent {
    TextDelta(String),
    Done,
}

fn parse_sse_payload(line: &str) -> anyhow::Result<Option<SseEvent>> {
    let Some(payload) = line.strip_prefix("data:") else {
        return Ok(None);
    };

    let payload = payload.trim();
    if payload.is_empty() {
        return Ok(None);
    }

    if payload == "[DONE]" {
        return Ok(Some(SseEvent::Done));
    }

    let chunk: ChatCompletionChunk = serde_json::from_str(payload)?;
    for choice in chunk.choices {
        if let Some(content) = choice.delta.content.filter(|content| !content.is_empty()) {
            return Ok(Some(SseEvent::TextDelta(content)));
        }

        if choice.finish_reason.is_some() {
            return Ok(Some(SseEvent::Done));
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::{SseEvent, parse_sse_payload};

    #[test]
    fn parses_text_delta_from_sse_line() {
        let line = r#"data: {"choices":[{"delta":{"content":"hello"},"finish_reason":null}]}"#;

        let event = parse_sse_payload(line).expect("line should parse");

        assert_eq!(event, Some(SseEvent::TextDelta("hello".to_string())));
    }

    #[test]
    fn parses_done_from_finish_reason() {
        let line = r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#;

        let event = parse_sse_payload(line).expect("line should parse");

        assert_eq!(event, Some(SseEvent::Done));
    }

    #[test]
    fn parses_done_sentinel() {
        let event = parse_sse_payload("data: [DONE]").expect("sentinel should parse");

        assert_eq!(event, Some(SseEvent::Done));
    }
}
