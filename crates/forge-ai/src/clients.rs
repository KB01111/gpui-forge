use crate::provider::{AiConfig, AiError, AiProvider, ChatRequest, ChatResponse, ProviderKind, Role};
use reqwest::blocking::{Client, Response};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::time::Duration;

/// Streaming HTTP implementation that speaks Anthropic Messages, OpenAI Chat
/// Completions (plus OpenAI-compatible endpoints), and Google Gemini.
pub struct HttpProvider {
    kind: ProviderKind,
    base_url: String,
    api_key: Option<String>,
    client: Client,
}

impl HttpProvider {
    pub fn new(config: &AiConfig, api_key: Option<&str>) -> Result<Self, AiError> {
        config.validate()?;
        let key = api_key
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string);
        if config.provider.requires_api_key() && key.is_none() {
            return Err(AiError::MissingApiKey {
                provider: config.provider.label().to_string(),
            });
        }
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(180))
            .user_agent(format!("GPUIForge/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AiError::Network {
                provider: config.provider.label().to_string(),
                message: e.to_string(),
            })?;
        Ok(Self {
            kind: config.provider,
            base_url: config.normalized_base_url()?,
            api_key: key,
            client,
        })
    }

    fn provider_name(&self) -> String {
        self.kind.label().to_string()
    }

    fn network_error(&self, err: reqwest::Error) -> AiError {
        AiError::Network {
            provider: self.provider_name(),
            message: err.to_string(),
        }
    }

    fn response_error(&self, message: impl Into<String>) -> AiError {
        AiError::Response {
            provider: self.provider_name(),
            message: message.into(),
        }
    }

    fn ensure_success(&self, response: Response) -> Result<Response, AiError> {
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status().as_u16();
        let body = response.text().unwrap_or_default();
        Err(AiError::Http {
            provider: self.provider_name(),
            status,
            body: truncate_chars(body.trim(), 1800),
        })
    }

    fn complete_anthropic(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatResponse, AiError> {
        let provider = self.provider_name();
        let key = self.api_key.as_deref().ok_or_else(|| AiError::MissingApiKey {
            provider: provider.clone(),
        })?;
        let url = format!("{}/v1/messages", self.base_url);
        let messages: Vec<Value> = request
            .messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| {
                json!({
                    "role": match m.role {
                        Role::Assistant => "assistant",
                        _ => "user",
                    },
                    "content": m.content,
                })
            })
            .collect();
        let mut body = json!({
            "model": request.model,
            "max_tokens": request.max_tokens,
            "temperature": request.temperature,
            "stream": true,
            "messages": messages,
        });
        if let Some(system) = &request.system {
            body["system"] = json!(system);
        }
        let response = self
            .client
            .post(&url)
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .map_err(|e| self.network_error(e))?;
        let response = self.ensure_success(response)?;

        let mut text = String::new();
        let mut model: Option<String> = None;
        if is_event_stream(&response) {
            stream_sse(response, |payload| {
                let value: Value = serde_json::from_str(payload)
                    .map_err(|e| AiError::Response {
                        provider: provider.clone(),
                        message: format!("invalid SSE JSON: {e}"),
                    })?;
                match value.get("type").and_then(Value::as_str).unwrap_or("") {
                    "message_start" => {
                        if let Some(m) = value.pointer("/message/model").and_then(Value::as_str) {
                            model = Some(m.to_string());
                        }
                    }
                    "content_block_delta" => {
                        if let Some(chunk) = value.pointer("/delta/text").and_then(Value::as_str)
                            && !chunk.is_empty()
                        {
                            text.push_str(chunk);
                            on_delta(chunk);
                        }
                    }
                    "error" => {
                        let message = value
                            .pointer("/error/message")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown streaming error");
                        return Err(AiError::Response {
                            provider: provider.clone(),
                            message: message.to_string(),
                        });
                    }
                    _ => {}
                }
                Ok(true)
            })?;
        } else {
            let raw = response.text().map_err(|e| self.network_error(e))?;
            let value: Value = serde_json::from_str(&raw)
                .map_err(|e| self.response_error(format!("invalid JSON response: {e}")))?;
            if let Some(message) = value.pointer("/error/message").and_then(Value::as_str) {
                return Err(self.response_error(message));
            }
            let full = join_text_blocks(value.get("content"));
            if !full.is_empty() {
                text.push_str(&full);
                on_delta(&full);
            }
            model = value.get("model").and_then(Value::as_str).map(str::to_string);
        }
        Ok(ChatResponse { text, model })
    }

    fn complete_openai(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatResponse, AiError> {
        let provider = self.provider_name();
        let url = format!("{}/chat/completions", self.base_url);
        let mut messages = Vec::new();
        if let Some(system) = &request.system {
            messages.push(json!({ "role": "system", "content": system }));
        }
        for message in &request.messages {
            let role = match message.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            messages.push(json!({ "role": role, "content": message.content }));
        }
        let body = json!({
            "model": request.model,
            "messages": messages,
            "stream": true,
            "temperature": request.temperature,
            "max_tokens": request.max_tokens,
        });
        let mut builder = self.client.post(&url).json(&body);
        if let Some(key) = &self.api_key {
            builder = builder.header("Authorization", format!("Bearer {key}"));
        }
        let response = builder.send().map_err(|e| self.network_error(e))?;
        let response = self.ensure_success(response)?;

        let mut text = String::new();
        let mut model: Option<String> = None;
        if is_event_stream(&response) {
            stream_sse(response, |payload| {
                let value: Value = serde_json::from_str(payload)
                    .map_err(|e| AiError::Response {
                        provider: provider.clone(),
                        message: format!("invalid SSE JSON: {e}"),
                    })?;
                if let Some(error) = value.get("error") {
                    let message = error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("provider stream error");
                    return Err(AiError::Response {
                        provider: provider.clone(),
                        message: message.to_string(),
                    });
                }
                if let Some(m) = value.get("model").and_then(Value::as_str) {
                    model = Some(m.to_string());
                }
                if let Some(chunk) = value
                    .pointer("/choices/0/delta/content")
                    .and_then(Value::as_str)
                    && !chunk.is_empty()
                {
                    text.push_str(chunk);
                    on_delta(chunk);
                }
                Ok(true)
            })?;
        } else {
            let raw = response.text().map_err(|e| self.network_error(e))?;
            let value: Value = serde_json::from_str(&raw)
                .map_err(|e| self.response_error(format!("invalid JSON response: {e}")))?;
            if let Some(message) = value.pointer("/error/message").and_then(Value::as_str) {
                return Err(self.response_error(message));
            }
            if let Some(chunk) = value
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
            {
                text.push_str(chunk);
                on_delta(chunk);
            }
            model = value.get("model").and_then(Value::as_str).map(str::to_string);
        }
        Ok(ChatResponse { text, model })
    }

    fn complete_gemini(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatResponse, AiError> {
        let provider = self.provider_name();
        let key = self.api_key.as_deref().ok_or_else(|| AiError::MissingApiKey {
            provider: provider.clone(),
        })?;
        let model_name = request.model.trim_start_matches("models/");
        let url = format!(
            "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
            self.base_url, model_name
        );
        let contents: Vec<Value> = request
            .messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| {
                json!({
                    "role": match m.role {
                        Role::Assistant => "model",
                        _ => "user",
                    },
                    "parts": [{ "text": m.content }],
                })
            })
            .collect();
        let mut body = json!({
            "contents": contents,
            "generationConfig": {
                "temperature": request.temperature,
                "maxOutputTokens": request.max_tokens,
            },
        });
        if let Some(system) = &request.system {
            body["systemInstruction"] = json!({ "parts": [{ "text": system }] });
        }
        let response = self
            .client
            .post(&url)
            .header("x-goog-api-key", key)
            .json(&body)
            .send()
            .map_err(|e| self.network_error(e))?;
        let response = self.ensure_success(response)?;

        let mut text = String::new();
        let mut model: Option<String> = None;
        if is_event_stream(&response) {
            stream_sse(response, |payload| {
                let value: Value = serde_json::from_str(payload)
                    .map_err(|e| AiError::Response {
                        provider: provider.clone(),
                        message: format!("invalid SSE JSON: {e}"),
                    })?;
                if let Some(message) = value.pointer("/error/message").and_then(Value::as_str) {
                    return Err(AiError::Response {
                        provider: provider.clone(),
                        message: message.to_string(),
                    });
                }
                if let Some(m) = value.get("modelVersion").and_then(Value::as_str) {
                    model = Some(m.to_string());
                }
                let chunk = gemini_text(&value);
                if !chunk.is_empty() {
                    text.push_str(&chunk);
                    on_delta(&chunk);
                }
                Ok(true)
            })?;
        } else {
            let raw = response.text().map_err(|e| self.network_error(e))?;
            let value: Value = serde_json::from_str(&raw)
                .map_err(|e| self.response_error(format!("invalid JSON response: {e}")))?;
            if let Some(message) = value.pointer("/error/message").and_then(Value::as_str) {
                return Err(self.response_error(message));
            }
            let chunk = gemini_text(&value);
            if !chunk.is_empty() {
                text.push_str(&chunk);
                on_delta(&chunk);
            }
            model = value
                .get("modelVersion")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        Ok(ChatResponse { text, model })
    }
}

impl AiProvider for HttpProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn complete(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatResponse, AiError> {
        match self.kind {
            ProviderKind::Anthropic => self.complete_anthropic(request, on_delta),
            ProviderKind::OpenAi | ProviderKind::OpenAiCompatible => {
                self.complete_openai(request, on_delta)
            }
            ProviderKind::Gemini => self.complete_gemini(request, on_delta),
        }
    }
}

/// Build a provider for the given configuration. Returns a friendly
/// `MissingApiKey` error when a required key has not been configured yet.
pub fn build_provider(
    config: &AiConfig,
    api_key: Option<&str>,
) -> Result<Box<dyn AiProvider>, AiError> {
    Ok(Box::new(HttpProvider::new(config, api_key)?))
}

fn is_event_stream(response: &Response) -> bool {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_ascii_lowercase().contains("text/event-stream"))
        .unwrap_or(false)
}

/// Reads a Server-Sent Events stream line by line, forwarding each `data:`
/// payload to `on_data`. Returning `Ok(false)` stops the stream early.
fn stream_sse(
    response: Response,
    mut on_data: impl FnMut(&str) -> Result<bool, AiError>,
) -> Result<(), AiError> {
    let reader = BufReader::new(response);
    for line in reader.lines() {
        let line = line.map_err(|e| AiError::Network {
            provider: "stream".into(),
            message: e.to_string(),
        })?;
        let line = line.trim();
        if line.is_empty() || line.starts_with(':') {
            continue;
        }
        let payload = match line.strip_prefix("data:") {
            Some(rest) => rest.trim(),
            None => continue,
        };
        if payload == "[DONE]" {
            break;
        }
        if !on_data(payload)? {
            break;
        }
    }
    Ok(())
}

fn join_text_blocks(content: Option<&Value>) -> String {
    content
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

fn gemini_text(value: &Value) -> String {
    value
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut truncated: String = text.chars().take(max_chars).collect();
    truncated.push('…');
    truncated
}
