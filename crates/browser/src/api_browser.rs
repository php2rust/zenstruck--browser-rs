//! Upstream: zenstruck/browser src/Browser/ApiBrowser.php src/Browser/Internal/ApiMethods.php

use php2rs_compatibility_tools::value::Value;

use crate::core::Core;
use crate::{Browser, HttpOptions, Json, Result};

/// The requests and the assertions of a browser for an API.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
pub trait ApiMethods: Browser {
    /// Sets the options that each request has.
    #[must_use]
    fn set_default_http_options(self, options: impl Into<HttpOptions>) -> Self {
        self.core().set_default_http_options(options);

        self
    }

    /// Makes a request.
    fn request(self, method: &str, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        self.core().request(method, url, options)?;

        Ok(self)
    }

    /// Makes a `GET` request.
    fn get(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        self.request("GET", url, options)
    }

    /// Makes a `POST` request.
    fn post(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        self.request("POST", url, options)
    }

    /// Makes a `PUT` request.
    fn put(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        self.request("PUT", url, options)
    }

    /// Makes a `PATCH` request.
    fn patch(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        self.request("PATCH", url, options)
    }

    /// Makes a `DELETE` request.
    fn delete(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        self.request("DELETE", url, options)
    }

    /// The response is JSON.
    fn assert_json(self) -> Result<Self> {
        self.assert_content_type("json")
    }

    /// The response is XML.
    fn assert_xml(self) -> Result<Self> {
        self.assert_content_type("xml")
    }

    /// The response is JSON whose value for `expression` is `expected`.
    fn assert_json_matches(self, expression: &str, expected: impl Into<Value>) -> Result<Self> {
        json(&self)?.assert_matches(expression, expected)?;

        Ok(self)
    }

    /// The JSON document of the response.
    fn json(&self) -> Result<Json> {
        json(self)
    }
}

pub fn json(browser: &impl Browser) -> Result<Json> {
    browser.clone().assert_content_type("json")?;

    browser.session().json(&browser.core().globals())
}

/// A browser for the API of an application.
#[derive(Clone, Debug)]
pub struct ApiBrowser {
    core: Core,
}

impl ApiBrowser {
    pub(crate) const fn from_core(core: Core) -> Self {
        Self { core }
    }
}

impl Browser for ApiBrowser {
    fn core(&self) -> &Core {
        &self.core
    }
}

impl ApiMethods for ApiBrowser {}
