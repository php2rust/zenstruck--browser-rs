//! Upstream: zenstruck/browser src/Browser.php

#![expect(
    clippy::disallowed_types,
    clippy::literal_string_with_formatting_args,
    reason = "the application shares its session; the messages have placeholders"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use symfony_browser_kit::Cookie;
use symfony_dom_crawler::Crawler;
use symfony_filesystem::Filesystem;
use symfony_framework_bundle::kernel_browser::{BrowserContainer, KernelBrowserMethods};
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_http_foundation::session_object::SessionObject;
use symfony_http_kernel::exception::to_thrown;
use symfony_http_kernel::profiler::profile::ProfileRef;
use symfony_http_kernel::profiler::services::ProfileObject;
use symfony_security_core::authentication::token::storage::token_storage::token_storage_of;
use symfony_security_core::authentication::token::token_interface::TokenRef;
use symfony_security_core::user::UserRef;

use crate::assert::{Expect as _, ExpectedException, context, fail, is_true, that};
use crate::class::is_a;
use crate::core::Core;
use crate::error::{browser_kit, logic, runtime};
use crate::same_url_assertion::SameUrlAssertion;
use crate::session::Session;
use crate::test::register_browser;
use crate::{ApiBrowser, Callback, CookieJar, KernelBrowser, Result};

/// The parts of the URL that the assertions compare.
const PARTS: &[&str] = &["path", "query", "fragment"];

/// A browser: a fluent interface to the requests and the responses of an
/// application.
///
/// Each method that PHP makes fluent takes the browser and gives it back,
/// or gives the failure: `browser.visit("/")?.assert_on("/")?`. A clone is
/// the same browser.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
pub trait Browser: Clone + Sized {
    /// What each browser has.
    fn core(&self) -> &Core;

    /// The PHP class of the browser.
    fn class(&self) -> &str {
        self.core().class()
    }

    /// `$browser instanceof $class`. A browser of an application's class is
    /// a type around the [`Core`]: `CustomBrowser(browser.core().clone())`.
    fn is_instance(&self, class: &str) -> bool {
        is_a(self.class(), class)
    }

    /// Whether `other` is this browser (`===`).
    fn same(&self, other: &impl Browser) -> bool {
        self.core().same(other.core())
    }

    /// The client that makes the requests.
    fn client(&self) -> &SharedClient {
        self.session().client()
    }

    /// The requests and the responses.
    fn session(&self) -> &Session {
        self.core().session()
    }

    /// The path, the query and the fragment of the current URL are those of
    /// `expected`.
    fn assert_on(self, expected: &str) -> Result<Self> {
        self.assert_on_parts(expected, PARTS)
    }

    /// The `parts` of the current URL (names of `parse_url()`) are those of
    /// `expected`.
    fn assert_on_parts(self, expected: &str, parts: &[&str]) -> Result<Self> {
        SameUrlAssertion::new(&self.session().get_current_url()?, expected, parts).run()?;

        Ok(self)
    }

    /// The path, the query or the fragment of the current URL is not that of
    /// `expected`.
    fn assert_not_on(self, expected: &str) -> Result<Self> {
        self.assert_not_on_parts(expected, PARTS)
    }

    /// One of the `parts` of the current URL is not that of `expected`.
    fn assert_not_on_parts(self, expected: &str, parts: &[&str]) -> Result<Self> {
        SameUrlAssertion::new(&self.session().get_current_url()?, expected, parts).not()?;

        Ok(self)
    }

    /// The response contains the text.
    fn assert_contains(self, expected: &str) -> Result<Self> {
        self.session()
            .assert()?
            .run(|assert| assert.response_contains(expected))?;

        Ok(self)
    }

    /// The response does not contain the text.
    fn assert_not_contains(self, expected: &str) -> Result<Self> {
        self.session()
            .assert()?
            .run(|assert| assert.response_not_contains(expected))?;

        Ok(self)
    }

    /// The crawler of the response.
    fn crawler(&self) -> Result<Crawler> {
        self.session().crawler()
    }

    /// The content of the response.
    fn content(&self) -> Result<PhpString> {
        self.session().content()
    }

    /// The response has the status code.
    fn assert_status(self, expected: i64) -> Result<Self> {
        that(self.session().status_code()?)
            .message(
                "Current response status code is {actual}, but {expected} expected.",
                PhpArray::new(),
            )
            .is(expected)?;

        Ok(self)
    }

