//! The cookies of a browser, for a callback of
//! [`Browser::using`](crate::Browser::using).
//!
//! Upstream: none

use std::fmt;

use symfony_browser_kit::Cookie;
use symfony_framework_bundle::test::web_test_case::SharedClient;

#[cfg(feature = "playwright")]
use crate::playwright::Page;

/// What has the cookies.
#[derive(Clone)]
enum Owner {
    Client(SharedClient),
    #[cfg(feature = "playwright")]
    Page(Page),
}

/// The cookies of a client, or of a real browser. A clone has the same
/// cookies.
#[derive(Clone)]
pub struct CookieJar {
    owner: Owner,
}

impl fmt::Debug for CookieJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CookieJar").finish_non_exhaustive()
    }
}

impl CookieJar {
    /// The cookies of `client`.
    #[must_use]
    pub const fn new(client: SharedClient) -> Self {
        Self {
            owner: Owner::Client(client),
        }
    }

    /// The cookies of the real browser.
    #[cfg(feature = "playwright")]
    pub(crate) const fn of_page(page: Page) -> Self {
        Self {
            owner: Owner::Page(page),
        }
    }

    /// What `callback` gives for the jar of the client.
    ///
    /// `callback` must not use the client.
    pub fn with<R>(&self, callback: impl FnOnce(&mut symfony_browser_kit::CookieJar) -> R) -> R {
        match &self.owner {
            Owner::Client(client) => client.with_mut(|client| callback(client.get_cookie_jar())),
            #[cfg(feature = "playwright")]
            Owner::Page(page) => page.with_cookies(callback),
        }
    }

    /// `set($cookie)`.
    pub fn set(&self, cookie: Cookie) {
        self.with(|jar| jar.set(cookie));
    }

    /// `get($name)`: a cookie for the path `/`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Cookie> {
        self.get_for(name, "/", None)
    }

    /// `get($name, $path, $domain)`.
    #[must_use]
    pub fn get_for(&self, name: &str, path: &str, domain: Option<&str>) -> Option<Cookie> {
        self.with(|jar| jar.get(name, path, domain))
    }

    /// `expire($name)`.
    pub fn expire(&self, name: &str) {
        match &self.owner {
            Owner::Client(_) => self.with(|jar| jar.expire(name, None, None)),
            #[cfg(feature = "playwright")]
            Owner::Page(page) => page.clear_cookies(Some(name)),
        }
    }

    /// `clear()`.
    pub fn clear(&self) {
        match &self.owner {
            Owner::Client(_) => self.with(symfony_browser_kit::CookieJar::clear),
            #[cfg(feature = "playwright")]
            Owner::Page(page) => page.clear_cookies(None),
        }
    }

    /// `all()`.
    #[must_use]
    pub fn all(&self) -> Vec<Cookie> {
        self.with(symfony_browser_kit::CookieJar::all)
    }
}
