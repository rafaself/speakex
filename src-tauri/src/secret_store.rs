use crate::transcription::ProviderId;
use keyring::{Entry, Error as KeyringError};
use std::sync::Arc;

const SECRET_SERVICE_NAME: &str = "com.rafaself.speakex";
fn provider_key_account(provider: ProviderId) -> Result<String, String> {
    if provider == ProviderId::LocalWhisper {
        return Err("Local Whisper does not use an API key.".into());
    }
    Ok(format!("transcription-{}-api-key", provider.as_str()))
}

#[derive(Clone)]
pub struct SecretStoreService {
    backend: Arc<dyn SecretStorageBackend>,
}

impl Default for SecretStoreService {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStoreService {
    pub fn new() -> Self {
        Self::with_backend(Arc::new(KeyringSecretStorageBackend))
    }

    fn with_backend(backend: Arc<dyn SecretStorageBackend>) -> Self {
        Self { backend }
    }

    pub fn save_provider_api_key(&self, provider: ProviderId, api_key: &str) -> Result<(), String> {
        let normalized_api_key = api_key.trim();
        if normalized_api_key.is_empty() {
            return Err(format!("{} API key cannot be empty", provider.label()));
        }

        if normalized_api_key.len() > 512
            || !normalized_api_key.is_ascii()
            || normalized_api_key.chars().any(char::is_control)
        {
            return Err(format!(
                "{} API key has an invalid format",
                provider.label()
            ));
        }

        self.backend
            .set_password(
                SECRET_SERVICE_NAME,
                &provider_key_account(provider)?,
                normalized_api_key,
            )
            .map_err(|error| match error {
                SecretStorageBackendError::NoStorageAccess => {
                    "secure storage is unavailable".to_string()
                }
                SecretStorageBackendError::InvalidInput => {
                    format!("secure storage rejected the {} API key", provider.label())
                }
                SecretStorageBackendError::Unexpected | SecretStorageBackendError::NotFound => {
                    format!(
                        "secure storage failed while saving the {} API key",
                        provider.label()
                    )
                }
            })
    }

    #[cfg(test)]
    pub(crate) fn read_provider_api_key(&self, provider: ProviderId) -> Result<String, String> {
        match self
            .backend
            .get_password(SECRET_SERVICE_NAME, &provider_key_account(provider)?)
        {
            Ok(api_key) => {
                let normalized_api_key = api_key.trim();
                if normalized_api_key.is_empty() {
                    Err(format!("{} API key is not configured", provider.label()))
                } else {
                    Ok(normalized_api_key.to_string())
                }
            }
            Err(SecretStorageBackendError::NotFound) => {
                Err(format!("{} API key is not configured", provider.label()))
            }
            Err(SecretStorageBackendError::NoStorageAccess) => {
                Err("secure storage is unavailable".to_string())
            }
            Err(SecretStorageBackendError::InvalidInput)
            | Err(SecretStorageBackendError::Unexpected) => Err(format!(
                "secure storage failed while reading the {} API key",
                provider.label()
            )),
        }
    }

    pub fn has_provider_api_key(&self, provider: ProviderId) -> Result<bool, String> {
        match self
            .backend
            .get_password(SECRET_SERVICE_NAME, &provider_key_account(provider)?)
        {
            Ok(api_key) => Ok(!api_key.trim().is_empty()),
            Err(SecretStorageBackendError::NotFound) => Ok(false),
            Err(SecretStorageBackendError::NoStorageAccess) => {
                Err("secure storage is unavailable".to_string())
            }
            Err(SecretStorageBackendError::InvalidInput)
            | Err(SecretStorageBackendError::Unexpected) => Err(format!(
                "secure storage failed while checking the {} API key",
                provider.label()
            )),
        }
    }

    pub fn clear_provider_api_key(&self, provider: ProviderId) -> Result<bool, String> {
        match self
            .backend
            .delete_password(SECRET_SERVICE_NAME, &provider_key_account(provider)?)
        {
            Ok(()) => Ok(true),
            Err(SecretStorageBackendError::NotFound) => Ok(false),
            Err(SecretStorageBackendError::NoStorageAccess) => {
                Err("secure storage is unavailable".to_string())
            }
            Err(SecretStorageBackendError::InvalidInput)
            | Err(SecretStorageBackendError::Unexpected) => Err(format!(
                "secure storage failed while clearing the {} API key",
                provider.label()
            )),
        }
    }
}

trait SecretStorageBackend: Send + Sync {
    fn set_password(
        &self,
        service: &str,
        account: &str,
        password: &str,
    ) -> Result<(), SecretStorageBackendError>;

