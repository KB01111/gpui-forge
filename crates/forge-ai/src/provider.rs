use serde::{Deserialize, Serialize};
use std::fmt;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Anthropic,
    OpenAi,
    Gemini,
    OpenAiCompatible,
}

impl ProviderKind {
    pub const ALL: &'static [ProviderKind] = &[
        ProviderKind::Anthropic,
        ProviderKind::OpenAi,
        ProviderKind::Gemini,
        ProviderKind::OpenAiCompatible,
    ];

    pub fn id(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::OpenAi => "openai",
            ProviderKind::Gemini => "gemini",
            ProviderKind::OpenAiCompatible => "openai_compatible",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        ProviderKind::ALL.iter().copied().find(|k| k.id() == id)
    }

    pub fn label(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "Anthropic",
            ProviderKind::OpenAi => "OpenAI",
            ProviderKind::Gemini => "Google Gemini",
            ProviderKind::OpenAiCompatible => "OpenAI-Compatible Endpoint",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "claude-sonnet-4-5",
            ProviderKind::OpenAi => "gpt-4.1",
            ProviderKind::Gemini => "gemini-2.5-flash",
            ProviderKind::OpenAiCompatible => "llama3.1",
        }
    }

    pub fn default_base_url(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "https://api.anthropic.com",
            ProviderKind::OpenAi => "https://api.openai.com/v1",
            ProviderKind::Gemini => "https://generativelanguage.googleapis.com",
            ProviderKind::OpenAiCompatible => "http://localhost:11434/v1",
        }
    }

    pub fn requires_api_key(&self) -> bool {
        !matches!(self, ProviderKind::OpenAiCompatible)
    }

    pub fn keyring_account(&self) -> String {
        format!("api-key:{}", self.id())
    }

    pub fn base_url_hint(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "https://api.anthropic.com",
            ProviderKind::OpenAi => "https://api.openai.com/v1",
            ProviderKind::Gemini => "https://generativelanguage.googleapis.com",
            ProviderKind::OpenAiCompatible => "http://localhost:11434/v1 (Ollama, LM Studio, vLLM, OpenRouter…)",
        }
    }
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub provider: ProviderKind,
    pub model: String,
    pub base_url: String,
    pub max_tokens: u32,
    pub temperature: f32,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: ProviderKind::Anthropic,
            model: ProviderKind::Anthropic.default_model().to_string(),
            base_url: ProviderKind::Anthropic.default_base_url().to_string(),
            max_tokens: 4096,
            temperature: 0.2,
        }
    }
}

impl AiConfig {
    pub fn for_provider(provider: ProviderKind) -> Self {
        Self {
            provider,
            model: provider.default_model().to_string(),
            base_url: provider.default_base_url().to_string(),
            max_tokens: 4096,
            temperature: 0.2,
        }
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn normalized_base_url(&self) -> Result<String, AiError> {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(AiError::Config(
                "Base URL is empty. Set a provider endpoint in Settings → AI Providers.".into(),
            ));
        }
        if !base.starts_with("http://") && !base.starts_with("https://") {
            return Err(AiError::Config(format!(
                "Base URL `{base}` must start with http:// or https://"
            )));
        }
        Ok(base.to_string())
    }

    pub fn validate(&self) -> Result<(), AiError> {
        if self.model.trim().is_empty() {
            return Err(AiError::Config("Model name is empty.".into()));
        }
        if self.max_tokens == 0 || self.max_tokens > 64_000 {
            return Err(AiError::Config(
                "Max tokens must be between 1 and 64000.".into(),
            ));
        }
        if !(0.0..=2.0).contains(&self.temperature) {
            return Err(AiError::Config(
                "Temperature must be between 0.0 and 2.0.".into(),
            ));
        }
        let _ = self.normalized_base_url()?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub max_tokens: u32,
    pub temperature: f32,
}

impl ChatRequest {
    pub fn new(model: impl Into<String>, messages: Vec<ChatMessage>) -> Self {
        Self {
            model: model.into(),
            system: None,
            messages,
            max_tokens: 4096,
            temperature: 0.2,
        }
    }

    pub fn from_config(config: &AiConfig, messages: Vec<ChatMessage>) -> Self {
        Self {
            model: config.model.clone(),
            system: None,
            messages,
            max_tokens: config.max_tokens,
            temperature: config.temperature,
        }
    }

    pub fn system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }

    pub fn with_system_opt(mut self, system: Option<String>) -> Self {
        self.system = system;
        self
    }

    pub fn max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    pub fn push_message(&mut self, message: ChatMessage) {
        self.messages.push(message);
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChatResponse {
    pub text: String,
    pub model: Option<String>,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum AiError {
    #[error("No API key configured for {provider}. Add one in Settings → AI Providers.")]
    MissingApiKey { provider: String },
    #[error("Invalid AI configuration: {0}")]
    Config(String),
    #[error("Network error while contacting {provider}: {message}")]
    Network { provider: String, message: String },
    #[error("{provider} returned HTTP {status}: {body}")]
    Http {
        provider: String,
        status: u16,
        body: String,
    },
    #[error("Could not parse the response from {provider}: {message}")]
    Response { provider: String, message: String },
    #[error("AI output could not be parsed: {0}")]
    InvalidOutput(String),
    #[error("Validation failed after {attempts} attempt(s): {errors}")]
    ValidationFailed {
        attempts: u32,
        errors: String,
        raw: String,
    },
}

impl AiError {
    pub fn raw(&self) -> Option<&str> {
        match self {
            AiError::ValidationFailed { raw, .. } => Some(raw.as_str()),
            _ => None,
        }
    }

    pub fn is_missing_key(&self) -> bool {
        matches!(self, AiError::MissingApiKey { .. })
    }
}

/// A BYOK provider capable of streaming text responses.
///
/// Implementations must be safe to call from any thread (the desktop app runs
/// requests on background threads). `on_delta` is invoked for every streamed
/// chunk; the returned response contains the concatenated final text.
pub trait AiProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    fn complete(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatResponse, AiError>;
}
