//! Upstream: zenstruck/browser src/Browser/Internal/BrowserState.php src/Browser/Internal/KernelBrowserBehavior.php

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the browsers of a test share the session and the globals"
)]

use std::sync::{Arc, Mutex, PoisonError};
use std::{fmt, mem};

use php2rs_compatibility_tools::value::{Handle, PhpArray, Value};
use symfony_deprecation_contracts::trigger_deprecation;
use symfony_dotenv::Globals;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_http_foundation::session::session_interface::SessionInterface;

#[cfg(feature = "playwright")]
use crate::class::PLAYWRIGHT_BROWSER;
use crate::class::{API_BROWSER, HTML_BROWSER, KERNEL_BROWSER, concrete, is_a};
use crate::error::logic;
use crate::session::BrowserKitDriver;
use crate::{HttpOptions, Result, Session};

/// `trigger_deprecation('zenstruck/browser', '1.16', $message)`.
pub fn deprecated(message: &str) {
    trigger_deprecation(b"zenstruck/browser", b"1.16", message.as_bytes());
}

/// One of the two browsers of a client: for its pages or for its API.
#[derive(Clone, Debug)]
struct View {
    class: Arc<str>,
    default_http_options: Handle<Option<HttpOptions>>,
}

impl View {
    fn new(class: &str, default_http_options: Option<HttpOptions>) -> Self {
        Self {
            class: class.into(),
            default_http_options: Handle::new(default_http_options),
        }
    }
}

/// What the browsers of one client share.
#[derive(Default)]
struct BrowserState {
    saved_sources: Vec<String>,
    http_session: Option<Arc<dyn SessionInterface>>,
    api_browser: Option<View>,
    html_browser: Option<View>,
}

/// What each browser has: its class, its session and its options.
///
/// A clone is the same browser.
#[derive(Clone)]
pub struct Core {
    view: View,
    state: Handle<BrowserState>,
    session: Session,
    options: Arc<PhpArray>,
    globals: Arc<Mutex<Globals>>,
}

impl fmt::Debug for Core {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Core")
            .field("class", &self.view.class)
            .finish_non_exhaustive()
    }
}

impl Core {
    /// `new $class($client, $options)`.
    ///
    /// The options are `source_dir`, `source_debug`, `follow_redirects` and
    /// `catch_exceptions`. `globals` has the variables of the environment.
    #[must_use]
    pub fn new(
        class: &str,
        client: SharedClient,
        options: PhpArray,
        globals: Arc<Mutex<Globals>>,
    ) -> Self {
        let session = Session::new(BrowserKitDriver::new(client));

        Self::with_session(class, session, options, globals)
    }

    /// [`Self::new`], with the session of another driver.
    #[must_use]
    pub fn with_session(
        class: &str,
        session: Session,
        options: PhpArray,
        globals: Arc<Mutex<Globals>>,
    ) -> Self {
        let is_true = |name: &str| options.get(&name.into()).is_none_or(Value::is_truthy);
        session
            .driver()
            .follow_redirects(is_true("follow_redirects"));
        if !is_true("catch_exceptions") {
            session.catch_exceptions(false);
        }

        Self {
            view: View::new(class, None),
            state: Handle::new(BrowserState::default()),
            session,
            options: Arc::new(options),
            globals,
        }
        .registered()
    }

    /// The browser, after the client's state knows it.
    fn registered(self) -> Self {
        let class = &self.view.class;
        if is_a(class, KERNEL_BROWSER) && !is_a(class, HTML_BROWSER) {
            deprecated(&format!(
                "Extending {KERNEL_BROWSER} directly is deprecated, extend {HTML_BROWSER} instead."
            ));
        }
        self.state.with_mut(|state| {
            if is_a(class, API_BROWSER) {
                state.api_browser = Some(self.view.clone());
            }
            if is_a(class, KERNEL_BROWSER) {
                state.html_browser = Some(self.view.clone());
            }
        });

        self
    }

    fn with_view(&self, view: View) -> Self {
        Self {
            view,
            ..self.clone()
        }
    }

    /// The PHP class of the browser.
    #[must_use]
    pub fn class(&self) -> &str {
        &self.view.class
    }