    /// The response has a status code from 200 to 299.
    fn assert_successful(self) -> Result<Self> {
        let status_code = self.session().status_code()?;
        is_true(
            (200..300).contains(&status_code),
            "Expected successful status code (2xx) but got {actual}.",
            &context([("actual", status_code.into())]),
        )?;

        Ok(self)
    }

    /// The response has the header with the value, or, for `None`, does not
    /// have the header.
    fn assert_header_equals(self, header: &str, expected: Option<&str>) -> Result<Self> {
        if let Some(expected) = expected {
            self.session()
                .assert()?
                .run(|assert| assert.response_header_equals(header, expected))?;
        } else {
            let actual = self.session().get_response_header(header)?;
            that(actual.map_or(Value::Null, Value::string))
                .message(
                    "Current response header \"{header}\" is \"{actual}\", but was not expected.",
                    context([("header", Value::string(header))]),
                )
                .is_null()?;
        }

        Ok(self)
    }

    /// The header of the response contains the text.
    fn assert_header_contains(self, header: &str, expected: &str) -> Result<Self> {
        self.session()
            .assert()?
            .run(|assert| assert.response_header_contains(header, expected))?;

        Ok(self)
    }

    /// The header `Content-Type` contains the text.
    fn assert_content_type(self, content_type: &str) -> Result<Self> {
        self.assert_header_contains("Content-Type", content_type)
    }

    /// `use($callback)`: calls `callback` with the objects of its
    /// parameters ([`Argument`](crate::Argument)). `use` is a word of Rust.
    fn using<Arguments, C>(self, callback: C) -> Result<Self>
    where
        C: Callback<Self, Arguments>,
    {
        callback.call(&self)?;
        flush_http_session(self.core())?;

        Ok(self)
    }

    /// Saves the content of the response, below the directory of the option
    /// `source_dir`.
    fn save_source(self, filename: &str) -> Result<Self> {
        save_source(self.core(), filename)?;

        Ok(self)
    }

    /// Dumps the response.
    fn dump(self) -> Result<Self> {
        self.session().dump(None, &self.core().globals())?;

        Ok(self)
    }

    /// Dumps the parts of the response that `selector` selects.
    fn dump_selected(self, selector: &str) -> Result<Self> {
        self.session()
            .dump(Some(selector), &self.core().globals())?;

        Ok(self)
    }

    /// Dumps the response, or the parts of it that `selector` selects, and
    /// ends the process.
    fn dd(self, selector: Option<&str>) -> Result<Self> {
        self.session().dump(selector, &self.core().globals())?;
        self.session().exit()
    }

    /// Saves the content of the response in a file whose extension is that
    /// of the type of the content.
    fn save_current_state(&self, filename: &str) -> Result<()> {
        save_current_state(self.core(), filename)
    }

    /// The saved files, by their categories.
    fn saved_artifacts(&self) -> Vec<(String, Vec<String>)> {
        saved_artifacts(self.core())
    }

    /// The next requests have an authenticated user.
    fn acting_as(self, user: UserRef) -> Result<Self> {
        self.acting_as_in(user, "main")
    }

    /// The next requests have an authenticated user of the firewall.
    fn acting_as_in(self, user: UserRef, firewall: &str) -> Result<Self> {
        self.client()
            .with_mut(|client| client.login_user(user, firewall, PhpArray::new()))
            .map_err(browser_kit)?;

        Ok(self)
    }

    /// The last request had an authenticated user.
    fn assert_authenticated(self) -> Result<Self> {
        authenticated_token(self.core())?;

        Ok(self)
    }

    /// The last request had the authenticated user: an identifier, or a user.
    fn assert_authenticated_as(self, user: impl Into<UserIdentifier>) -> Result<Self> {
        let token = authenticated_token(self.core())?;
        that(token.get_user_identifier())
            .message(
                "Expected to be authenticated as \"{expected}\" but authenticated as \"{actual}\".",
                PhpArray::new(),
            )
            .is(user.into().0)?;

        Ok(self)
    }

    /// The last request had no authenticated user.
    fn assert_not_authenticated(self) -> Result<Self> {
        if let Some(token) = security_token(self.core())? {
            return Err(fail(
                "Expected to NOT be authenticated but authenticated as \"{actual}\".",
                &context([("actual", token.get_user_identifier().into())]),
            ));
        }

        Ok(self)
    }

    /// The browser does not follow the next redirects.
    #[must_use]
    fn intercept_redirects(self) -> Self {
        self.client()
            .with_mut(|client| client.follow_redirects(false));

        self
    }

