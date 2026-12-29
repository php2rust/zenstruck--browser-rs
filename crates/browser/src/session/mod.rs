//! Upstream: zenstruck/browser src/Browser/Session.php
//! Upstream: behat/mink src/Session.php

#![expect(
    clippy::disallowed_types,
    clippy::literal_string_with_formatting_args,
    reason = "the elements of the page share the driver; the messages have placeholders"
)]

mod assert;
mod browser_kit_driver;
mod driver;
mod exception_page;

use std::fmt::Write as _;
use std::process;
use std::sync::Arc;

pub use assert::Assert;
pub use browser_kit_driver::BrowserKitDriver;
use driver::eventually;
pub use driver::{Driver, Requests, SharedDriver};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value};
use symfony_dom_crawler::Crawler;
use symfony_dotenv::Globals;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_var_dumper::var_dumper;

use crate::assert::{ExpectedException, context, fail};
use crate::error::{dom_crawler, is_a, runtime};
use crate::mink::{DRIVER_EXCEPTION, DocumentElement, driver as driver_exception};
use crate::{HttpOptions, Json, Result};

/// The requests and the responses of a browser.
///
/// Each method gives an error with the failure when there is no response, or
/// when the response is the page of an exception and the method needs another.
#[derive(Clone, Debug)]
pub struct Session {
    driver: SharedDriver,
}

/// `Session::varDump($what)`: gives `what` to the handler of the var dumper.
///
/// # Errors
///
/// What the handler throws.
pub fn var_dump(what: &Value) -> Result<()> {
    var_dumper::dump(what, None).map(drop)
}

#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
impl Session {
    /// `new Session($driver)`.
    #[must_use]
    pub fn new(driver: impl Driver + 'static) -> Self {
        Self {
            driver: Arc::new(driver),
        }
    }

    /// The driver of the client.
    #[must_use]
    pub fn driver(&self) -> &dyn Driver {
        &*self.driver
    }

    /// The client that makes the requests.
    #[must_use]
    pub fn client(&self) -> &SharedClient {
        self.driver.client()
    }

    /// What `action` gives: again while it fails and the page can still
    /// change.
    pub(crate) fn eventually<T>(&self, action: impl Fn(&Self) -> Result<T>) -> Result<T> {
        eventually(self.driver(), || action(self))
    }

    /// The assertions about the page.
    pub fn assert(&self) -> Result<Assert> {
        self.ensure_no_exception()?;

        Ok(Assert::new(self.clone()))
    }

    /// The page.
    pub fn page(&self) -> Result<DocumentElement> {
        self.ensure_no_exception()?;

        Ok(self.get_page())
    }

    /// The status code of the response, also of an exception.
    pub fn status_code(&self) -> Result<i64> {
        self.ensure_response_exists()?;

        self.get_status_code()
    }

    /// The crawler of the response, also of an exception.
    pub fn crawler(&self) -> Result<Crawler> {
        self.ensure_response_exists()?;

        self.driver.crawler()
    }

    /// The content of the response, also of an exception.
    pub fn content(&self) -> Result<PhpString> {
        self.ensure_response_exists()?;

        self.get_page().get_content()
    }

    /// Whether the response is a redirect.
    pub fn is_redirect(&self) -> Result<bool> {
        Ok((300..400).contains(&self.get_status_code()?))
    }

    /// The JSON document of the response.
    pub fn json(&self, globals: &Globals) -> Result<Json> {
        let content_type = self.get_response_header("content-type")?;
        if content_type.is_some_and(|content_type| content_type.contains("json")) {
            return Json::with_globals(self.page()?.get_content()?, globals);
        }

        Err(driver_exception("This is not a JSON response."))
    }

    /// Makes a request.
    pub fn request(&self, method: &str, url: &str, options: HttpOptions) -> Result<()> {
        if !self.is_started() {
            self.start();
        }

        self.driver.request(&method.to_uppercase(), url, options)
    }

    /// The next request must throw the exception.
    pub fn expect_exception(&self, expected: impl Into<ExpectedException>, message: Option<&str>) {
        self.driver
            .requests()
            .expect_exception(expected.into(), message);
    }

    /// Whether the client makes a response from an exception.
    pub fn catch_exceptions(&self, catch: bool) {
        self.driver.catch_exceptions(catch);
    }

    /// The content of the response: a JSON document is formatted. With
    /// `debug`, the URL and the headers come first.
    pub fn source(&self, debug: bool, globals: &Globals) -> Result<Vec<u8>> {
        let mut source = Vec::new();

        // We never want to prepend non-text files with metadata.
        if debug && self.is_text_content()? {
            let url = self.get_current_url()?;
            let mut text = format!("<!--\nURL: {url} ({})\n\n", self.get_status_code()?);
            for (name, values) in self.get_response_headers()?.iter() {
                let name = String::from_utf8_lossy(&name.bytes()).into_owned();
                let single = PhpArray::list([values.clone()]);
                for value in values.as_array().unwrap_or(&single).values() {
                    let value = value.to_php_string().unwrap_or_default();
                    let _ = writeln!(text, "{name}: {}", value.to_string_lossy());
                }
            }
            text.push_str("-->\n");
            source.extend_from_slice(text.as_bytes());
        }

        match self.json(globals).and_then(|json| json.pretty()) {
            Ok(json) => source.extend_from_slice(json.as_bytes()),
            Err(error) if is_a(&error, DRIVER_EXCEPTION) => {
                source.extend_from_slice(self.driver.get_content()?.as_bytes());
            }
            Err(error) => return Err(error),
        }

        Ok(source)
    }

