//! A service published on this machine is found by `browse`, with its port and TXT record.
//!
//! It goes through the machine's real network stack (multicast on its interfaces), which a
//! sandbox or a CI runner may not allow, so it runs on request:
//! `cargo test -- --include-ignored`.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "android",
    all(target_os = "linux", not(target_env = "ohos"))
))]

use std::time::Duration;

const TYPE: &str = "_nshmdnstest._tcp";
const PORT: u16 = 47_812;

/// Publishes the test service until the returned value is dropped.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn publish(name: &str) -> impl Sized {
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let child = std::process::Command::new("dns-sd")
        .args([
            "-R",
            name,
            TYPE,
            "local",
            &PORT.to_string(),
            "hostId=h1",
            "flag",
        ])
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("dns-sd -R");
    Child(child)
}

/// Publishes the test service until the returned value is dropped.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn publish(name: &str) -> impl Sized {
    struct Daemon(mdns_sd::ServiceDaemon);
    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.0.shutdown();
        }
    }
    let daemon = mdns_sd::ServiceDaemon::new().expect("daemon");
    let host = format!("{}.local.", name.replace(' ', "-"));
    let service = mdns_sd::ServiceInfo::new(
        &format!("{TYPE}.local."),
        name,
        &host,
        "",
        PORT,
        &[("hostId", "h1"), ("flag", "")][..],
    )
    .expect("service")
    .enable_addr_auto();
    daemon.register(service).expect("register");
    Daemon(daemon)
}

#[test]
#[ignore = "needs multicast on this machine's network"]
fn finds_a_service_published_on_this_machine() {
    let name = format!("nsh-mdns test {}", std::process::id());
    let _published = publish(&name);
    std::thread::sleep(Duration::from_millis(500));

    let found = nsh_mdns::browse(TYPE, Duration::from_secs(4)).expect("browse");
    let service = found
        .iter()
        .find(|service| service.name == name)
        .unwrap_or_else(|| panic!("{name:?} not among {found:?}"));
    assert_eq!(service.port, PORT);
    assert_eq!(service.txt.get("hostId").map(String::as_str), Some("h1"));
    assert_eq!(service.txt.get("flag").map(String::as_str), Some(""));
    assert!(!service.addresses.is_empty(), "{service:?}");
}

#[test]
fn refuses_a_service_type_that_is_none() {
    assert!(matches!(
        nsh_mdns::browse("http", Duration::from_millis(10)),
        Err(nsh_mdns::MdnsError::InvalidType(_))
    ));
}