    /// The browser follows the next redirects, and the current one.
    fn follow_redirects(self) -> Result<Self> {
        self.client()
            .with_mut(|client| client.follow_redirects(true));
        if self.session().is_started() && self.session().is_redirect()? {
            return self.follow_redirect();
        }

        Ok(self)
    }

    /// Follows the current redirect, and those after it.
    fn follow_redirect(self) -> Result<Self> {
        self.follow_redirect_up_to(usize::MAX)
    }

    /// Follows the current redirect, and those after it, up to `max`.
    fn follow_redirect_up_to(self, max: usize) -> Result<Self> {
        for _ in 0..max {
            if !self.session().is_redirect()? {
                break;
            }
            self.client()
                .with_mut(|client| client.follow_redirect().map(drop))
                .map_err(browser_kit)?;
        }

        Ok(self)
    }

    /// The response is a redirect that goes to the URL at the end.
    fn assert_redirected_to(self, expected: &str) -> Result<Self> {
        self.assert_redirected_to_within(expected, usize::MAX)
    }

    /// The response is a redirect that goes to the URL after `max` redirects
    /// or fewer.
    fn assert_redirected_to_within(self, expected: &str, max: usize) -> Result<Self> {
        self.assert_redirected()?
            .follow_redirect_up_to(max)?
            .assert_on(expected)
    }

    /// The response is a redirect.
    fn assert_redirected(self) -> Result<Self> {
        if self
            .client()
            .with(symfony_browser_kit::AbstractBrowser::is_following_redirects)
        {
            return Err(runtime(
                "Cannot assert redirected if not intercepting redirects. Call \
                 ->interceptRedirects() before making the request.",
            ));
        }
        is_true(
            self.session().is_redirect()?,
            "Expected redirect status code (3xx) but got {actual}.",
            &context([("actual", self.session().get_status_code()?.into())]),
        )?;

        Ok(self)
    }

    /// The profiler collects the data of the next request.
    fn with_profiling(self) -> Result<Self> {
        self.client()
            .with_mut(KernelBrowserMethods::enable_profiler)
            .map_err(browser_kit)?;

        Ok(self)
    }

    /// The profile of the last request.
    fn profile(&self) -> Result<ProfileRef> {
        profile(self.core())
    }

    /// The next requests throw the exceptions of the application.
    #[must_use]
    fn throw_exceptions(self) -> Self {
        self.session().catch_exceptions(false);

        self
    }

    /// The next requests have a response for an exception of the application.
    #[must_use]
    fn catch_exceptions(self) -> Self {
        self.session().catch_exceptions(true);

        self
    }

    /// The next request must throw the exception, with `message` in its
    /// message.
    #[must_use]
    fn expect_exception(
        self,
        expected: impl Into<ExpectedException>,
        message: Option<&str>,
    ) -> Self {
        self.session().expect_exception(expected, message);

        self
    }

    /// The kernel does not start again before each of the next requests.
    #[must_use]
    fn disable_reboot(self) -> Self {
        self.client().with_mut(KernelBrowserMethods::disable_reboot);

        self
    }

    /// The kernel starts again before each of the next requests.
    #[must_use]
    fn enable_reboot(self) -> Self {
        self.client().with_mut(KernelBrowserMethods::enable_reboot);

        self
    }

    /// The browser of the same client for its API.
    fn api(&self) -> Result<ApiBrowser> {
        let browser = ApiBrowser::from_core(self.core().api()?);
        register_browser(browser.core().clone());

        Ok(browser)
    }

    /// The browser of the same client for its pages.
    fn html(&self) -> Result<KernelBrowser> {
        let browser = KernelBrowser::from_core(self.core().html()?);
        register_browser(browser.core().clone());

        Ok(browser)
    }
}

/// The name that identifies a user.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UserIdentifier(String);

impl From<&str> for UserIdentifier {
    fn from(identifier: &str) -> Self {
        Self(identifier.to_owned())
    }
}

impl From<&UserRef> for UserIdentifier {
    fn from(user: &UserRef) -> Self {
        Self(user.get_user_identifier())
    }
}

