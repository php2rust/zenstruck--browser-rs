//! Upstream: zenstruck/browser src/Browser/Session/Driver/PlaywrightDriver.php src/Browser/Session/Playwright/Assertions.php src/Browser/Session/Playwright/Wait.php

use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use php2rs_compatibility_tools::value::{Handle, PhpArray, PhpString, Thrown, Value};
use playwright_rs::SelectOption;
use playwright_rs::protocol::{
    ClickOptions, Locator, MouseButton, Page as PlaywrightPage, WaitForFunctionOptions,
};
use symfony_browser_kit::Response;
use symfony_dom_crawler::Crawler;
use symfony_framework_bundle::kernel_browser::KernelBrowserMethods;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_security_core::user::UserRef;

use super::error::{is_navigation, is_timeout};
use super::options::PlaywrightOptions;
use super::page::{NAVIGATION_TIMEOUT, Page, milliseconds};
use crate::assert::AssertionFailed;
use crate::error::{browser_kit, dom_crawler, invalid_argument, is_a};
use crate::mink::{EXPECTATION_EXCEPTION, driver as driver_exception, unsupported};
use crate::session::{Driver, Requests};
use crate::{CookieJar, HttpOptions, Result};

const CLASS: &str = "Zenstruck\\Browser\\Session\\Driver\\PlaywrightDriver";

/// The time between two tries of an assertion.
const INTERVAL: Duration = Duration::from_millis(20);

const VALUE: &str = "el => {
    if (el.tagName === 'SELECT' && el.multiple) return Array.from(el.selectedOptions, o => o.value);
    if (el.type === 'checkbox') return el.checked ? (el.getAttribute('value') ?? 'on') : null;
    if (el.type === 'radio') {
        const c = Array.from(el.getRootNode().querySelectorAll('input[type=radio]')).find(r => r.name === el.name && r.checked);
        return c ? c.value : null;
    }
    return el.value ?? null;
}";

struct State {
    timeout: Duration,
    /// The files of each field, by its `XPath`.
    files: Vec<(String, Vec<PathBuf>)>,
    /// The content that the browser saves as a file.
    download: Option<PhpString>,
}

/// The driver of a page of a real browser.
///
/// The actions wait until the element is ready, and the assertions until
/// they are correct, for the time of [`Self::timeout`].
///
/// A clone is the same driver.
#[derive(Clone)]
pub struct PlaywrightDriver {
    page: Page,
    requests: Requests,
    state: Handle<State>,
}

impl fmt::Debug for PlaywrightDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaywrightDriver").finish_non_exhaustive()
    }
}

/// The value of a script as PHP has it.
fn php_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(value) => Value::Bool(*value),
        serde_json::Value::Number(value) => value.as_i64().map_or_else(
            || Value::Float(value.as_f64().unwrap_or_default()),
            Value::Int,
        ),
        serde_json::Value::String(value) => Value::string(value.as_str()),
        serde_json::Value::Array(values) => {
            Value::Array(PhpArray::list(values.iter().map(php_value)))
        }
        serde_json::Value::Object(values) => {
            let mut array = PhpArray::new();
            for (name, value) in values {
                array.insert(name.as_str(), php_value(value));
            }

            Value::Array(array)
        }
    }
}

fn text(value: &Value) -> String {
    value
        .to_php_string()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// `toPath($url)`: the URL without its host.
fn to_path(url: &str) -> &str {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return url;
    };

    rest.find('/').map_or("/", |start| &rest[start..])
}

impl PlaywrightDriver {
    /// `new PlaywrightDriver(new PlaywrightKernelClient(...))`: a page in a
    /// new context of the browser, over the kernel of `client`.
    ///
    /// # Errors
    ///
    /// The browser does not start.
    pub fn new(client: SharedClient, options: PlaywrightOptions) -> Result<Self> {
        let driver = Self {
            page: Page::new(client, options)?,
            requests: Requests::default(),
            state: Handle::new(State {
                timeout: Duration::ZERO,
                files: Vec::new(),
                download: None,
            }),
        };
        driver.timeout(2000)?;

        Ok(driver)
    }

