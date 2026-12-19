//! Windows, Linux and Android: mDNS queries of this process's own, with `mdns-sd`.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};

use crate::{MAX_SERVICES, MdnsError, Service};

pub fn browse(service_type: &str, timeout: Duration) -> Result<Vec<Service>, MdnsError> {
    // Android drops multicast packets for an app that holds no multicast lock.
    #[cfg(target_os = "android")]
    let _lock = super::android::MulticastLock::acquire()?;

    let failed = |error: mdns_sd::Error| MdnsError::Failed(error.to_string());
    let daemon = ServiceDaemon::new().map_err(failed)?;
    let events = daemon
        .browse(&format!("{service_type}.local."))
        .map_err(failed)?;
    let deadline = Instant::now() + timeout;
    // By instance: a service answers again when it changes, and an answer of one already found
    // replaces it rather than taking another of the `MAX_SERVICES` places.
    let mut found: BTreeMap<String, Service> = BTreeMap::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match events.recv_timeout(left) {
            Ok(ServiceEvent::ServiceResolved(service)) if service.is_valid() => {
                if found.len() >= MAX_SERVICES && !found.contains_key(&service.fullname) {
                    continue;
                }
                found.insert(
                    service.fullname.clone(),
                    Service {
                        name: mdns_sd::instance_name_unescaped(&service.fullname),
                        host: service.host.clone(),
                        port: service.port,
                        addresses: service
                            .addresses
                            .iter()
                            .map(|address| address.to_ip_addr().to_string())
                            .collect(),
                        txt: service
                            .txt_properties
                            .iter()
                            .map(|entry| (entry.key().to_owned(), entry.val_str().to_owned()))
                            .collect(),
                    },
                );
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    // The answer does not wait for the daemon's thread to finish.
    let _ = daemon.shutdown();
    Ok(found.into_values().collect())
}