    /// Dumps the source, or the parts of it that `selector` selects.
    pub fn dump(&self, selector: Option<&str>, globals: &Globals) -> Result<()> {
        let Some(selector) = selector.filter(|selector| !matches!(*selector, "" | "0")) else {
            return var_dump(&Value::String(self.source(true, globals)?.into()));
        };
        match self.json(globals).and_then(|json| json.search(selector)) {
            Ok(value) => return var_dump(&value),
            Err(error) if is_a(&error, DRIVER_EXCEPTION) => {}
            Err(error) => return Err(error),
        }

        let content = self.page()?.get_content()?;
        let elements = Crawler::new(Some(content.as_bytes().into()), None, None)
            .and_then(|crawler| crawler.filter(selector))
            .map_err(dom_crawler)?;
        if elements.count() == 0 {
            return Err(runtime(format!("Element \"{selector}\" not found.")));
        }
        for html in elements.each(|node, _| node.outer_html()) {
            var_dump(&Value::string(html.map_err(dom_crawler)?))?;
        }

        Ok(())
    }

    /// Ends the process with the status 1.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn exit(&self) -> ! {
        process::exit(1)
    }

    /// Whether the session made a request.
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.driver.is_started()
    }

    /// Starts the session.
    pub fn start(&self) {
        self.driver.start();
    }

    /// Ends the session: its history and its cookies are gone.
    pub fn stop(&self) {
        self.driver.stop();
    }

    /// Ends the session and starts it again.
    pub fn restart(&self) {
        self.driver.stop();
        self.driver.start();
    }

    /// Removes the history and the cookies.
    pub fn reset(&self) {
        self.driver.reset();
    }

    /// The page, without the check of [`Self::page`].
    #[must_use]
    pub fn get_page(&self) -> DocumentElement {
        DocumentElement::new(self.driver.clone())
    }

    /// Makes a `GET` request with only the headers of the session.
    pub fn visit(&self, url: &str) -> Result<()> {
        self.request("GET", url, HttpOptions::new())
    }

    /// Sets the user of the basic authentication, or removes it.
    pub fn set_basic_auth(&self, user: Option<&str>, password: &str) -> Result<()> {
        self.driver.set_basic_auth(user, password)
    }

    /// Sets a header for the next requests.
    pub fn set_request_header(&self, name: &str, value: &str) -> Result<()> {
        self.driver.set_request_header(name, value)
    }

    /// The headers of the response.
    pub fn get_response_headers(&self) -> Result<PhpArray> {
        self.driver.get_response_headers()
    }

    /// The first value of a header of the response.
    pub fn get_response_header(&self, name: &str) -> Result<Option<String>> {
        let name = name.to_ascii_lowercase();
        let headers = self.get_response_headers()?;
        let found = headers
            .iter()
            .filter(|(known, _)| known.bytes().eq_ignore_ascii_case(name.as_bytes()))
            .last();
        let value = found.map(|(_, value)| match value {
            Value::Array(values) => values.get(&Key::Int(0)).cloned().unwrap_or_default(),
            value => value.clone(),
        });

        Ok(value
            .filter(|value| !value.is_null())
            .and_then(|value| value.to_php_string())
            .map(|value| value.to_string_lossy().into_owned()))
    }

    /// Sets a cookie, or removes it.
    pub fn set_cookie(&self, name: &str, value: Option<&str>) -> Result<()> {
        self.driver.set_cookie(name, value)
    }

    /// The value of a cookie for the current URL.
    pub fn get_cookie(&self, name: &str) -> Result<Option<String>> {
        self.driver.get_cookie(name)
    }

    /// The status code, without the check of [`Self::status_code`].
    pub fn get_status_code(&self) -> Result<i64> {
        self.driver.get_status_code()
    }

    /// The URL of the last request.
    pub fn get_current_url(&self) -> Result<String> {
        self.driver.get_current_url()
    }

    /// Makes the last request again.
    pub fn reload(&self) -> Result<()> {
        self.driver.reload()
    }

    /// Goes back in the history.
    pub fn back(&self) -> Result<()> {
        self.driver.back()
    }

    /// Goes forward in the history.
    pub fn forward(&self) -> Result<()> {
        self.driver.forward()
    }

    fn ensure_response_exists(&self) -> Result<()> {
        if !self.is_started() {
            return Err(fail("A request has not yet been made.", &PhpArray::new()));
        }
        if self.driver.requests().last_threw_expected_exception() {
            return Err(fail(
                "The last request threw the expected exception: make another request before \
                 continuing.",
                &PhpArray::new(),
            ));
        }

        Ok(())
    }

    fn ensure_no_exception(&self) -> Result<()> {
        self.ensure_response_exists()?;

        // an exception page always carries an error status: this runs before every action and
        // assertion, so successful responses are never inspected
        match self.get_status_code() {
            Ok(status) if status < 400 => return Ok(()),
            Err(error) if !is_a(&error, DRIVER_EXCEPTION) => return Err(error),
            _ => {}
        }

        let crawler = self.driver.crawler()?;
        let content = self.driver.raw_content()?;
        let found = exception_page::find(&crawler, &content.to_string_lossy())?;

        found.map_or(Ok(()), |(class, message)| {
            Err(request_failure(&class, &message))
        })
    }

    fn is_text_content(&self) -> Result<bool> {
        let content_type = self
            .get_response_header("Content-Type")?
            .unwrap_or_default();

        Ok(["text/plain", "xml", "html", "json"]
            .iter()
            .any(|name| content_type.contains(name)))
    }
}

fn request_failure(class: &str, message: &str) -> Thrown {
    fail(
        "The last request threw an exception: {class} - {message}",
        &context([
            ("class", Value::string(class)),
            ("message", Value::string(message)),
        ]),
    )
}
