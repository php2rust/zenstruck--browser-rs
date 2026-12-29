//! A browser that controls a real browser with [Playwright](playwright_rs).
//!
//! The kernel gives the responses, without a server: Playwright gives each
//! request of the page to the thread of the test, and the kernel handles it
//! there while the thread waits for the page.
//!
//! Upstream: none

mod browser;
mod cookies;
mod driver;
mod error;
mod kernel;
mod options;
mod page;
mod runtime;

pub use browser::PlaywrightBrowser;
pub use driver::PlaywrightDriver;
pub(crate) use error::PLAYWRIGHT_PARENTS;
pub use options::{Assets, BrowserType, PlaywrightOptions};
pub(crate) use page::Page;
