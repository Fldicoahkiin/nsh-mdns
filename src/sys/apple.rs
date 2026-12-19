//! macOS and iOS: the system's DNS-SD (Bonjour) daemon, through `dns_sd.h` in libSystem.
//!
//! A browse finds instances (`DNSServiceBrowse`), each instance is resolved to its host, port and
//! TXT record (`DNSServiceResolve`), and the host to its addresses (`DNSServiceGetAddrInfo`).
//! Each call answers through a callback when its socket is read (`DNSServiceProcessResult`),
//! which this file waits for with `poll` until the browse's deadline. The instances resolve a few
//! at a time, on threads of their own.

use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::ptr;
use std::time::{Duration, Instant};

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{MAX_SERVICES, MdnsError, Service};

type DnsServiceRef = *mut c_void;
type DnsServiceFlags = u32;
type DnsServiceErrorType = i32;

const FLAGS_MORE_COMING: DnsServiceFlags = 0x1;
const FLAGS_ADD: DnsServiceFlags = 0x2;
const PROTOCOL_IPV4: u32 = 0x01;
const PROTOCOL_IPV6: u32 = 0x02;
const ERR_POLICY_DENIED: DnsServiceErrorType = -65570;
const ERR_NO_AUTH: DnsServiceErrorType = -65555;

/// The longest one instance's resolve, or its host's addresses, is waited for.
const STEP: Duration = Duration::from_secs(2);
/// How many instances resolve at once.
const RESOLVERS: usize = 8;

type BrowseReply = extern "C" fn(
    DnsServiceRef,
    DnsServiceFlags,
    u32,
    DnsServiceErrorType,
    *const c_char,
    *const c_char,
    *const c_char,
    *mut c_void,
);
type ResolveReply = extern "C" fn(
    DnsServiceRef,
    DnsServiceFlags,
    u32,
    DnsServiceErrorType,
    *const c_char,
    *const c_char,
    u16,
    u16,
    *const u8,
    *mut c_void,
);
type AddrInfoReply = extern "C" fn(
    DnsServiceRef,
    DnsServiceFlags,
    u32,
    DnsServiceErrorType,
    *const c_char,
    *const libc::sockaddr,
    u32,
    *mut c_void,
);

unsafe extern "C" {
    fn DNSServiceBrowse(
        sd_ref: *mut DnsServiceRef,
        flags: DnsServiceFlags,
        interface_index: u32,
        regtype: *const c_char,
        domain: *const c_char,
        callback: BrowseReply,
        context: *mut c_void,
    ) -> DnsServiceErrorType;
    fn DNSServiceResolve(
        sd_ref: *mut DnsServiceRef,
        flags: DnsServiceFlags,
        interface_index: u32,
        name: *const c_char,
        regtype: *const c_char,
        domain: *const c_char,
        callback: ResolveReply,
        context: *mut c_void,
    ) -> DnsServiceErrorType;
    fn DNSServiceGetAddrInfo(
        sd_ref: *mut DnsServiceRef,
        flags: DnsServiceFlags,
        interface_index: u32,
        protocol: u32,
        hostname: *const c_char,
        callback: AddrInfoReply,
        context: *mut c_void,
    ) -> DnsServiceErrorType;
    fn DNSServiceRefSockFD(sd_ref: DnsServiceRef) -> c_int;
    fn DNSServiceProcessResult(sd_ref: DnsServiceRef) -> DnsServiceErrorType;
    fn DNSServiceRefDeallocate(sd_ref: DnsServiceRef);
    fn TXTRecordGetCount(txt_len: u16, txt_record: *const c_void) -> u16;
    fn TXTRecordGetItemAtIndex(
        txt_len: u16,
        txt_record: *const c_void,
        item_index: u16,
        key_buf_len: u16,
        key: *mut c_char,
        value_len: *mut u8,
        value: *mut *const c_void,
    ) -> DnsServiceErrorType;
}

