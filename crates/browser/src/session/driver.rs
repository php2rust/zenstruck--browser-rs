//! Upstream: zenstruck/browser src/Browser/Session/Driver.php
//! Upstream: behat/mink src/Driver/CoreDriver.php src/Driver/DriverInterface.php

#![expect(
    clippy::disallowed_types,
    reason = "the session and its elements share the driver"
)]

use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Handle, PhpArray, PhpString, Value};
use symfony_dom_crawler::Crawler;
use symfony_framework_bundle::kernel_browser::KernelBrowserMethods;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_security_core::user::UserRef;

use crate::assert::{ExpectedException, throws};
use crate::error::{browser_kit, runtime};
use crate::{CookieJar, HttpOptions, Result};

/// The driver that a session and its elements share.
pub type SharedDriver = Arc<dyn Driver>;

/// What a session does with a browser. An `xpath` names an element.
///
/// Each method gives an error when there is no page, or when the page does
/// not have the element.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
pub trait Driver: fmt::Debug + Send + Sync {
    /// The client, whose kernel makes the responses.
    fn client(&self) -> &SharedClient;

    /// What the driver knows of its requests.
    fn requests(&self) -> &Requests;

    /// The crawler of the client: that of the page.
    fn client_crawler(&self) -> Result<Crawler> {
        self.client()
            .with(|client| client.get_crawler().cloned())
            .map_err(browser_kit)
    }

    /// The crawler of the page.
    fn crawler(&self) -> Result<Crawler>;

    /// The cookies.
    fn cookie_jar(&self) -> CookieJar {
        CookieJar::new(self.client().clone())
    }

    /// Whether the client goes to the target of a redirect.
    fn follow_redirects(&self, follow: bool) {
        self.client()
            .with_mut(|client| client.follow_redirects(follow));
    }

    /// `isFollowingRedirects()`.
    fn is_following_redirects(&self) -> bool {
        self.client()
            .with(symfony_browser_kit::AbstractBrowser::is_following_redirects)
    }

    /// Goes to the target of the last redirect.
    fn follow_redirect(&self) -> Result<()> {
        self.client()
            .with_mut(|client| client.follow_redirect().map(drop))
            .map_err(browser_kit)
    }

    /// `loginUser($user, $firewallContext)`.
    fn login_user(&self, user: UserRef, firewall: &str) -> Result<()> {
        self.client()
            .with_mut(|client| client.login_user(user, firewall, PhpArray::new()))
            .map_err(browser_kit)
    }

    /// `getProfile()`.
    fn profile(&self) -> Result<Option<Value>> {
        self.client()
            .with(KernelBrowserMethods::get_profile)
            .map_err(browser_kit)
    }

    /// Makes `action` again while it fails and the page can still change. A
    /// page that cannot change by itself needs no second try.
    fn retry(&self, action: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        action()
    }

    /// `start()`.
    fn start(&self) {
        self.requests()
            .state
            .with_mut(|requests| requests.started = true);
    }

    /// `isStarted()`.
    fn is_started(&self) -> bool {
        self.requests().state.with(|requests| requests.started)
    }

    /// `stop()`.
    fn stop(&self) {
        self.reset();
        self.requests()
            .state
            .with_mut(|requests| requests.started = false);
    }

    /// `reset()`.
    fn reset(&self);

    /// `catchExceptions($catch)`.
    fn catch_exceptions(&self, catch: bool) {
        self.client()
            .with_mut(|client| client.catch_exceptions(catch));
        self.requests()
            .state
            .with_mut(|requests| requests.ignores_exceptions = !catch);
    }

    /// `request($method, $url, $options)`.
    fn request(&self, method: &str, url: &str, options: HttpOptions) -> Result<()>;

    /// `getCurrentUrl()`.
    fn get_current_url(&self) -> Result<String>;

    /// `reload()`.
    fn reload(&self) -> Result<()>;

    /// `forward()`.
    fn forward(&self) -> Result<()>;

    /// `back()`.
    fn back(&self) -> Result<()>;

    /// `setBasicAuth($user, $password)`, with no user for PHP's `false`.
    fn set_basic_auth(&self, user: Option<&str>, password: &str) -> Result<()>;

    /// `setRequestHeader($name, $value)`.
    fn set_request_header(&self, name: &str, value: &str) -> Result<()>;

    /// `getResponseHeaders()`.
    fn get_response_headers(&self) -> Result<PhpArray>;

    /// `setCookie($name, $value)`.
    fn set_cookie(&self, name: &str, value: Option<&str>) -> Result<()>;

    /// `getCookie($name)`.
    fn get_cookie(&self, name: &str) -> Result<Option<String>>;

