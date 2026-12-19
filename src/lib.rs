//! Find services on the local network with multicast DNS and DNS-SD (Bonjour), from Rust or from
//! the TSX of a Native Shell app (`import { Mdns } from "nsh-mdns"`, feature `nsh`).
//!
//! [`browse`] asks the network for one service type for a while and returns every instance that
//! answered, resolved to a host, a port, its addresses and its TXT record.
//!
//! | Platform | How |
//! |---|---|
//! | macOS, iOS | The system's DNS-SD (Bonjour): no multicast entitlement, the local network prompt |
//! | Windows, Linux, Android | [`mdns-sd`](https://crates.io/crates/mdns-sd), with a Wi-Fi multicast lock on Android |
//! | Web, HarmonyOS | Not available: [`MdnsError::Unsupported`] |

#[cfg(feature = "nsh")]
mod nsh;
mod sys;

use std::collections::BTreeMap;
use std::time::Duration;

#[cfg(feature = "nsh")]
#[nsh_core::prelude::native_module("nsh-mdns")]
fn native(registry: &mut nsh_core::prelude::Registry) {
    registry.module::<nsh::Mdns>();
}

/// One service instance that answered on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// The instance's name as it advertised it, unescaped (`"Studio"`).
    pub name: String,
    /// The host name it runs on (`"studio.local."`).
    pub host: String,
    /// The port of the service.
    pub port: u16,
    /// The host's addresses, IPv4 before IPv6, each once. Link-local IPv6 addresses (`fe80::`)
    /// are left out: they need an interface to be dialed.
    pub addresses: Vec<String>,
    /// The TXT record's entries; a key without a value maps to `""`.
    pub txt: BTreeMap<String, String>,
}

/// Why [`browse`] found nothing to return.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MdnsError {
    /// The service type is not of the form `_name._tcp` or `_name._udp`.
    #[error("not a DNS-SD service type: {0:?} (expected one like \"_http._tcp\")")]
    InvalidType(String),
    /// This platform has no local network discovery (the web, HarmonyOS).
    #[error("local network discovery is not available on this platform")]
    Unsupported,
    /// The user or the system refused local network access (iOS and macOS ask first).
    #[error("local network access was denied")]
    Denied,
    /// The system's discovery failed.
    #[error("local network discovery failed: {0}")]
    Failed(String),
}

/// The longest a browse may last.
pub const MAX_TIMEOUT: Duration = Duration::from_secs(30);

/// The most instances one browse takes: a network that answers with more (a device that floods
/// it) gets the first ones only.
pub const MAX_SERVICES: usize = 64;

/// Asks the local network for instances of `service_type` (`"_http._tcp"`; a trailing `.local.`
/// is accepted) for `timeout` (at most [`MAX_TIMEOUT`]) and returns those that answered and
/// resolved, sorted by name.
pub fn browse(service_type: &str, timeout: Duration) -> Result<Vec<Service>, MdnsError> {
    let service_type = service_type_of(service_type)?;
    let mut found = sys::browse(&service_type, timeout.min(MAX_TIMEOUT))?;
    for service in &mut found {
        tidy_addresses(&mut service.addresses);
    }
    found.sort_by(|a, b| a.name.cmp(&b.name).then(a.host.cmp(&b.host)));
    found.dedup_by(|a, b| a.name == b.name && a.host == b.host && a.port == b.port);
    Ok(found)
}

/// `_name._tcp` from what a caller wrote, or why it is no service type (RFC 6763 §7: a name of
/// 1 to 15 letters, digits and hyphens, then the protocol).
fn service_type_of(raw: &str) -> Result<String, MdnsError> {
    let trimmed = raw.trim().trim_end_matches('.');
    let trimmed = trimmed.strip_suffix(".local").unwrap_or(trimmed);
    let invalid = || MdnsError::InvalidType(raw.to_owned());
    let (name, protocol) = trimmed.split_once('.').ok_or_else(invalid)?;
    let name = name.strip_prefix('_').ok_or_else(invalid)?;
    let valid_name = (1..=15).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-');
    if !valid_name || !matches!(protocol, "_tcp" | "_udp") {
        return Err(invalid());
    }
    Ok(format!("_{}.{protocol}", name.to_ascii_lowercase()))
}

/// IPv4 before IPv6, each address once, without link-local IPv6.
fn tidy_addresses(addresses: &mut Vec<String>) {
    addresses.retain(|address| !address.to_ascii_lowercase().starts_with("fe80:"));
    addresses.sort_by_key(|address| (address.contains(':'), address.clone()));
    addresses.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_service_type_with_or_without_its_domain() {
        for raw in [
            "_eta._tcp",
            "_eta._tcp.",
            "_eta._tcp.local.",
            " _ETA._tcp.local ",
        ] {
            assert_eq!(service_type_of(raw), Ok("_eta._tcp".to_owned()), "{raw}");
        }
        assert_eq!(service_type_of("_raop._udp"), Ok("_raop._udp".to_owned()));
    }

    #[test]
    fn refuses_what_is_no_service_type() {
        for raw in [
            "",
            "eta._tcp",
            "_eta",
            "_eta._sctp",
            "_._tcp",
            "_-eta._tcp",
            "_a-name-too-long-x._tcp",
            "_eta tcp._tcp",
            "_eta._tcp.example.com",
        ] {
            assert_eq!(
                service_type_of(raw),
                Err(MdnsError::InvalidType(raw.to_owned())),
                "{raw}"
            );
        }
    }

    #[test]
    fn lists_ipv4_first_each_address_once_and_no_link_local() {
        let mut addresses = vec![
            "2001:db8::1".to_owned(),
            "fe80::1".to_owned(),
            "192.168.1.3".to_owned(),
            "10.0.0.2".to_owned(),
            "192.168.1.3".to_owned(),
        ];
        tidy_addresses(&mut addresses);
        assert_eq!(addresses, ["10.0.0.2", "192.168.1.3", "2001:db8::1"]);
    }
}
