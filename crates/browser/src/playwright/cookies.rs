//! Upstream: zenstruck/browser src/Browser/Session/Playwright/CookieJar.php

use php2rs_compatibility_tools::value::url::parse_url;
use playwright_rs::protocol::{ClearCookiesOptions, Cookie as PlaywrightCookie};
use symfony_browser_kit::{Cookie, CookieJar, Expires};

use super::page::Page;
use crate::Result;

/// The host of a URL.
fn host(url: &str) -> Option<String> {
    parse_url(url.as_bytes())
        .and_then(|parts| parts.host)
        .map(|host| String::from_utf8_lossy(&host).into_owned())
        .filter(|host| !host.is_empty())
}

/// `ucfirst($sameSite)`.
fn capitalized(text: &str) -> String {
    let mut letters = text.chars();

    letters
        .next()
        .map_or_default(|first| first.to_uppercase().collect::<String>() + letters.as_str())
}

/// The cookies that the real browser has.
impl Page {
    pub fn cookies(&self) -> Result<Vec<Cookie>> {
        let context = self.context().clone();

        Ok(self
            .run(async move { context.cookies(None).await })?
            .into_iter()
            .filter_map(|cookie| {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "a time in whole seconds, as PHP makes it"
                )]
                let expires = (cookie.expires > 0.0).then_some(cookie.expires as i64);
                let same_site = cookie.same_site.map(|text| text.to_lowercase());

                Cookie::with(
                    &cookie.name,
                    Some(&cookie.value),
                    expires.map(Expires::Int),
                    Some(&cookie.path),
                    &cookie.domain,
                    cookie.secure,
                    cookie.http_only,
                    false,
                    same_site.as_deref(),
                )
                .ok()
            })
            .collect())
    }

    /// What `callback` gives for a jar with the cookies of the real browser,
    /// which then gets the changes. The next action of the page gives an
    /// error of Playwright.
    pub fn with_cookies<R>(&self, callback: impl FnOnce(&mut CookieJar) -> R) -> R {
        let before = self.cookies().unwrap_or_else(|error| {
            self.defer(error);

            Vec::new()
        });
        let mut jar = CookieJar::new();
        for cookie in &before {
            jar.set(cookie.clone());
        }
        let result = callback(&mut jar);
        let after = jar.all();
        let is_same = |a: &Cookie, b: &Cookie| {
            a.get_name() == b.get_name()
                && a.get_domain() == b.get_domain()
                && a.get_path() == b.get_path()
        };
        let removed = before
            .iter()
            .filter(|cookie| !after.iter().any(|kept| is_same(cookie, kept)))
            .map(|cookie| {
                ClearCookiesOptions::default()
                    .name(cookie.get_name())
                    .domain(cookie.get_domain())
                    .path(cookie.get_path())
            })
            .collect::<Vec<_>>();
        let added = after
            .iter()
            .filter(|cookie| !before.contains(cookie))
            .map(|cookie| self.playwright_cookie(cookie))
            .collect::<Vec<_>>();
        if !removed.is_empty() || !added.is_empty() {
            let context = self.context().clone();
            let changed = self.run(async move {
                for cookie in removed {
                    context.clear_cookies(cookie).await?;
                }
                if !added.is_empty() {
                    context.add_cookies(&added).await?;
                }

                Ok(())
            });
            if let Err(error) = changed {
                self.defer(error);
            }
        }

        result
    }

    /// Removes the cookies with the name, or all.
    pub fn clear_cookies(&self, name: Option<&str>) {
        let mut options = ClearCookiesOptions::default();
        options.name = name.map(str::to_owned);
        let context = self.context().clone();
        if let Err(error) = self.run(async move { context.clear_cookies(options).await }) {
            self.defer(error);
        }
    }

    fn playwright_cookie(&self, cookie: &Cookie) -> PlaywrightCookie {
        let mut new = PlaywrightCookie::new(
            cookie.get_name(),
            cookie.get_value().to_string_lossy().into_owned(),
        );
        new.secure = cookie.is_secure();
        new.http_only = cookie.is_http_only();
        // Before the first visit, the page has no host.
        new.domain = Some(cookie.get_domain())
            .filter(|domain| !domain.is_empty())
            .map(str::to_owned)
            .or_else(|| host(&self.playwright().url()))
            .or_else(|| host(self.base_url()))
            .unwrap_or_default();
        cookie.get_path().clone_into(&mut new.path);
        if let Some(expires) = cookie.get_expires_time() {
            new.expires = expires.parse().unwrap_or(-1.0);
        }
        new.same_site = cookie
            .get_same_site()
            .filter(|text| !text.is_empty())
            .map(capitalized);

        new
    }
}
