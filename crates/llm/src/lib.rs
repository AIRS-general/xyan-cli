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
    /// Reused HTTP client for outbound requests to the local llama.cpp server.
    /// `reqwest::Client` is cheap to clone and internally manages connection pooling.
    client: Client,
    /// Base server URL such as `http://localhost:8080`.
    /// We normalize away a trailing slash in `new()` so endpoint formatting stays consistent.
    base_url: String,
}

impl LlamaCppProvider {
    /// Creates a provider pointed at the given llama.cpp server base URL.
    pub fn new(base_url: impl Into<String>) -> Self {
        // impl Into<String> to allow passing a string literal or a string. it will be
        //   converted to a string.

        Self {
            client: Client::new(),
            // `trim_end_matches('/')` prevents accidental `//v1/chat/completions`
            // when we later append the API path.
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

impl ModelProvider for LlamaCppProvider {
    /// Starts a streaming llama.cpp chat request and adapts the response into
    /// the workspace's generic `ModelEvent` stream.
    fn stream_chat<'a>(
        &'a self,
        request: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<ChatStream>> + Send + 'a>> {
        Box::pin(async move {
            // Convert the workspace's generic chat request into the JSON shape
            // expected by llama.cpp's OpenAI-compatible endpoint.
            let llama_request = LlamaCppChatRequest::from(request);
            let response = self
                .client
                .post(format!("{}/v1/chat/completions", self.base_url))
                // We explicitly ask for server-sent events because the provider
                // translates token deltas into `ModelEvent`s as they arrive.
                .header("Accept", "text/event-stream")
                .json(&llama_request)
                .send()
                .await?
                .error_for_status()?;

            // `bytes_stream()` exposes the response body as arbitrary byte chunks.
            // Chunks do not necessarily align with SSE line boundaries, so we keep
            // a manual buffer and split on newline characters ourselves.

            // turns the HTTP response into a stream of raw bytes.
            let mut bytes = response.bytes_stream(); 
            // start to create an asynchronous stream, the block after it defines how
            //  values will be produced overtime
            let stream = async_stream::stream! {

                // create an empty mutable byte buffer
                let mut buffer = Vec::<u8>::new();

                // keep reading the next item form the stream and bind each item to chunk
                while let Some(chunk) = bytes.next().await {
                    match chunk {
                        Ok(chunk) => {
                            // Append each network chunk to the rolling buffer until
                            // at least one full line becomes available.
                            buffer.extend_from_slice(&chunk);

                            // do we have a full line ending in `\n`, if
                            //  if yes, process that line, if not, wait for more bytes.

                            // keep searching the buffer for a newline byte, if found,
                            //   store its index in newline
                            while let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') {
                                // Drain one complete line, including the trailing newline.
                                // Anything after that newline stays in the buffer until a
                                // future iteration completes the next line.
                                let line: Vec<u8> = buffer.drain(..=newline).collect();
                                // `from_utf8_lossy` keeps the stream resilient if the server
                                // sends incomplete or malformed UTF-8 in a chunk boundary.
                                let line = String::from_utf8_lossy(&line);
                                // `trim_end()` removes the newline and possible `\r` from
                                // CRLF-terminated SSE messages.
                                let line = line.trim_end();

                                // SSE frames commonly include blank separator lines between
                                // events. Those lines carry no payload, so we ignore them.
                                if line.is_empty() {
                                    continue;
                                }

                                match parse_sse_payload(line) {
                                    Ok(Some(SseEvent::TextDelta(content))) => {
                                        // Forward each text fragment immediately so the rest
                                        // of the agent stack can render incremental output.
                                        yield ModelEvent::AssistantTextDelta(content);
                                    }
                                    Ok(Some(SseEvent::Done)) => {
                                        // A finish signal means the assistant has completed
                                        // this response, so we terminate the stream early.
                                        yield ModelEvent::AssistantComplete;
                                        return;
                                    }
                                    // Non-`data:` SSE lines are not relevant to our parser.
                                    Ok(None) => {}
                                    // Parse failures become model error events rather than
                                    // panicking, which keeps the UI informed about the issue.
                                    Err(error) => yield ModelEvent::Error(error.to_string()),
                                }
                            }
                        }
                        Err(error) => {
                            // Network-level streaming errors are surfaced as a model event
                            // and then stop the stream because further reads are impossible.
                            yield ModelEvent::Error(error.to_string());
                            return;
                        }
                    }
                }

                // If the server ended without a trailing newline, there may still be one
                // final buffered line that never entered the inner `while` loop above.
                if !buffer.is_empty() {
                    let line = String::from_utf8_lossy(&buffer);
                    let line = line.trim();
                    if let Ok(Some(SseEvent::TextDelta(content))) = parse_sse_payload(line) {
                        yield ModelEvent::AssistantTextDelta(content);
                    }
                }

                // Reaching the natural end of the HTTP body also means generation ended.
                yield ModelEvent::AssistantComplete;
            };

            // `ChatStream` is the boxed stream type expected by `xyan-core`.
            Ok(Box::pin(stream) as ChatStream)
        })
    }
}

#[derive(Debug, Serialize)]
/// JSON request body sent to llama.cpp's OpenAI-compatible chat endpoint.
struct LlamaCppChatRequest {
    /// Model name forwarded to llama.cpp, for example `qwen2.5-coder:7b`.
    model: String,
    /// Conversation history converted into the remote API's message format.
    messages: Vec<LlamaCppMessage>,
    /// This provider always requests streaming so it can emit incremental deltas.
    stream: bool,
}

impl From<ChatRequest> for LlamaCppChatRequest {
    /// Converts the core chat request into llama.cpp's wire format and enables
    /// streaming mode.
    fn from(value: ChatRequest) -> Self {
        Self {
            model: value.model,
            messages: value
                .messages
                .into_iter()
                // Convert each internal message into llama.cpp's wire format.
                .map(LlamaCppMessage::from)
                .collect(),
            stream: true,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
/// One chat message encoded in the shape expected by llama.cpp's API.
struct LlamaCppMessage {
    /// OpenAI-compatible textual role label expected by llama.cpp.
    role: String,
    /// Plain text message body sent to or received from the API.
    content: String,
}

impl From<ChatMessage> for LlamaCppMessage {
    /// Converts an internal chat message into the lowercase string-based wire
    /// representation used by the remote API.
    fn from(value: ChatMessage) -> Self {
        // `xyan-core` uses a Rust enum for roles, but the HTTP API expects
        // lowercase strings in the JSON request body.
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
/// Minimal subset of a streamed chat completion chunk needed by this provider.
struct ChatCompletionChunk {
    /// llama.cpp streams a list of choices, mirroring the OpenAI schema.
    /// We only need enough of the response shape to extract text deltas and finish signals.
    #[serde(default)]
    choices: Vec<ChatCompletionChoice>,
}

#[derive(Debug, Deserialize)]
/// One choice entry inside a streamed chat completion chunk.
struct ChatCompletionChoice {
    /// Partial assistant content for this streamed chunk.
    #[serde(default)]
    delta: ChatCompletionDelta,
    /// Present when the model has finished generating this choice.
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
/// Partial assistant delta payload extracted from one streamed choice.
struct ChatCompletionDelta {
    /// New assistant text fragment, if this chunk contains one.
    content: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
/// Parsed interpretation of one relevant SSE payload line.
enum SseEvent {
    /// A normal streamed piece of assistant output. Server-Sent Event.
    TextDelta(String),
    /// Terminal event indicating generation is complete.
    Done,
}

/// Parses one newline-delimited SSE line from llama.cpp into a higher-level
/// streaming event.
///
/// Lines without a `data:` prefix are ignored. Payload-bearing lines are
/// interpreted either as the special `[DONE]` sentinel or as a partial JSON
/// chat-completion chunk containing assistant text or a finish signal.
fn parse_sse_payload(line: &str) -> anyhow::Result<Option<SseEvent>> {
    // SSE messages use a `data:` prefix for payload-bearing lines. Other line
    // types such as `event:` are ignored because this provider does not use them.
    let Some(payload) = line.strip_prefix("data:") else {
        return Ok(None);
    };

    let payload = payload.trim();
    // Empty `data:` lines are valid in SSE but do not contain a usable payload.
    if payload.is_empty() {
        return Ok(None);
    }

    // OpenAI-compatible streaming APIs often end with a literal `[DONE]` sentinel
    // instead of a final JSON object.
    if payload == "[DONE]" {
        return Ok(Some(SseEvent::Done));
    }

    // For ordinary chunks, deserialize only the subset of JSON fields we care about.
    let chunk: ChatCompletionChunk = serde_json::from_str(payload)?;
    for choice in chunk.choices {
        // Emit the first non-empty content fragment we find in the chunk.
        if let Some(content) = choice.delta.content.filter(|content| !content.is_empty()) {
            return Ok(Some(SseEvent::TextDelta(content)));
        }

        // Some responses indicate completion via `finish_reason` rather than `[DONE]`.
        if choice.finish_reason.is_some() {
            return Ok(Some(SseEvent::Done));
        }
    }

    // A parsed chunk may still carry no visible text and no finish marker.
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::{SseEvent, parse_sse_payload};

    #[test]
    fn parses_text_delta_from_sse_line() {
        // Typical streaming payload containing one assistant token fragment.
        let line = r#"data: {"choices":[{"delta":{"content":"hello"},"finish_reason":null}]}"#;

        let event = parse_sse_payload(line).expect("line should parse");

        assert_eq!(event, Some(SseEvent::TextDelta("hello".to_string())));
    }

    #[test]
    fn parses_done_from_finish_reason() {
        // Some providers signal the end of generation with `finish_reason`.
        let line = r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#;

        let event = parse_sse_payload(line).expect("line should parse");

        assert_eq!(event, Some(SseEvent::Done));
    }

    #[test]
    fn parses_done_sentinel() {
        // OpenAI-style SSE streams often end with the special `[DONE]` sentinel.
        let event = parse_sse_payload("data: [DONE]").expect("sentinel should parse");

        assert_eq!(event, Some(SseEvent::Done));
    }
}