    /// The page of Playwright, for what the browser has no method. Its
    /// actions need [`Self::run`].
    #[must_use]
    pub fn page(&self) -> &PlaywrightPage {
        self.page.playwright()
    }

    /// The result of an action of Playwright. The kernel answers the
    /// requests of the page during the action.
    ///
    /// # Errors
    ///
    /// Playwright gives an error, or the kernel throws an exception.
    pub fn run<T: Send + 'static>(
        &self,
        action: impl Future<Output = playwright_rs::Result<T>> + Send + 'static,
    ) -> Result<T> {
        self.page.run(action)
    }

    /// The kernel answers the requests of the page for this time.
    ///
    /// # Errors
    ///
    /// The kernel throws an exception.
    pub fn wait(&self, time: Duration) -> Result<()> {
        self.page.wait(time)
    }

    /// `timeout($milliseconds)`: how long an action or an assertion waits.
    ///
    /// # Errors
    ///
    /// The time is not positive.
    pub fn timeout(&self, milliseconds: i64) -> Result<()> {
        let timeout = u64::try_from(milliseconds)
            .ok()
            .filter(|milliseconds| *milliseconds > 0)
            .map(Duration::from_millis)
            .ok_or_else(|| {
                invalid_argument(format!(
                    "Timeout must be a positive number of milliseconds, \"{milliseconds}\" given."
                ))
            })?;
        self.state.with_mut(|state| state.timeout = timeout);
        let page = self.page().clone();

        self.run(async move {
            page.set_default_timeout(self::milliseconds(timeout)).await;
            page.set_default_navigation_timeout(self::milliseconds(NAVIGATION_TIMEOUT))
                .await;

            Ok(())
        })
    }

    /// What the page wrote to the console, then its errors.
    pub(super) fn console(&self) -> Result<Vec<Value>> {
        if !self.page().is_closed() {
            // The messages before now come before this answer.
            let page = self.page().clone();
            self.run(async move { page.evaluate::<serde_json::Value>("() => null", ()).await })?;
        }

        Ok(self.page.console())
    }

    fn on<T: Send + 'static, F>(&self, xpath: &str, action: impl FnOnce(Locator) -> F) -> Result<T>
    where
        F: Future<Output = playwright_rs::Result<T>> + Send + 'static,
    {
        self.run(action(self.page().locator(format!("xpath={xpath}"))))
    }

    fn evaluate(
        &self,
        xpath: &str,
        script: &'static str,
        argument: serde_json::Value,
    ) -> Result<Value> {
        self.on(xpath, move |element| async move {
            element
                .evaluate::<serde_json::Value>(script, argument)
                .await
        })
        .map(|value| php_value(&value))
    }

    fn kind(&self, xpath: &str) -> Result<String> {
        Ok(self
            .get_attribute(xpath, "type")?
            .unwrap_or_default()
            .to_lowercase())
    }

    fn response(&self) -> Result<Response> {
        self.page
            .response()
            .ok_or_else(|| driver_exception("No response available."))
    }

    /// Clicks when the element is ready. A new page has more time.
    fn click_with(&self, xpath: &str, button: MouseButton, count: u32) -> Result<()> {
        self.state.with_mut(|state| state.download = None);
        let element = self.page().locator(format!("xpath={xpath}"));
        let options = ClickOptions::builder().button(button);
        self.page.navigate(async move {
            let trial = options.clone().trial(true).build();
            let click = options.timeout(milliseconds(NAVIGATION_TIMEOUT)).build();
            if count == 2 {
                element.dblclick(trial).await?;
                element.dblclick(click).await
            } else {
                element.click(trial).await?;
                element.click(click).await
            }
        })
    }

    /// `doubleClick($xpath)`.
    ///
    /// # Errors
    ///
    /// The element is not ready.
    pub fn double_click(&self, xpath: &str) -> Result<()> {
        let before = self.get_current_url()?;
        self.click_with(xpath, MouseButton::Left, 2)?;

        self.await_possible_navigation(&before)
    }

    /// `rightClick($xpath)`.
    ///
    /// # Errors
    ///
    /// The element is not ready.
    pub fn right_click(&self, xpath: &str) -> Result<()> {
        let before = self.get_current_url()?;
        self.click_with(xpath, MouseButton::Right, 1)?;

        self.await_possible_navigation(&before)
    }

    fn await_possible_navigation(&self, before: &str) -> Result<()> {
        let page = self.page().clone();
        let changed = format!(
            "() => location.href !== {}",
            serde_json::Value::from(before)
        );

        self.page.navigate(async move {
            let options = WaitForFunctionOptions::default().timeout(1000.0);
            // Without a new page, the time ends.
            let _ = page.wait_for_function(&changed, options).await;

            Ok(())
        })
    }

    fn select(&self, xpath: &str, values: Vec<SelectOption>) -> Result<()> {
        self.on(xpath, move |element| async move {
            element
                .select_option_multiple(&values, None)
                .await
                .map(drop)
        })
    }

    /// Selects the options with these values, or the option whose text is
    /// `value`.
    fn select_values(&self, xpath: &str, values: Vec<String>, value: &str) -> Result<()> {
        let values = values.into_iter().map(SelectOption::Value).collect();
        if self.select(xpath, values).is_ok() {
            return Ok(());
        }

        self.select(xpath, vec![SelectOption::Label(value.to_owned())])
    }
}

