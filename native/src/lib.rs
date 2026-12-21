//! Static DOM runtime for Sprig Native.
#[cfg(feature = "reactive")]
pub mod component;
mod dom;
#[cfg(any(feature = "text-input", target_os = "linux"))]
mod edit;
#[cfg(feature = "forms")]
pub mod forms;
pub use dom::*;
#[cfg(windows)]
pub mod graphics;
#[cfg(windows)]
pub mod host;
pub mod style;
#[cfg(windows)]
pub mod viewer;

#[cfg(all(windows, not(feature = "live")))]
pub mod compact;

#[cfg(all(windows, feature = "gpu3d"))]
pub mod gpu;

#[cfg(all(windows, feature = "animation", feature = "reactive"))]
pub mod motion;

#[cfg(all(windows, feature = "transforms"))]
pub mod transform;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{run_linux, viewer};

#[cfg(windows)]
pub use windows::{Win32::Foundation::E_INVALIDARG as MISSING_VIEW, core::Result as AppResult};
