use tauri::AppHandle;
use tauri_plugin_keyring::KeyringExt;

pub struct KeyringSecrets {
    app: AppHandle,
}

impl KeyringSecrets {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl super::SecretStore for KeyringSecrets {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        // `get_password` answers `Ok(None)` for both a missing entry and an
        // unreachable store, so "no secret" is the only reading here.
        self.app
            .keyring()
            .get_password(super::KEYRING_SERVICE, id)
            .map_err(|error| format!("secret-store:{error}"))
    }

    fn set(&self, id: &str, value: &str) -> Result<(), String> {
        self.app
            .keyring()
            .set_password(super::KEYRING_SERVICE, id, value)
            .map_err(|error| format!("secret-store:{error}"))
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        self.app
            .keyring()
            .delete_password(super::KEYRING_SERVICE, id)
            .map_err(|error| format!("secret-store:{error}"))
    }
}

/// Windows Credential Manager refuses anything longer than this. Counted in characters,
/// which is what the localized limit says; a Cyrillic secret has more bytes than chars.
pub(super) fn check_secret_size(value: &str) -> Result<(), String> {
    if value.chars().count() > super::MAX_SECRET_CHARS {
        return Err("secret-too-large".to_string());
    }
    Ok(())
}