/// Whether an assertion can give a different result when the page changes.
fn can_change(error: &Thrown) -> bool {
    is_a(error, EXPECTATION_EXCEPTION)
        || error.class == AssertionFailed::CLASS
        || is_navigation(error)
        || is_timeout(error)
        // The label of a button is not always a CSS selector.
        || error.class.starts_with("Symfony\\Component\\CssSelector\\")
}

impl Driver for PlaywrightDriver {
    fn client(&self) -> &SharedClient {
        self.page.client()
    }

    fn requests(&self) -> &Requests {
        &self.requests
    }

    fn client_crawler(&self) -> Result<Crawler> {
        self.crawler()
    }

    fn crawler(&self) -> Result<Crawler> {
        let mut tries = 0;
        loop {
            let page = self.page().clone();
            match self.run(async move { page.content().await }) {
                Ok(content) => {
                    let url = self.get_current_url()?;

                    return Crawler::new(Some(content.as_bytes().into()), Some(&url), None)
                        .map_err(dom_crawler);
                }
                Err(error) if is_navigation(&error) && tries < 5 => {
                    tries += 1;
                    self.page.wait(Duration::from_millis(200))?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn cookie_jar(&self) -> CookieJar {
        CookieJar::of_page(self.page.clone())
    }

    fn follow_redirects(&self, follow: bool) {
        self.page.follow_redirects(follow);
    }

    fn is_following_redirects(&self) -> bool {
        self.page.is_following_redirects()
    }

    fn follow_redirect(&self) -> Result<()> {
        self.page.follow_redirect()
    }

    fn login_user(&self, user: UserRef, firewall: &str) -> Result<()> {
        let client = self.client();
        self.cookie_jar().with(|cookies| {
            client.with_mut(|client| {
                client.get_cookie_jar().clear();
                for cookie in cookies.all() {
                    client.get_cookie_jar().set(cookie);
                }
                let result = client.login_user(user, firewall, PhpArray::new());
                for cookie in client.get_cookie_jar().all() {
                    cookies.set(cookie);
                }

                result.map(drop).map_err(browser_kit)
            })
        })
    }

    fn profile(&self) -> Result<Option<Value>> {
        Ok(self.page.profile())
    }

    fn retry(&self, action: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        let end = Instant::now() + self.state.with(|state| state.timeout);
        loop {
            match action() {
                Err(error) if can_change(&error) && Instant::now() < end => {
                    self.page.wait(INTERVAL)?;
                }
                result => return result,
            }
        }
    }

    fn reset(&self) {
        self.requests.reset();
        self.cookie_jar().clear();
    }

    fn request(&self, method: &str, url: &str, _options: HttpOptions) -> Result<()> {
        if method != "GET" {
            return Err(unsupported("%s only supports \"GET\" requests.", CLASS));
        }
        self.state.with_mut(|state| state.download = None);
        let url = format!("{}{}", self.page.base_url(), to_path(url));

        self.requests
            .wrap(self.client(), || match self.page.goto(url) {
                Err(error)
                    if error
                        .message
                        .to_string_lossy()
                        .contains("Download is starting") =>
                {
                    // The browser saves the file and stays on its page.
                    let content = self.response()?.get_content().clone();
                    self.state.with_mut(|state| state.download = Some(content));

                    Ok(())
                }
                result => result,
            })
    }

    fn get_current_url(&self) -> Result<String> {
        Ok(self.page().url())
    }

    fn reload(&self) -> Result<()> {
        Err(unsupported("Page reloading is not supported by %s", CLASS))
    }

    fn forward(&self) -> Result<()> {
        Err(unsupported("Forward action is not supported by %s", CLASS))
    }

    fn back(&self) -> Result<()> {
        Err(unsupported("Backward action is not supported by %s", CLASS))
    }

    fn set_basic_auth(&self, _user: Option<&str>, _password: &str) -> Result<()> {
        Err(unsupported(
            "Basic auth setup is not supported by %s",
            CLASS,
        ))
    }

    fn set_request_header(&self, _name: &str, _value: &str) -> Result<()> {
        Err(unsupported(
            "Request headers manipulation is not supported by %s",
            CLASS,
        ))
    }

    fn get_response_headers(&self) -> Result<PhpArray> {
        Ok(self.response()?.get_headers().clone())
    }

    fn set_cookie(&self, _name: &str, _value: Option<&str>) -> Result<()> {
        Err(unsupported(
            "Cookies manipulation is not supported by %s",
            CLASS,
        ))
    }

    fn get_cookie(&self, _name: &str) -> Result<Option<String>> {
        Err(unsupported("Cookies are not available from %s", CLASS))
    }

    fn get_status_code(&self) -> Result<i64> {
        Ok(self.response()?.get_status_code())
    }

    fn get_content(&self) -> Result<PhpString> {
        if let Some(content) = self.state.with(|state| state.download.clone()) {
            return Ok(content);
        }
        let page = self.page().clone();

        self.run(async move { page.content().await })
            .map(PhpString::from)
    }

    fn raw_content(&self) -> Result<PhpString> {
        self.page.response().map_or_else(
            || self.get_content(),
            |response| Ok(response.get_content().clone()),
        )
    }

    fn find_element_xpaths(&self, xpath: &str) -> Result<Vec<String>> {
        let count = self.on(xpath, |element| async move { element.count().await })?;

        Ok((1..=count)
            .map(|position| format!("({xpath})[{position}]"))
            .collect())
    }

    fn get_tag_name(&self, xpath: &str) -> Result<String> {
        self.evaluate(xpath, "el => el.tagName.toLowerCase()", ().into())
            .map(|name| text(&name))
    }

    /// Only the text that the page shows, and the title.
    fn get_text(&self, xpath: &str) -> Result<String> {
        self.evaluate(
            xpath,
            "el => 'TITLE' === el.tagName ? el.textContent : (el.checkVisibility() ? el.innerText \
             : '')",
            ().into(),
        )
        .map(|shown| text(&shown))
    }

    fn get_html(&self, xpath: &str) -> Result<String> {
        self.on(xpath, |element| async move { element.inner_html().await })
    }

    fn get_outer_html(&self, xpath: &str) -> Result<String> {
        self.evaluate(xpath, "el => el.outerHTML", ().into())
            .map(|html| text(&html))
    }

    fn get_attribute(&self, xpath: &str, name: &str) -> Result<Option<String>> {
        let name = name.to_owned();

        self.on(xpath, |element| async move {
            element.get_attribute(&name).await
        })
    }

    fn get_value(&self, xpath: &str) -> Result<Value> {
        self.evaluate(xpath, VALUE, ().into())
    }

    fn set_value(&self, xpath: &str, value: &Value) -> Result<()> {
        match self.kind(xpath)?.as_str() {
            "checkbox" if value.is_truthy() => return self.check(xpath),
            "checkbox" => return self.uncheck(xpath),
            "radio" => return self.select_option(xpath, &text(value), false),
            "file" => {
                let file = PathBuf::from(text(value));

                return self.on(xpath, |element| async move {
                    element.set_input_files(&file, None).await
                });
            }
            _ => {}
        }
        if self.get_tag_name(xpath)? != "select" {
            let value = text(value);

            return self.on(
                xpath,
                |element| async move { element.fill(&value, None).await },
            );
        }
        match value.as_array() {
            Some(values) if values.is_empty() => self
                .evaluate(
                    xpath,
                    "el => { el.selectedIndex = -1; el.dispatchEvent(new Event('change', \
                     {bubbles: true})); }",
                    ().into(),
                )
                .map(drop),
            Some(values) => self.select(
                xpath,
                values
                    .values()
                    .map(|value| SelectOption::Value(text(value)))
                    .collect(),
            ),
            None => {
                let value = text(value);

                self.select_values(xpath, vec![value.clone()], &value)
            }
        }
    }

    fn check(&self, xpath: &str) -> Result<()> {
        self.on(xpath, |element| async move { element.check(None).await })
    }

    fn uncheck(&self, xpath: &str) -> Result<()> {
        self.on(xpath, |element| async move { element.uncheck(None).await })
    }

    fn select_option(&self, xpath: &str, value: &str, multiple: bool) -> Result<()> {
        if self.kind(xpath)? == "radio" {
            return self
                .evaluate(
                    xpath,
                    "(el, value) => { const t = Array.from(el.getRootNode().querySelectorAll(\
                     'input[type=radio]')).find(r => r.name === el.name && r.value === value); \
                     if (t) { t.click(); } }",
                    value.into(),
                )
                .map(drop);
        }
        let mut values = Vec::new();
        if multiple && let Some(current) = self.get_value(xpath)?.as_array() {
            values.extend(current.values().map(text));
        }
        if !values.iter().any(|known| known == value) {
            values.push(value.to_owned());
        }

        self.select_values(xpath, values, value)
    }

    fn is_selected(&self, _xpath: &str) -> Result<bool> {
        Err(unsupported(
            "Element selection check is not supported by %s",
            CLASS,
        ))
    }

    fn is_visible(&self, xpath: &str) -> Result<bool> {
        self.on(xpath, |element| async move { element.is_visible().await })
    }

    fn click(&self, xpath: &str) -> Result<()> {
        self.requests.wrap(self.client(), || {
            self.click_with(xpath, MouseButton::Left, 1)
        })
    }

    fn is_checked(&self, xpath: &str) -> Result<bool> {
        self.on(xpath, |element| async move { element.is_checked().await })
    }

    fn attach_file(&self, xpath: &str, path: &str) -> Result<()> {
        let mut files = self.state.with(|state| {
            let known = state.files.iter().find(|(known, _)| known == xpath);

            known.map_or_else(Vec::new, |(_, files)| files.clone())
        });
        if !files.is_empty() && self.get_attribute(xpath, "multiple")?.is_none() {
            return Err(invalid_argument(
                "Cannot attach multiple files to a non-multiple file field.",
            ));
        }
        files.push(PathBuf::from(path));
        self.state.with_mut(|state| {
            state.files.retain(|(known, _)| known != xpath);
            state.files.push((xpath.to_owned(), files.clone()));
        });

        self.on(xpath, |element| async move {
            let files = files.iter().collect::<Vec<_>>();

            element.set_input_files_multiple(&files, None).await
        })
    }

    fn submit_form(&self, _xpath: &str) -> Result<()> {
        Err(unsupported("Form submission is not supported by %s", CLASS))
    }
}