    /// `getStatusCode()`.
    fn get_status_code(&self) -> Result<i64>;

    /// `getContent()`.
    fn get_content(&self) -> Result<PhpString>;

    /// `rawContent()`: the content that the kernel gave.
    fn raw_content(&self) -> Result<PhpString> {
        self.get_content()
    }

    /// `findElementXpaths($xpath)`: an `XPath` for each element of the page.
    fn find_element_xpaths(&self, xpath: &str) -> Result<Vec<String>>;

    /// `getTagName($xpath)`.
    fn get_tag_name(&self, xpath: &str) -> Result<String>;

    /// `getText($xpath)`.
    fn get_text(&self, xpath: &str) -> Result<String>;

    /// `getHtml($xpath)`.
    fn get_html(&self, xpath: &str) -> Result<String>;

    /// `getOuterHtml($xpath)`.
    fn get_outer_html(&self, xpath: &str) -> Result<String>;

    /// `getAttribute($xpath, $name)`.
    fn get_attribute(&self, xpath: &str, name: &str) -> Result<Option<String>>;

    /// `getValue($xpath)`.
    fn get_value(&self, xpath: &str) -> Result<Value>;

    /// `setValue($xpath, $value)`.
    fn set_value(&self, xpath: &str, value: &Value) -> Result<()>;

    /// `check($xpath)`.
    fn check(&self, xpath: &str) -> Result<()>;

    /// `uncheck($xpath)`.
    fn uncheck(&self, xpath: &str) -> Result<()>;

    /// `selectOption($xpath, $value, $multiple)`.
    fn select_option(&self, xpath: &str, value: &str, multiple: bool) -> Result<()>;

    /// `isSelected($xpath)`.
    fn is_selected(&self, xpath: &str) -> Result<bool>;

    /// `isVisible($xpath)`.
    fn is_visible(&self, xpath: &str) -> Result<bool>;

    /// `click($xpath)`.
    fn click(&self, xpath: &str) -> Result<()>;

    /// `isChecked($xpath)`.
    fn is_checked(&self, xpath: &str) -> Result<bool>;

    /// `attachFile($xpath, $path)`.
    fn attach_file(&self, xpath: &str, path: &str) -> Result<()>;

    /// `submitForm($xpath)`.
    fn submit_form(&self, xpath: &str) -> Result<()>;
}

/// The value that `action` gives before the page can no longer change.
pub fn eventually<T>(driver: &dyn Driver, mut action: impl FnMut() -> Result<T>) -> Result<T> {
    let mut value = None;
    driver.retry(&mut || {
        value = Some(action()?);

        Ok(())
    })?;

    value.ok_or_else(|| runtime("The driver did not make the action."))
}

/// What a driver knows of its requests: whether there was one, and the
/// exception that the next one must throw.
#[derive(Clone)]
pub struct Requests {
    state: Handle<State>,
}

#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "upstream's flags")]
struct State {
    started: bool,
    expected_exception: Option<(ExpectedException, Option<String>)>,
    ignores_exceptions: bool,
    threw_expected_exception: bool,
}

impl Default for Requests {
    fn default() -> Self {
        Self {
            state: Handle::new(State::default()),
        }
    }
}

impl fmt::Debug for Requests {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Requests").finish_non_exhaustive()
    }
}

impl Requests {
    /// `expectException($expectedException, $expectedMessage)`.
    pub fn expect_exception(&self, expected: ExpectedException, message: Option<&str>) {
        let message = message.map(str::to_owned);
        self.state
            .with_mut(|state| state.expected_exception = Some((expected, message)));
    }

    /// `lastRequestThrewExpectedException()`.
    #[must_use]
    pub fn last_threw_expected_exception(&self) -> bool {
        self.state.with(|state| state.threw_expected_exception)
    }

    /// There was no last request.
    pub(crate) fn reset(&self) {
        self.state
            .with_mut(|state| state.threw_expected_exception = false);
    }

    /// `wrapRequest($callback)`: makes a request, which must throw the
    /// expected exception, if there is one.
    pub(crate) fn wrap(
        &self,
        client: &SharedClient,
        callback: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let expected = self.state.with_mut(|state| {
            state.threw_expected_exception = false;
            state.expected_exception.take()
        });
        let Some((expected, message)) = expected else {
            return callback();
        };

        client.with_mut(|client| client.catch_exceptions(false));
        let result = throws(callback, expected, message.as_deref());
        let catch = self.state.with_mut(|state| {
            state.threw_expected_exception = result.is_ok();
            !state.ignores_exceptions
        });
        client.with_mut(|client| client.catch_exceptions(catch));

        result
    }
}