    /// Whether the other is this browser (`===`).
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.view
            .default_http_options
            .same(&other.view.default_http_options)
    }

    /// The requests and the responses.
    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }

    /// The options of the constructor.
    #[must_use]
    pub fn options(&self) -> &PhpArray {
        &self.options
    }

    /// The variables of the environment, as they are now.
    #[must_use]
    pub fn globals(&self) -> Globals {
        let mut copy = Globals::new();
        let globals = self.globals.lock().unwrap_or_else(PoisonError::into_inner);
        copy.env.clone_from(&globals.env);
        copy.server.clone_from(&globals.server);
        drop(globals);

        copy
    }

    /// The files that [`Browser::save_source`](crate::Browser::save_source)
    /// made.
    #[must_use]
    pub fn saved_sources(&self) -> Vec<String> {
        self.state.with(|state| state.saved_sources.clone())
    }

    pub(crate) fn add_saved_source(&self, filename: &str) {
        self.state
            .with_mut(|state| state.saved_sources.push(filename.to_owned()));
    }

    pub(crate) fn http_session(&self) -> Option<Arc<dyn SessionInterface>> {
        self.state.with(|state| state.http_session.clone())
    }

    pub(crate) fn replace_http_session(
        &self,
        session: Option<Arc<dyn SessionInterface>>,
    ) -> Option<Arc<dyn SessionInterface>> {
        self.state
            .with_mut(|state| mem::replace(&mut state.http_session, session))
    }

    /// The options that each request of the API has.
    #[must_use]
    pub fn default_http_options(&self) -> Option<HttpOptions> {
        self.view.default_http_options.with(Clone::clone)
    }

    /// Sets the options that each request of the API has.
    pub fn set_default_http_options(&self, options: impl Into<HttpOptions>) {
        self.view.default_http_options.replace(Some(options.into()));
    }

    /// The API browser of the same client, if there is one.
    pub(crate) fn existing_api(&self) -> Option<Self> {
        self.state
            .with(|state| state.api_browser.clone())
            .map(|view| self.with_view(view))
    }

    /// The API browser of the same client.
    pub(crate) fn api(&self) -> Result<Self> {
        if let Some(api) = self.existing_api() {
            return Ok(api);
        }
        let class = api_class(&self.globals())?;

        Ok(self
            .with_view(View::new(&class, self.default_http_options()))
            .registered())
    }

    /// The browser of the same client for pages.
    pub(crate) fn html(&self) -> Result<Self> {
        if let Some(view) = self.state.with(|state| state.html_browser.clone()) {
            return Ok(self.with_view(view));
        }
        let class = html_class(&self.globals())?;

        Ok(self.with_view(View::new(&class, None)).registered())
    }

    /// Makes a request of the API.
    pub(crate) fn request(
        &self,
        method: &str,
        url: &str,
        options: impl Into<HttpOptions>,
    ) -> Result<()> {
        let options = match self.default_http_options() {
            Some(default) => default.merge(options),
            None => options.into(),
        };
        let url = options.add_query_to_url(url)?;

        self.session.request(method, &url, options)
    }
}

fn configured(globals: &Globals, variable: &str) -> Option<String> {
    globals
        .server
        .get(&variable.into())
        .filter(|class| !class.is_null())
        .and_then(Value::to_php_string)
        .map(|class| class.to_string_lossy().into_owned())
}

fn ensure_class(class: &str, parent: &str, variable: &str) -> Result<String> {
    concrete(class, parent).ok_or_else(|| {
        logic(format!(
            "\"{variable}\" env variable must reference a concrete class that extends {parent}."
        ))
    })
}

/// The class of the browser for the API: `API_BROWSER_CLASS`.
pub fn api_class(globals: &Globals) -> Result<String> {
    let class = configured(globals, "API_BROWSER_CLASS");

    ensure_class(
        class.as_deref().unwrap_or(API_BROWSER),
        API_BROWSER,
        "API_BROWSER_CLASS",
    )
}

/// The class of the browser that controls a real browser:
/// `PLAYWRIGHT_BROWSER_CLASS`.
#[cfg(feature = "playwright")]
pub fn playwright_class(globals: &Globals) -> Result<String> {
    let class = configured(globals, "PLAYWRIGHT_BROWSER_CLASS");

    ensure_class(
        class.as_deref().unwrap_or(PLAYWRIGHT_BROWSER),
        PLAYWRIGHT_BROWSER,
        "PLAYWRIGHT_BROWSER_CLASS",
    )
}

/// The class of the browser for pages: `KERNEL_BROWSER_CLASS`.
pub fn html_class(globals: &Globals) -> Result<String> {
    let class = configured(globals, "KERNEL_BROWSER_CLASS");
    let mut class = class.as_deref().unwrap_or(HTML_BROWSER);
    if class
        .trim_start_matches('\\')
        .eq_ignore_ascii_case(KERNEL_BROWSER)
    {
        deprecated(&format!(
            "Using {KERNEL_BROWSER} as \"KERNEL_BROWSER_CLASS\" is deprecated, use {HTML_BROWSER} \
             instead."
        ));
        class = HTML_BROWSER;
    }

    ensure_class(class, KERNEL_BROWSER, "KERNEL_BROWSER_CLASS")
}
