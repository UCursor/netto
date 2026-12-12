//! Netto Core — fast native Rust engine for bangs, tracker/URL privacy filtering,
//! and OLED design tokens. Designed for zero-dependency embedding into Chromium via
//! `build/rust` (`rust_static_library` + `cxx` FFI) as well as standalone Rust tooling.

pub mod bangs;
pub mod oled;
pub mod privacy;

pub use bangs::{BangMatch, resolve_bang};
pub use oled::{OledPalette, contrast_ratio};
pub use privacy::{PrivacyFilter, strip_tracking_params};
