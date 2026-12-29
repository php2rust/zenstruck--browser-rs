//! Upstream: zenstruck/browser src/Browser/KernelBrowser.php src/Browser/HtmlBrowser.php

use php2rs_compatibility_tools::value::Value;

use crate::api_browser::json;
use crate::class::KERNEL_BROWSER;
use crate::core::{Core, deprecated};
use crate::{Browser, Htmlable, HttpOptions, Json, Result};

pub fn deprecated_method(method: &str) {
    deprecated(&format!(
        "{KERNEL_BROWSER}::{method}() is deprecated, use ->api()->{method}() instead."
    ));
}

/// The methods for an API that a browser for pages still has.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
pub trait KernelBrowserMethods: Htmlable {
    /// Sets the options that each request of the API has.
    #[deprecated(since = "1.16.0", note = "use `.api()?.set_default_http_options()`")]
    #[must_use]
    fn set_default_http_options(self, options: impl Into<HttpOptions>) -> Self {
        deprecated_method("setDefaultHttpOptions");
        let options = options.into();
        if let Some(api) = self.core().existing_api() {
            api.set_default_http_options(options.clone());
        }
        self.core().set_default_http_options(options);

        self
    }

    /// Makes a request.
    #[deprecated(since = "1.16.0", note = "use `.api()?.request()`")]
    fn request(self, method: &str, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        deprecated_method("request");
        self.core().request(method, url, options)?;

        Ok(self)
    }

    /// Makes a `GET` request.
    #[deprecated(since = "1.16.0", note = "use `.api()?.get()`")]
    fn get(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        deprecated_method("get");
        self.core().request("GET", url, options)?;

        Ok(self)
    }

    /// Makes a `POST` request.
    #[deprecated(since = "1.16.0", note = "use `.api()?.post()`")]
    fn post(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        deprecated_method("post");
        self.core().request("POST", url, options)?;

        Ok(self)
    }

    /// Makes a `PUT` request.
    #[deprecated(since = "1.16.0", note = "use `.api()?.put()`")]
    fn put(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        deprecated_method("put");
        self.core().request("PUT", url, options)?;

        Ok(self)
    }

    /// Makes a `PATCH` request.
    #[deprecated(since = "1.16.0", note = "use `.api()?.patch()`")]
    fn patch(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        deprecated_method("patch");
        self.core().request("PATCH", url, options)?;

        Ok(self)
    }

    /// Makes a `DELETE` request.
    #[deprecated(since = "1.16.0", note = "use `.api()?.delete()`")]
    fn delete(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        deprecated_method("delete");
        self.core().request("DELETE", url, options)?;

        Ok(self)
    }

    /// The response is JSON.
    #[deprecated(since = "1.16.0", note = "use `.api()?.assert_json()`")]
    fn assert_json(self) -> Result<Self> {
        deprecated_method("assertJson");
        self.assert_content_type("json")
    }

    /// The response is XML.
    #[deprecated(since = "1.16.0", note = "use `.api()?.assert_xml()`")]
    fn assert_xml(self) -> Result<Self> {
        deprecated_method("assertXml");
        self.assert_content_type("xml")
    }

    /// The response is JSON whose value for `expression` is `expected`.
    #[deprecated(since = "1.16.0", note = "use `.api()?.assert_json_matches()`")]
    fn assert_json_matches(self, expression: &str, expected: impl Into<Value>) -> Result<Self> {
        deprecated_method("assertJsonMatches");
        json(&self)?.assert_matches(expression, expected)?;

        Ok(self)
    }

    /// The JSON document of the response.
    #[deprecated(since = "1.16.0", note = "use `.api()?.json()`")]
    fn json(&self) -> Result<Json> {
        deprecated_method("json");
        json(self)
    }
}

/// A browser for the pages of an application.
///
/// It is also the type of an [`HtmlBrowser`]: `browser.class()` gives the
/// PHP class.
#[derive(Clone, Debug)]
pub struct KernelBrowser {
    core: Core,
}

/// The class of [`KernelBrowser`] that the test cases use.
pub type HtmlBrowser = KernelBrowser;

impl KernelBrowser {
    pub(crate) const fn from_core(core: Core) -> Self {
        Self { core }
    }
}

impl From<Core> for KernelBrowser {
    fn from(core: Core) -> Self {
        Self { core }
    }
}

impl Browser for KernelBrowser {
    fn core(&self) -> &Core {
        &self.core
    }
}

impl Htmlable for KernelBrowser {}

impl KernelBrowserMethods for KernelBrowser {}
