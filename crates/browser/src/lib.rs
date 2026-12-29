//! Port of zenstruck/browser: a fluent interface to test the pages and the
//! API of a Symfony application, through its kernel.
//!
//! zenstruck/browser source copyright (c) Kevin Bond; distributed under MIT.
//!
//! Upstream: none

mod api_browser;
mod argument;
pub mod assert;
mod browser;
mod class;
mod component;
mod cookie_jar;
mod core;
mod error;
mod htmlable;
mod http_options;
pub mod jmespath;
mod json;
pub mod json_schema;
mod kernel_browser;
pub mod mink;
#[cfg(feature = "playwright")]
pub mod playwright;
mod same_url_assertion;
pub mod session;
pub mod test;

pub use core::Core;

pub use api_browser::{ApiBrowser, ApiMethods};
pub use argument::{Argument, Callback, Collected, New, Outcome};
pub use browser::{Browser, UserIdentifier};
#[cfg(feature = "playwright")]
pub use class::PLAYWRIGHT_BROWSER;
pub use class::{API_BROWSER, BROWSER, ClassKind, HTML_BROWSER, KERNEL_BROWSER, declare_class};
pub use component::Component;
pub use cookie_jar::CookieJar;
pub use error::Result;
pub use htmlable::Htmlable;
pub use http_options::HttpOptions;
pub use json::Json;
pub use kernel_browser::{HtmlBrowser, KernelBrowser, KernelBrowserMethods};
#[cfg(feature = "playwright")]
pub use playwright::PlaywrightBrowser;
pub use session::Session;
