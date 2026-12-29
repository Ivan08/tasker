//! Tasker — Linux process, device and socket monitoring.
#[cfg(not(target_os = "linux"))]
compile_error!("Tasker requires Linux.");
pub mod lang;
pub mod linux;
pub mod view;
