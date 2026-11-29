use serde::{Deserialize, Serialize};

/// One namespace for every secret the app keeps in the OS credential store, so a
/// renamed or deleted variable never collides with another program's entry.
pub const KEYRING_SERVICE: &str = "app.webdev.usefultools.global-vars";
/// The text a safe variable shows in a saved raw-request dump: the real value and its
/// length never reach the database or the frontend.
pub const SECRET_MASK: &str = "********";
/// Windows Credential Manager refuses anything longer than this. Counted in characters,
/// which is what the localized limit says; a Cyrillic secret has more bytes than chars.
pub const MAX_SECRET_CHARS: usize = 2048;
pub const MAX_NAME_CHARS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalVar {
    pub id: String,
    pub name: String,
    pub secure: bool,
    /// `None` for a secure variable: its value never leaves the keyring without an
    /// explicit reveal.
    pub value: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GlobalVarInput {
    pub name: String,
    #[serde(default)]
    pub secure: bool,
    /// `None` keeps the current value, `Some("")` clears it.
    #[serde(default)]
    pub value: Option<String>,
}

/// Values a single request needs. `real` goes on the wire, `masked` goes into the
/// raw-request dump, where a secret is replaced by `SECRET_MASK`.
#[derive(Clone, Debug, Default)]
pub struct VarValues {
    pub real: std::collections::HashMap<String, String>,
    pub masked: std::collections::HashMap<String, String>,
}

/// The secret side of a variable. Kept behind a trait so the tests never touch the OS
/// credential store.
pub trait SecretStore: Send + Sync {
    fn get(&self, id: &str) -> Result<Option<String>, String>;
    fn set(&self, id: &str, value: &str) -> Result<(), String>;
    fn delete(&self, id: &str) -> Result<(), String>;
}

pub(crate) mod crud;
pub(crate) mod db;
pub(crate) mod secret;
pub(crate) mod template;
pub(crate) mod url;
pub(crate) mod values;
#[cfg(test)]
pub(crate) mod varstests;

pub use crud::{create, delete, reveal, update};
pub use db::list;
pub use secret::KeyringSecrets;
pub use template::{decoded_braces, first_template_name, substitute, template_names};
pub use url::substitute_url;
pub use values::load_values;
