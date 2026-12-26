//! The parts for test cases: the browsers of a test, and the files that a
//! failed test saves.
//!
//! Upstream: none

mod browser_extension;
mod has_browser;

pub(crate) use browser_extension::register_browser;
pub use browser_extension::{BrowserExtension, RegisteredBrowser};
pub use has_browser::HasBrowser;