    fn get_password(
        &self,
        service: &str,
        account: &str,
    ) -> Result<String, SecretStorageBackendError>;

    fn delete_password(
        &self,
        service: &str,
        account: &str,
    ) -> Result<(), SecretStorageBackendError>;
}

#[derive(Debug)]
struct KeyringSecretStorageBackend;

impl KeyringSecretStorageBackend {
    fn entry(&self, service: &str, account: &str) -> Result<Entry, SecretStorageBackendError> {
        Entry::new(service, account).map_err(Self::map_error)
    }

    fn map_error(error: KeyringError) -> SecretStorageBackendError {
        match error {
            KeyringError::NoEntry => SecretStorageBackendError::NotFound,
            KeyringError::NoStorageAccess(_) => SecretStorageBackendError::NoStorageAccess,
            KeyringError::TooLong(_, _) | KeyringError::Invalid(_, _) => {
                SecretStorageBackendError::InvalidInput
            }
            KeyringError::PlatformFailure(_)
            | KeyringError::BadEncoding(_)
            | KeyringError::Ambiguous(_) => SecretStorageBackendError::Unexpected,
            _ => SecretStorageBackendError::Unexpected,
        }
    }
}

impl SecretStorageBackend for KeyringSecretStorageBackend {
    fn set_password(
        &self,
        service: &str,
        account: &str,
        password: &str,
    ) -> Result<(), SecretStorageBackendError> {
        self.entry(service, account)?
            .set_password(password)
            .map_err(Self::map_error)
    }

    fn get_password(
        &self,
        service: &str,
        account: &str,
    ) -> Result<String, SecretStorageBackendError> {
        self.entry(service, account)?
            .get_password()
            .map_err(Self::map_error)
    }

