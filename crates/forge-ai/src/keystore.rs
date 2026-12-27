use crate::provider::ProviderKind;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const KEYRING_SERVICE: &str = "GPUIForge";

/// Storage abstraction for provider API keys. Production uses the Windows
/// Credential Manager via [`KeyringStore`]; tests use [`MemoryKeyStore`].
///
/// Keys are never written to project folders or `settings.json`.
pub trait KeyStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, String>;
    fn set(&self, account: &str, secret: &str) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// Stores secrets in the OS credential vault (Windows Credential Manager).
pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
        }
    }

    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyStore for KeyringStore {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(&self.service, account)
            .map_err(|e| format!("Could not open Windows Credential Manager entry: {e}"))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(format!("Could not read the stored API key: {err}")),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(&self.service, account)
            .map_err(|e| format!("Could not open Windows Credential Manager entry: {e}"))?;
        entry
            .set_password(secret)
            .map_err(|e| format!("Could not save the API key to Windows Credential Manager: {e}"))
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(&self.service, account)
            .map_err(|e| format!("Could not open Windows Credential Manager entry: {e}"))?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(format!("Could not remove the stored API key: {err}")),
        }
    }
}

/// In-memory key store for tests and headless usage.
#[derive(Clone, Default)]
pub struct MemoryKeyStore {
    entries: Arc<Mutex<HashMap<String, String>>>,
}

impl MemoryKeyStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        let guard = self.entries.lock().map_err(|_| "key store lock poisoned")?;
        Ok(guard.get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        let mut guard = self.entries.lock().map_err(|_| "key store lock poisoned")?;
        guard.insert(account.to_string(), secret.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        let mut guard = self.entries.lock().map_err(|_| "key store lock poisoned")?;
        guard.remove(account);
        Ok(())
    }
}

pub fn load_api_key(store: &dyn KeyStore, provider: ProviderKind) -> Result<Option<String>, String> {
    store.get(&provider.keyring_account())
}

pub fn save_api_key(store: &dyn KeyStore, provider: ProviderKind, secret: &str) -> Result<(), String> {
    let secret = secret.trim();
    if secret.is_empty() {
        return store.delete(&provider.keyring_account());
    }
    store.set(&provider.keyring_account(), secret)
}

pub fn delete_api_key(store: &dyn KeyStore, provider: ProviderKind) -> Result<(), String> {
    store.delete(&provider.keyring_account())
}

/// Returns a masked preview of a stored key for display in settings.
pub fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.trim().chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    if chars.len() <= 8 {
        return "•".repeat(chars.len());
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars.iter().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{prefix}••••••••{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trip() {
        let store = MemoryKeyStore::new();
        let anthropic = ProviderKind::Anthropic;
        assert_eq!(load_api_key(&store, anthropic).unwrap(), None);
        save_api_key(&store, anthropic, "sk-ant-secret").unwrap();
        assert_eq!(
            load_api_key(&store, anthropic).unwrap().as_deref(),
            Some("sk-ant-secret")
        );
        // Saving an empty secret removes the key.
        save_api_key(&store, anthropic, "   ").unwrap();
        assert_eq!(load_api_key(&store, anthropic).unwrap(), None);
    }

    #[test]
    fn keyring_account_is_scoped_per_provider() {
        assert_eq!(ProviderKind::Anthropic.keyring_account(), "api-key:anthropic");
        assert_eq!(ProviderKind::OpenAi.keyring_account(), "api-key:openai");
        assert_eq!(ProviderKind::Gemini.keyring_account(), "api-key:gemini");
        assert_eq!(
            ProviderKind::OpenAiCompatible.keyring_account(),
            "api-key:openai_compatible"
        );
    }

    #[test]
    fn mask_secret_hides_middle() {
        assert_eq!(mask_secret("sk-ant-1234567890-abcd"), "sk-a••••••••abcd");
        assert_eq!(mask_secret("abc"), "•••");
        assert_eq!(mask_secret(""), "");
    }
}
