//! Multi-provider BYOK AI engine for GPUI Forge.
//!
//! * [`provider`] defines [`AiProvider`] and the request/response types.
//! * [`clients`] implements streaming HTTP for Anthropic, OpenAI, Gemini and
//!   OpenAI-compatible endpoints (Ollama, LM Studio, vLLM, OpenRouter, …).
//! * [`keystore`] stores API keys in the OS credential vault (Windows
//!   Credential Manager through `keyring`), never in project files.
//! * [`prompt`] builds create/refine prompts, extracts JSON from model output,
//!   validates results against the registry/tokens, and runs the self-repair
//!   loop.

pub mod clients;
pub mod keystore;
pub mod prompt;
pub mod provider;

pub use clients::{build_provider, HttpProvider};
pub use keystore::{
    delete_api_key, load_api_key, mask_secret, save_api_key, KeyStore, KeyringStore,
    MemoryKeyStore, KEYRING_SERVICE,
};
pub use prompt::{
    build_create_request, build_refine_request, create_system_prompt, ensure_ready, extract_json,
    generate_component, parse_create_output, parse_refine_output, quick_action_instruction,
    refine_component, refine_system_prompt, registry_catalog, tokens_summary, CreatePromptInput,
    CreateResponse, GenerationOutcome, RefinePromptInput, RefineResponse, RefinementOutcome,
    DEFAULT_MAX_REPAIRS,
};
pub use provider::{
    AiConfig, AiError, AiProvider, ChatMessage, ChatRequest, ChatResponse, ProviderKind, Role,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