fn save_source(core: &Core, filename: &str) -> Result<()> {
    let option = |name: &str| {
        core.options()
            .get(&name.into())
            .filter(|value| value.is_truthy())
    };
    let filename = option("source_dir")
        .and_then(Value::to_php_string)
        .map_or_else(
            || filename.to_owned(),
            |directory| {
                let directory = directory.to_string_lossy();
                format!(
                    "{}/{}",
                    directory.trim_end_matches('/'),
                    filename.trim_start_matches('/')
                )
            },
        );
    core.add_saved_source(&filename);
    let source = core
        .session()
        .source(option("source_debug").is_some(), &core.globals())?;

    Filesystem::new()
        .dump_file(filename.as_bytes(), &source)
        .map_err(|error| to_thrown(&error))
}

pub fn save_current_state(core: &Core, filename: &str) -> Result<()> {
    let content_type = core
        .session()
        .get_response_header("content-type")?
        .unwrap_or_default();
    let extension = ["html", "xml", "json"]
        .into_iter()
        .find(|extension| content_type.contains(extension))
        .unwrap_or("txt");

    save_source(core, &format!("{filename}.{extension}"))
}

pub fn saved_artifacts(core: &Core) -> Vec<(String, Vec<String>)> {
    vec![("Saved Source Files".to_owned(), core.saved_sources())]
}

pub fn profile(core: &Core) -> Result<ProfileRef> {
    let profile = core
        .session()
        .client()
        .with(KernelBrowserMethods::get_profile)
        .map_err(browser_kit)?;

    profile.as_ref().and_then(ProfileObject::of).ok_or_else(|| {
        runtime(
            "Profiler not enabled for this request. Try calling ->withProfiling() before the \
             request.",
        )
    })
}

pub fn container(core: &Core) -> Result<BrowserContainer> {
    core.session()
        .client()
        .with(KernelBrowserMethods::get_container)
        .map_err(browser_kit)
}

/// The session of the application, for the callbacks of
/// [`Browser::using`].
pub fn http_session(core: &Core) -> Result<Arc<dyn SessionInterface>> {
    if let Some(session) = core.http_session() {
        return Ok(session);
    }
    let container = container(core)?;
    if !container.has("session.factory").map_err(browser_kit)? {
        return Err(logic("Sessions are not available/enabled."));
    }
    let factory = container.get("session.factory").map_err(browser_kit)?;
    let session = factory
        .as_object()
        .and_then(|factory| factory.call_method("createSession", &[]))
        .transpose()?
        .as_ref()
        .and_then(SessionObject::session)
        .ok_or_else(|| logic("Sessions are not available/enabled."))?;
    if let Some(cookie) = CookieJar::new(core.session().client().clone()).get(&session.get_name()) {
        session
            .set_id(&cookie.get_value().to_string_lossy())
            .map_err(|error| to_thrown(&error))?;
    }
    session.start().map_err(|error| to_thrown(&error))?;
    core.replace_http_session(Some(Arc::clone(&session)));

    Ok(session)
}

fn flush_http_session(core: &Core) -> Result<()> {
    let Some(session) = core.replace_http_session(None) else {
        return Ok(());
    };
    let jar = CookieJar::new(core.session().client().clone());
    let cookie = jar.get(&session.get_name());
    // only reading must not start a session the app would then see
    if cookie.is_none() && session.session_is_empty() == Some(true) {
        return Ok(());
    }
    session.save().map_err(|error| to_thrown(&error))?;
    let id = session.get_id();
    if cookie.is_some_and(|cookie| *cookie.get_value().to_string_lossy() == *id) {
        return Ok(());
    }
    // no domain: the jar then scopes it to whatever host the browser visits
    jar.set(Cookie::new(&session.get_name(), Some(&id)));

    Ok(())
}

fn security_token(core: &Core) -> Result<Option<TokenRef>> {
    let unavailable = || logic("Security not available/enabled.");
    let container = container(core)?;
    if !container
        .has("security.token_storage")
        .map_err(browser_kit)?
    {
        return Err(unavailable());
    }
    let storage = container
        .get("security.token_storage")
        .map_err(browser_kit)?;

    token_storage_of(&storage)
        .ok_or_else(unavailable)?
        .get_token()
        .map_err(|error| error.to_thrown())
}

fn authenticated_token(core: &Core) -> Result<TokenRef> {
    let token = security_token(core)?;
    let session = core.session();
    if token.is_none() && session.is_started() && !(200..300).contains(&session.get_status_code()?)
    {
        return Err(fail(
            "The last response was not successful so cannot check authentication.",
            &PhpArray::new(),
        ));
    }

    token.ok_or_else(|| fail("Expected to be authenticated but NOT.", &PhpArray::new()))
}
