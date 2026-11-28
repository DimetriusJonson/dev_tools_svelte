#![allow(unused_imports)]
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Client, Method, StatusCode, Url, Version};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::db::AppDb;
use crate::vars::{self, VarValues};

pub const DEFAULT_USER_AGENT: &str = "WebDevUsefulTools Client";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestProperty {
    pub name: String,
    pub value: String,
}

/// A `multipart/form-data` file part. Only the picked path and the display name are
/// stored; the bytes are read from disk at send time and never enter the database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestFileRow {
    pub name: String,
    pub path: String,
    pub filename: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestProject {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestRequest {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub body: String,
    pub body_type: String,
    pub save_response: bool,
    pub headers: Vec<RestProperty>,
    pub form: Vec<RestProperty>,
    #[serde(default)]
    pub multipart: Vec<RestProperty>,
    #[serde(default)]
    pub files: Vec<RestFileRow>,
    pub response_body: Option<String>,
    pub response_headers: Vec<RestProperty>,
    pub raw_request: Option<String>,
    /// The status line of the stored answer (`HTTP/1.1 200 OK`), so the Raw response
    /// tab can rebuild the dump after a restart without re-sending the request.
    pub response_status_line: Option<String>,
    /// Tabs that were open when this request was last edited: the request panel, the
    /// `Form` sub-tables and the response panel.
    pub request_tab: String,
    pub multipart_tab: String,
    pub response_tab: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RestRequestDraft {
    pub project_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub body: String,
    pub body_type: String,
    pub save_response: bool,
    pub headers: Vec<RestProperty>,
    pub form: Vec<RestProperty>,
    #[serde(default)]
    pub multipart: Vec<RestProperty>,
    #[serde(default)]
    pub files: Vec<RestFileRow>,
    /// Optional for callers written before the tabs were stored: an absent code reads as
    /// the first tab of its panel.
    #[serde(default)]
    pub request_tab: String,
    #[serde(default)]
    pub multipart_tab: String,
    #[serde(default)]
    pub response_tab: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RestRequestUpdate {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub body: String,
    pub body_type: String,
    pub save_response: bool,
    pub headers: Vec<RestProperty>,
    pub form: Vec<RestProperty>,
    #[serde(default)]
    pub multipart: Vec<RestProperty>,
    #[serde(default)]
    pub files: Vec<RestFileRow>,
    #[serde(default)]
    pub request_tab: String,
    #[serde(default)]
    pub multipart_tab: String,
    #[serde(default)]
    pub response_tab: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RestResponse {
    pub status: u16,
    pub status_text: String,
    /// `HTTP/1.1 200 OK` — the status line as the server sent it, version included.
    pub status_line: String,
    pub headers: Vec<RestProperty>,
    pub body: String,
    pub size: u64,
    pub duration_ms: f64,
    pub content_type: String,
    pub language: Option<String>,
    pub is_attachment: bool,
    pub filename: Option<String>,
    pub is_binary: bool,
    pub raw_request: String,
}

#[derive(Clone, Default)]
pub struct RestCancelState {
    inner: Arc<Mutex<CancelRegistry>>,
}

#[derive(Default)]
struct CancelRegistry {
    next_id: u64,
    running: HashMap<u64, oneshot::Sender<()>>,
}

impl RestCancelState {
    /// Registers a call and answers its id plus the signal to await. Every call owns a
    /// slot of its own: starting a second request must not drop the first request's
    /// sender, because a dropped sender wakes the first request as "aborted".
    pub(crate) fn begin(&self) -> (u64, oneshot::Receiver<()>) {
        let (sender, receiver) = oneshot::channel();
        let mut registry = self.registry();
        let id = registry.next_id;
        registry.next_id = registry.next_id.wrapping_add(1);
        registry.running.insert(id, sender);
        (id, receiver)
    }

    /// Drops only the slot of the call that created it, so a request that finishes
    /// never aborts a call started after it.
    pub(crate) fn clear(&self, id: u64) {
        self.registry().running.remove(&id);
    }

    /// Aborts every call still in flight and reports whether anything was running.
    pub(crate) fn cancel(&self) -> bool {
        let senders = {
            let mut registry = self.registry();
            std::mem::take(&mut registry.running)
        };
        senders.into_values().any(|sender| sender.send(()).is_ok())
    }

    fn registry(&self) -> std::sync::MutexGuard<'_, CancelRegistry> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub(crate) mod body;
pub(crate) mod content;
pub(crate) mod db;
#[cfg(test)]
pub(crate) mod dbtests;
#[cfg(test)]
pub(crate) mod httptests;
pub(crate) mod prepare;
#[cfg(test)]
pub(crate) mod resttests;
pub(crate) mod subst;
pub(crate) mod tabs;
pub(crate) mod url;
pub(crate) use body::*;
pub(crate) use content::*;
pub(crate) use db::*;
pub(crate) use prepare::*;
pub(crate) use subst::*;
pub(crate) use tabs::*;
pub(crate) use url::*;
