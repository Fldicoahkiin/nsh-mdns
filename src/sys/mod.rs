//! One way to browse per platform (see the crate's table).

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use apple::browse;

#[cfg(any(
    target_os = "windows",
    target_os = "android",
    all(target_os = "linux", not(target_env = "ohos"))
))]
mod multicast;
#[cfg(any(
    target_os = "windows",
    target_os = "android",
    all(target_os = "linux", not(target_env = "ohos"))
))]
pub use multicast::browse;

#[cfg(target_os = "android")]
mod android;

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "android",
    all(target_os = "linux", not(target_env = "ohos"))
)))]
pub fn browse(
    _service_type: &str,
    _timeout: std::time::Duration,
) -> Result<Vec<crate::Service>, crate::MdnsError> {
    Err(crate::MdnsError::Unsupported)
}
