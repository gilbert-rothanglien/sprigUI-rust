//! Static DOM runtime for Sprig Native.
mod dom;
pub use dom::*;
pub mod graphics;
pub mod host;
pub mod style;
pub mod viewer;

#[cfg(not(feature = "live"))]
pub mod compact;