    fn delete_password(
        &self,
        service: &str,
        account: &str,
    ) -> Result<(), SecretStorageBackendError> {
        self.entry(service, account)?
            .delete_password()
            .map_err(Self::map_error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SecretStorageBackendError {
    NotFound,
    NoStorageAccess,
    InvalidInput,
    Unexpected,
}

#[cfg(test)]
mod tests {
    use super::{SecretStorageBackend, SecretStorageBackendError, SecretStoreService};
    use crate::transcription::ProviderId;
    use std::collections::BTreeMap;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    };

    #[derive(Default)]
    struct FakeSecretStorageBackend {
        password: Mutex<BTreeMap<String, String>>,
        set_error: Mutex<Option<SecretStorageBackendError>>,
        get_error: Mutex<Option<SecretStorageBackendError>>,
        delete_error: Mutex<Option<SecretStorageBackendError>>,
        set_calls: AtomicUsize,
    }

    impl SecretStorageBackend for FakeSecretStorageBackend {
        fn set_password(
            &self,
            _service: &str,
            account: &str,
            password: &str,
        ) -> Result<(), SecretStorageBackendError> {
            self.set_calls.fetch_add(1, Ordering::Relaxed);
            if let Some(error) = self
                .set_error
                .lock()
                .expect("set_error lock should succeed")
                .take()
            {
                return Err(error);
            }

            self.password
                .lock()
                .expect("password lock should succeed")
                .insert(account.to_string(), password.to_string());
            Ok(())
        }

        fn get_password(
            &self,
            _service: &str,
            account: &str,
        ) -> Result<String, SecretStorageBackendError> {
            if let Some(error) = self
                .get_error
                .lock()
                .expect("get_error lock should succeed")
                .take()
            {
                return Err(error);
            }

            self.password
                .lock()
                .expect("password lock should succeed")
                .get(account)
                .cloned()
                .ok_or(SecretStorageBackendError::NotFound)
        }

        fn delete_password(
            &self,
            _service: &str,
            account: &str,
        ) -> Result<(), SecretStorageBackendError> {
            if let Some(error) = self
                .delete_error
                .lock()
                .expect("delete_error lock should succeed")
                .take()
            {
                return Err(error);
            }

            let mut password = self.password.lock().expect("password lock should succeed");
            if password.remove(account).is_some() {
                Ok(())
            } else {
                Err(SecretStorageBackendError::NotFound)
            }
        }
    }

    fn secret_store_service_for_tests() -> (SecretStoreService, Arc<FakeSecretStorageBackend>) {
        let backend = Arc::new(FakeSecretStorageBackend::default());
        let service = SecretStoreService::with_backend(backend.clone());
        (service, backend)
    }

    #[test]
    fn save_has_and_clear_gemini_api_key_flow() {
        let (service, backend) = secret_store_service_for_tests();

        service
            .save_provider_api_key(ProviderId::Gemini, "  gemini-secret-token  ")
            .expect("saving Gemini API key should succeed");

        assert_eq!(
            backend
                .password
                .lock()
                .expect("password lock should succeed")
                .get(&super::provider_key_account(ProviderId::Gemini).unwrap())
                .map(String::as_str),
            Some("gemini-secret-token")
        );
        assert!(service
            .has_provider_api_key(ProviderId::Gemini)
            .expect("checking Gemini API key presence should succeed"));
        assert!(service
            .clear_provider_api_key(ProviderId::Gemini)
            .expect("clearing Gemini API key should succeed"));
        assert!(!service
            .has_provider_api_key(ProviderId::Gemini)
            .expect("checking empty Gemini API key presence should succeed"));
    }

    #[test]
    fn local_whisper_does_not_access_the_keychain() {
        let (service, backend) = secret_store_service_for_tests();
        let provider = ProviderId::LocalWhisper;

        assert!(service
            .save_provider_api_key(provider, "unused-key")
            .is_err());
        assert!(service.read_provider_api_key(provider).is_err());
        assert!(service.has_provider_api_key(provider).is_err());
        assert!(service.clear_provider_api_key(provider).is_err());
        assert!(backend.password.lock().unwrap().is_empty());
    }

    #[test]
    fn provider_credentials_are_isolated() {
        let (service, _) = secret_store_service_for_tests();
        service
            .save_provider_api_key(ProviderId::Gemini, "gemini-test")
            .unwrap();
        service
            .save_provider_api_key(ProviderId::OpenAi, "openai-test")
            .unwrap();
        service
            .save_provider_api_key(ProviderId::OpenRouter, "openrouter-test")
            .unwrap();
        assert_eq!(
            service.read_provider_api_key(ProviderId::Gemini).unwrap(),
            "gemini-test"
        );
        assert_eq!(
            service.read_provider_api_key(ProviderId::OpenAi).unwrap(),
            "openai-test"
        );
        assert!(service.clear_provider_api_key(ProviderId::Gemini).unwrap());
        assert!(!service.has_provider_api_key(ProviderId::Gemini).unwrap());
        assert!(service.has_provider_api_key(ProviderId::OpenAi).unwrap());
        assert_eq!(
            service
                .read_provider_api_key(ProviderId::OpenRouter)
                .unwrap(),
            "openrouter-test"
        );
    }

    #[test]
    fn save_gemini_api_key_rejects_empty_values_before_backend_access() {
        let (service, backend) = secret_store_service_for_tests();

        let error = service
            .save_provider_api_key(ProviderId::Gemini, "   ")
            .expect_err("empty Gemini API key should be rejected");

        assert_eq!(error, "Gemini API key cannot be empty");
        assert_eq!(backend.set_calls.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn clear_gemini_api_key_returns_false_when_missing() {
        let (service, _backend) = secret_store_service_for_tests();

        assert!(!service
            .clear_provider_api_key(ProviderId::Gemini)
            .expect("clearing a missing Gemini API key should succeed"));
    }

    #[test]
    fn read_gemini_api_key_returns_trimmed_secret() {
        let (service, _backend) = secret_store_service_for_tests();

        service
            .save_provider_api_key(ProviderId::Gemini, "  gemini-secret-token  ")
            .expect("saving Gemini API key should succeed");

        assert_eq!(
            service
                .read_provider_api_key(ProviderId::Gemini)
                .expect("reading Gemini API key should succeed"),
            "gemini-secret-token"
        );
    }

    #[test]
    fn read_gemini_api_key_reports_missing_secret() {
        let (service, _backend) = secret_store_service_for_tests();

        let error = service
            .read_provider_api_key(ProviderId::Gemini)
            .expect_err("missing Gemini API key should be reported");

        assert_eq!(error, "Gemini API key is not configured");
    }

    #[test]
    fn has_gemini_api_key_reports_secure_storage_access_errors() {
        let (service, backend) = secret_store_service_for_tests();
        *backend
            .get_error
            .lock()
            .expect("get_error lock should succeed") =
            Some(SecretStorageBackendError::NoStorageAccess);

        let error = service
            .has_provider_api_key(ProviderId::Gemini)
            .expect_err("storage access failures should be returned");

        assert_eq!(error, "secure storage is unavailable");
    }
}