fn error_of(code: DnsServiceErrorType) -> MdnsError {
    match code {
        ERR_POLICY_DENIED | ERR_NO_AUTH => MdnsError::Denied,
        code => MdnsError::Failed(format!("DNS-SD error {code}")),
    }
}

/// A started DNS-SD operation, ended when dropped.
struct Operation(DnsServiceRef);

impl Operation {
    /// Reads the operation's answers, each through its callback, until `done` says so or
    /// `deadline` passes.
    fn run(&self, deadline: Instant, done: impl Fn() -> bool) -> Result<(), MdnsError> {
        // SAFETY: `self.0` is a live reference made by one of the `DNSService*` calls.
        let fd = unsafe { DNSServiceRefSockFD(self.0) };
        if fd < 0 {
            return Err(MdnsError::Failed("DNS-SD gave no socket".to_owned()));
        }
        while !done() {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let mut poll = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let millis = c_int::try_from(left.as_millis().max(1)).unwrap_or(c_int::MAX);
            // SAFETY: one valid `pollfd` for the length 1 given.
            match unsafe { libc::poll(&mut poll, 1, millis) } {
                0 => break,
                ready if ready > 0 => {
                    // SAFETY: as above; the callback's context outlives this call.
                    let code = unsafe { DNSServiceProcessResult(self.0) };
                    if code != 0 {
                        return Err(error_of(code));
                    }
                }
                _ if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted => {}
                _ => {
                    return Err(MdnsError::Failed(
                        std::io::Error::last_os_error().to_string(),
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        // SAFETY: made by a `DNSService*` call that succeeded, deallocated once.
        unsafe { DNSServiceRefDeallocate(self.0) }
    }
}

fn started(code: DnsServiceErrorType, sd_ref: DnsServiceRef) -> Result<Operation, MdnsError> {
    if code == 0 {
        Ok(Operation(sd_ref))
    } else {
        Err(error_of(code))
    }
}

/// # Safety
/// `text` is null or a NUL-terminated string.
unsafe fn string_of(text: *const c_char) -> Option<String> {
    // SAFETY: the caller's guarantee.
    (!text.is_null()).then(|| {
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    })
}

struct Instance {
    name: String,
    regtype: String,
    domain: String,
    interface: u32,
}

#[derive(Default)]
struct Browsed {
    instances: Vec<Instance>,
    error: Option<DnsServiceErrorType>,
}

extern "C" fn on_browse(
    _: DnsServiceRef,
    flags: DnsServiceFlags,
    interface: u32,
    error: DnsServiceErrorType,
    name: *const c_char,
    regtype: *const c_char,
    domain: *const c_char,
    context: *mut c_void,
) {
    // SAFETY: the context is the `Browsed` that `browse` keeps alive while it reads answers.
    let browsed = unsafe { &mut *context.cast::<Browsed>() };
    if error != 0 {
        browsed.error = Some(error);
        return;
    }
    if flags & FLAGS_ADD == 0 {
        return;
    }
    // SAFETY: DNS-SD passes NUL-terminated strings.
    let (Some(name), Some(regtype), Some(domain)) = (
        unsafe { string_of(name) },
        unsafe { string_of(regtype) },
        unsafe { string_of(domain) },
    ) else {
        return;
    };
    if browsed.instances.len() < MAX_SERVICES
        && !browsed
            .instances
            .iter()
            .any(|known| known.name == name && known.domain == domain)
    {
        browsed.instances.push(Instance {
            name,
            regtype,
            domain,
            interface,
        });
    }
}

#[derive(Default)]
struct Resolved {
    host: Option<String>,
    port: u16,
    txt: BTreeMap<String, String>,
    error: Option<DnsServiceErrorType>,
}

extern "C" fn on_resolve(
    _: DnsServiceRef,
    _: DnsServiceFlags,
    _: u32,
    error: DnsServiceErrorType,
    _: *const c_char,
    host: *const c_char,
    port: u16,
    txt_len: u16,
    txt: *const u8,
    context: *mut c_void,
) {
    // SAFETY: the context is the `Resolved` that `resolve` keeps alive while it reads answers.
    let resolved = unsafe { &mut *context.cast::<Resolved>() };
    if error != 0 {
        resolved.error = Some(error);
        return;
    }
    // SAFETY: DNS-SD passes a NUL-terminated host and `txt_len` bytes of TXT record.
    resolved.host = unsafe { string_of(host) };
    resolved.port = u16::from_be(port);
    resolved.txt = unsafe { txt_entries(txt_len, txt) };
}

/// # Safety
/// `txt` points at `len` bytes of a TXT record.
unsafe fn txt_entries(len: u16, txt: *const u8) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    let record = txt.cast::<c_void>();
    // SAFETY: the caller's guarantee.
    for index in 0..unsafe { TXTRecordGetCount(len, record) } {
        let mut key = [0 as c_char; 256];
        let mut value_len = 0u8;
        let mut value: *const c_void = ptr::null();
        // SAFETY: a 256-byte key buffer, as the call's length says.
        let code = unsafe {
            TXTRecordGetItemAtIndex(
                len,
                record,
                index,
                256,
                key.as_mut_ptr(),
                &mut value_len,
                &mut value,
            )
        };
        if code != 0 {
            continue;
        }
        // SAFETY: the call wrote a NUL-terminated key, and `value_len` bytes at `value` (or none).
        let key = unsafe { CStr::from_ptr(key.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let value = if value.is_null() {
            String::new()
        } else {
            let bytes =
                unsafe { std::slice::from_raw_parts(value.cast::<u8>(), usize::from(value_len)) };
            String::from_utf8_lossy(bytes).into_owned()
        };
        if !key.is_empty() {
            entries.insert(key, value);
        }
    }
    entries
}

#[derive(Default)]
struct Addresses {
    found: Vec<String>,
    settled: bool,
    error: Option<DnsServiceErrorType>,
}

extern "C" fn on_address(
    _: DnsServiceRef,
    flags: DnsServiceFlags,
    _: u32,
    error: DnsServiceErrorType,
    _: *const c_char,
    address: *const libc::sockaddr,
    _: u32,
    context: *mut c_void,
) {
    // SAFETY: the context is the `Addresses` that `addresses` keeps alive while it reads answers.
    let addresses = unsafe { &mut *context.cast::<Addresses>() };
    if error != 0 {
        addresses.error = Some(error);
        addresses.settled = true;
        return;
    }
    if flags & FLAGS_ADD != 0 && !address.is_null() {
        // SAFETY: DNS-SD passes a `sockaddr_in` or `sockaddr_in6`, as its family says.
        let text = unsafe {
            match i32::from((*address).sa_family) {
                libc::AF_INET => {
                    let ipv4 = &*address.cast::<libc::sockaddr_in>();
                    Some(Ipv4Addr::from(u32::from_be(ipv4.sin_addr.s_addr)).to_string())
                }
                libc::AF_INET6 => {
                    let ipv6 = &*address.cast::<libc::sockaddr_in6>();
                    Some(Ipv6Addr::from(ipv6.sin6_addr.s6_addr).to_string())
                }
                _ => None,
            }
        };
        addresses.found.extend(text);
    }
    if flags & FLAGS_MORE_COMING == 0 && !addresses.found.is_empty() {
        addresses.settled = true;
    }
}

pub fn browse(service_type: &str, timeout: Duration) -> Result<Vec<Service>, MdnsError> {
    let start = Instant::now();
    let deadline = start + timeout;
    let regtype =
        CString::new(service_type).map_err(|_| MdnsError::InvalidType(service_type.to_owned()))?;
    let local = c"local.";

    // Half the time listens for instances; the rest resolves them.
    let mut browsed = Browsed::default();
    // Read and written only through this pointer while the operation runs: the callback writes
    // through it too.
    let state = &raw mut browsed;
    let mut sd_ref: DnsServiceRef = ptr::null_mut();
    // SAFETY: valid strings and an out pointer; `browsed` outlives the operation.
    let code = unsafe {
        DNSServiceBrowse(
            &mut sd_ref,
            0,
            0,
            regtype.as_ptr(),
            local.as_ptr(),
            on_browse,
            state.cast(),
        )
    };
    {
        let operation = started(code, sd_ref)?;
        // SAFETY: `state` points at `browsed`, alive for the whole block.
        operation.run(start + timeout / 2, || unsafe { (*state).error.is_some() })?;
    }
    if let Some(code) = browsed.error {
        return Err(error_of(code));
    }

    let resolved = resolve_all(&browsed.instances, deadline);
    let mut found = Vec::new();
    for service in resolved {
        if let Some(service) = service? {
            found.push(service);
        }
    }
    Ok(found)
}

/// Resolves the instances on a few threads at once, each taking the next instance left: one
/// that no longer answers (a stale record the daemon still holds) waits out its own time without
/// holding up the others. Where no thread can be started, this thread resolves them.
fn resolve_all(
    instances: &[Instance],
    deadline: Instant,
) -> Vec<Result<Option<Service>, MdnsError>> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(instances.len()));
    let work = || {
        while let Some(instance) = instances.get(next.fetch_add(1, Ordering::Relaxed)) {
            let result = resolve(instance, deadline);
            results
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(result);
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..RESOLVERS.min(instances.len()) {
            if std::thread::Builder::new()
                .spawn_scoped(scope, work)
                .is_err()
            {
                break;
            }
        }
        // Takes what no thread took: all of them when none could start.
        work();
    });
    results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn resolve(instance: &Instance, deadline: Instant) -> Result<Option<Service>, MdnsError> {
    let (Ok(name), Ok(regtype), Ok(domain)) = (
        CString::new(instance.name.as_str()),
        CString::new(instance.regtype.as_str()),
        CString::new(instance.domain.as_str()),
    ) else {
        return Ok(None);
    };
    let mut resolved = Resolved::default();
    let state = &raw mut resolved;
    let mut sd_ref: DnsServiceRef = ptr::null_mut();
    // SAFETY: valid strings and an out pointer; `resolved` outlives the operation.
    let code = unsafe {
        DNSServiceResolve(
            &mut sd_ref,
            0,
            instance.interface,
            name.as_ptr(),
            regtype.as_ptr(),
            domain.as_ptr(),
            on_resolve,
            state.cast(),
        )
    };
    {
        let operation = started(code, sd_ref)?;
        // SAFETY: `state` points at `resolved`, alive for the whole block.
        operation.run(deadline.min(Instant::now() + STEP), || unsafe {
            (*state).host.is_some() || (*state).error.is_some()
        })?;
    }
    if resolved.error == Some(ERR_POLICY_DENIED) {
        return Err(MdnsError::Denied);
    }
    let Some(host) = resolved.host.take() else {
        return Ok(None);
    };
    let addresses = addresses(&host, instance.interface, deadline)?;
    Ok(Some(Service {
        name: instance.name.clone(),
        host,
        port: resolved.port,
        addresses,
        txt: resolved.txt,
    }))
}

fn addresses(host: &str, interface: u32, deadline: Instant) -> Result<Vec<String>, MdnsError> {
    let Ok(hostname) = CString::new(host) else {
        return Ok(Vec::new());
    };
    let mut addresses = Addresses::default();
    let state = &raw mut addresses;
    let mut sd_ref: DnsServiceRef = ptr::null_mut();
    // SAFETY: a valid string and an out pointer; `addresses` outlives the operation.
    let code = unsafe {
        DNSServiceGetAddrInfo(
            &mut sd_ref,
            0,
            interface,
            PROTOCOL_IPV4 | PROTOCOL_IPV6,
            hostname.as_ptr(),
            on_address,
            state.cast(),
        )
    };
    {
        let operation = started(code, sd_ref)?;
        // SAFETY: `state` points at `addresses`, alive for the whole block.
        operation.run(deadline.min(Instant::now() + STEP), || unsafe {
            (*state).settled
        })?;
    }
    if addresses.error == Some(ERR_POLICY_DENIED) {
        return Err(MdnsError::Denied);
    }
    Ok(addresses.found)
}
