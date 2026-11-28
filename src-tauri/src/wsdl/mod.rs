mod parser;
pub(crate) mod store;
mod xsd;

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use tokio::sync::oneshot;

use crate::rest::RestProperty;

/// A WSDL file never grows past 5 MB, so the whole document fits in memory
/// and the parser can index it in one pass.
pub const MAX_WSDL_BYTES: usize = 5 * 1024 * 1024;

/// Fetching a WSDL takes no longer than this. The REST client's own timeout is
/// longer on purpose, so a slow server shows up as a WSDL import error.
pub const FETCH_TIMEOUT_SECONDS: u32 = 30;

/// A request template nests this many element levels before it is refused.
pub const MAX_TEMPLATE_DEPTH: u8 = 32;

/// A request template stops after this many elements; the rest becomes a comment.
pub const MAX_TEMPLATE_ELEMENTS: usize = 2000;

/// The WSDL document itself is refused above this many elements.
pub const MAX_WSDL_ELEMENTS: usize = 20000;

/// The SOAP version an endpoint and an operation carry through to execution.
pub const SOAP_VERSION_11: &str = "1.1";
pub const SOAP_VERSION_12: &str = "1.2";

/// The namespace a WSDL 1.1 document declares on its root element. Element
/// matching is done by this resolved namespace and never by the prefix the
/// author happened to pick, which is what makes a `<wsdl:…>` and a plain
/// `<…>` inside the default declaration the same thing to the parser.
pub const WSDL_NAMESPACE: &str = "http://schemas.xmlsoap.org/wsdl/";

/// The namespace a WSDL 2.0 document declares. The app refuses it with a
/// localized reason instead of half-parsing a tree of wrong names.
pub const WSDL2_NAMESPACE: &str = "http://www.w3.org/2002/wsdl/";

/// The namespace `<soap:binding>` and `<soap:address>` live in for SOAP 1.1.
pub const SOAP_NAMESPACE: &str = "http://schemas.xmlsoap.org/wsdl/soap/";

/// The namespace `<soap12:binding>` lives in. The binding element's own
/// namespace is what decides the SOAP version of an operation.
pub const SOAP12_NAMESPACE: &str = "http://schemas.xmlsoap.org/wsdl/soap12/";

/// The XML Schema namespace. Type definitions live here even when the WSDL
/// itself is in the WSDL namespace, which is why element matching is done by
/// resolved namespace URI and never by the prefix the author happened to pick.
pub const XSD_NAMESPACE: &str = "http://www.w3.org/2001/XMLSchema";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlProject {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlFileSummary {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub source_url: String,
    pub warnings: Vec<String>,
    pub services: Vec<WsdlService>,
    pub imported_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlService {
    pub id: String,
    pub name: String,
    pub operations: Vec<WsdlOperation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlOperation {
    pub id: String,
    pub name: String,
    pub soap_version: String,
    pub soap_action: String,
    pub endpoint_count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlEndpoint {
    pub id: String,
    pub url: String,
    pub soap_version: String,
    pub soap_action: String,
    pub port_name: String,
    pub binding_name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlState {
    pub endpoint_id: String,
    pub request_body: String,
    pub headers: Vec<RestProperty>,
    pub save_response: bool,
    pub response_body: String,
    pub response_headers: Vec<RestProperty>,
    pub raw_request: String,
    /// The status line the server answered with (`HTTP/1.1 200 OK`). The Raw response
    /// tab rebuilds the whole exchange from it; a row written before this column or an
    /// answer with no status known holds the empty string.
    #[serde(default)]
    pub response_status_line: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlOperationDetail {
    pub id: String,
    pub name: String,
    pub service_id: String,
    pub service_name: String,
    pub soap_version: String,
    pub soap_action: String,
    pub input_element: String,
    pub output_element: String,
    pub input_template: String,
    pub endpoints: Vec<WsdlEndpoint>,
    pub state: WsdlState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlImportResult {
    pub summary: WsdlFileSummary,
    pub reimported: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlOperationInput {
    pub operation_id: String,
    pub endpoint_id: String,
    pub request_body: String,
    pub headers: Vec<RestProperty>,
    pub save_response: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WsdlFileRow {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub source_url: String,
    pub warnings: Vec<String>,
    pub imported_at: String,
}

/// A second WSDL import may be cancelled from the frontend before or while it runs.
/// The running request holds a oneshot receiver; a cancel that arrives earlier only
/// raises the flag, so the next import refuses to fetch the URL again.
#[derive(Clone, Default)]
pub struct WsdlFetchState {
    cancel_requested: Arc<Mutex<bool>>,
    sender: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}

impl WsdlFetchState {
    fn begin(&self) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        if let Ok(mut slot) = self.sender.lock() {
            *slot = Some(sender);
        }
        receiver
    }

    fn clear(&self) {
        if let Ok(mut slot) = self.sender.lock() {
            *slot = None;
        }
    }

    pub(crate) fn cancel(&self) -> bool {
        self.sender
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .map(|sender| sender.send(()).is_ok())
            .unwrap_or(false)
    }

    pub(crate) fn queue_cancellation(&self) {
        if let Ok(mut slot) = self.cancel_requested.lock() {
            *slot = true;
        }
    }

    fn take_pending(&self) -> bool {
        self.cancel_requested
            .lock()
            .ok()
            .map(|mut slot| {
                let held = *slot;
                *slot = false;
                held
            })
            .unwrap_or(false)
    }
}
