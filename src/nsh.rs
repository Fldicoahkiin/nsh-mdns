//! Native Shell bindings (feature `nsh`): `import { Mdns } from "nsh-mdns"`.
//!
//! `Mdns.browse(type, options)` returns a Promise of the services that answered. The browse
//! runs off the engine's thread, so a page stays responsive while it listens.

use std::collections::BTreeMap;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::MdnsError;

/// JS error code for a service type that is not one (`"_http._tcp"` is).
pub const ERR_INVALID_TYPE: &str = "ERR_NSH_MDNS_INVALID_TYPE";
/// JS error code when the system's discovery failed.
pub const ERR_FAILED: &str = "ERR_NSH_MDNS_FAILED";

/// How long a browse listens when `timeoutMs` is not given.
const DEFAULT_TIMEOUT: Duration = Duration::from_millis(3000);

/// One service instance that answered on the local network.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MdnsService {
    /// The instance's name as it advertised it (`"Studio"`).
    pub name: String,
    /// The host name it runs on (`"studio.local."`).
    pub host: String,
    /// The port of the service.
    pub port: u16,
    /// The host's addresses, IPv4 before IPv6, without link-local IPv6.
    pub addresses: Vec<String>,
    /// The TXT record's entries; a key without a value maps to `""`.
    pub txt: BTreeMap<String, String>,
}

impl From<crate::Service> for MdnsService {
    fn from(service: crate::Service) -> Self {
        Self {
            name: service.name,
            host: service.host,
            port: service.port,
            addresses: service.addresses,
            txt: service.txt,
        }
    }
}

/// How a browse listens.
#[derive(Debug, Clone, PartialEq, Eq, Default, JsObject)]
pub struct BrowseOptions {
    /// How long to listen, in milliseconds: 3000 by default, at most 30000.
    pub timeout_ms: Option<u32>,
}

impl From<MdnsError> for JsError {
    fn from(error: MdnsError) -> Self {
        let message = error.to_string();
        match error {
            MdnsError::InvalidType(service_type) => JsError::Type(message)
                .with_code(ERR_INVALID_TYPE)
                .with("serviceType", service_type),
            MdnsError::Unsupported => {
                JsError::Error(message).with_code(nsh_core::element::codes::UNAVAILABLE)
            }
            MdnsError::Denied => JsError::Error(message)
                .with_code(nsh_core::element::codes::ACCESS_DENIED)
                .with("permission", "localNetwork"),
            MdnsError::Failed(_) => JsError::Error(message).with_code(ERR_FAILED),
        }
    }
}

/// Services on the local network, found with mDNS / DNS-SD (Bonjour).
#[module]
pub struct Mdns;

#[module]
impl Mdns {
    /// Listens for instances of `serviceType` (`"_http._tcp"`) and resolves to those that
    /// answered, sorted by name. Throws `ERR_NSH_MDNS_INVALID_TYPE`, `ERR_ACCESS_DENIED` (local
    /// network access refused), `ERR_FEATURE_UNAVAILABLE_ON_PLATFORM` (the web, HarmonyOS) or
    /// `ERR_NSH_MDNS_FAILED`.
    pub async fn browse(
        service_type: String,
        options: Option<BrowseOptions>,
    ) -> Result<Vec<MdnsService>, JsError> {
        let timeout = options
            .and_then(|options| options.timeout_ms)
            .map_or(DEFAULT_TIMEOUT, |ms| Duration::from_millis(u64::from(ms)));
        let run = move || crate::browse(&service_type, timeout);
        // The web has no blocking pool, and nothing there to wait for.
        #[cfg(target_arch = "wasm32")]
        let found = run();
        #[cfg(not(target_arch = "wasm32"))]
        let found = blocking(run)
            .await
            .map_err(|error| JsError::Error(error.to_string()).with_code(ERR_FAILED))?;
        Ok(found?.into_iter().map(MdnsService::from).collect())
    }
}
