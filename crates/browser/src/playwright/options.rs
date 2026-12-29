//! Upstream: playwright-php/playwright-symfony src/Client/BrowserRegistry.php src/Client/Interception/AssetServer.php

use std::fs;
use std::path::{Component, Path, PathBuf};

use php2rs_compatibility_tools::value::Value;
use playwright_rs::FulfillOptions;
use symfony_dotenv::Globals;
use symfony_mime::mime_types::MimeTypes;

/// The browser that Playwright starts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BrowserType {
    /// Chromium, or Chrome with the channel `chrome`.
    #[default]
    Chromium,
    /// Firefox.
    Firefox,
    /// `WebKit`.
    Webkit,
}

/// The files that the browser gets without the kernel, as from a web server.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Assets {
    /// The directories with the files, such as `public`.
    pub public_roots: Vec<PathBuf>,
    /// The starts of the paths of the files, such as `/build`.
    pub prefixes: Vec<String>,
}

impl Assets {
    /// The answer for a request of `path`, if it is one of the files.
    pub(super) fn answer(&self, method: &str, path: &str) -> Option<FulfillOptions> {
        if !matches!(method, "GET" | "HEAD")
            || !self.prefixes.iter().any(|prefix| {
                path.trim_start_matches('/')
                    .starts_with(prefix.trim_matches('/'))
            })
        {
            return None;
        }
        let relative = Path::new(path.trim_matches('/'));
        if !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        let file = self
            .public_roots
            .iter()
            .map(|root| root.join(relative))
            .find(|file| file.is_file())?;
        let content = fs::read(&file).ok()?;
        let content_type = file
            .extension()
            .and_then(|extension| {
                MimeTypes::default()
                    .get_mime_types(&extension.to_string_lossy())
                    .into_iter()
                    .next()
            })
            .unwrap_or_else(|| "application/octet-stream".to_owned());
        let headers = [
            ("content-type".to_owned(), content_type),
            (
                "cache-control".to_owned(),
                "no-store, max-age=0, must-revalidate".to_owned(),
            ),
        ];

        Some(
            FulfillOptions::builder()
                .status(200)
                .headers(headers.into())
                .body(if method == "HEAD" {
                    Vec::new()
                } else {
                    content
                })
                .build(),
        )
    }
}

/// How [`PlaywrightBrowser`](super::PlaywrightBrowser) starts its browser,
/// and which requests the kernel gets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlaywrightOptions {
    /// `PLAYWRIGHT_BROWSER`: `chromium`, `firefox` or `webkit`.
    pub browser_type: BrowserType,
    /// `PLAYWRIGHT_HEADLESS`: `false` shows the browser.
    pub headless: bool,
    /// `PLAYWRIGHT_CHANNEL`: an installed browser, such as `chrome` or
    /// `msedge`.
    pub channel: Option<String>,
    /// `PLAYWRIGHT_WS_ENDPOINT`: a browser that already runs.
    pub ws_endpoint: Option<String>,
    /// `PLAYWRIGHT_BASE_URL`: the URL of the application.
    pub base_url: String,
    /// The hosts whose requests the kernel gets. Other requests go to the
    /// network.
    pub intercepted_hosts: Vec<String>,
    /// The files that the browser gets without the kernel.
    pub assets: Assets,
}

impl Default for PlaywrightOptions {
    fn default() -> Self {
        Self {
            browser_type: BrowserType::default(),
            headless: true,
            channel: None,
            ws_endpoint: None,
            base_url: "http://localhost".to_owned(),
            intercepted_hosts: ["localhost", "127.0.0.1", "testapp.local"]
                .map(str::to_owned)
                .to_vec(),
            assets: Assets::default(),
        }
    }
}

impl PlaywrightOptions {
    /// `BrowserRegistry::fromEnvironment()`.
    #[must_use]
    pub fn from_environment(globals: &Globals) -> Self {
        let variable = |name: &str| {
            globals
                .env
                .get(&name.into())
                .or_else(|| globals.server.get(&name.into()))
                .and_then(Value::to_php_string)
                .map(|value| value.to_string_lossy().trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let default = Self::default();

        Self {
            browser_type: match variable("PLAYWRIGHT_BROWSER")
                .unwrap_or_default()
                .to_lowercase()
                .as_str()
            {
                "firefox" => BrowserType::Firefox,
                "webkit" => BrowserType::Webkit,
                _ => BrowserType::Chromium,
            },
            headless: variable("PLAYWRIGHT_HEADLESS").is_none_or(|value| value != "false"),
            channel: variable("PLAYWRIGHT_CHANNEL").or_else(|| variable("PW_CHANNEL")),
            ws_endpoint: variable("PLAYWRIGHT_WS_ENDPOINT").or_else(|| variable("PW_WS_ENDPOINT")),
            base_url: variable("PLAYWRIGHT_BASE_URL").unwrap_or(default.base_url),
            ..Self::default()
        }
    }

    /// Whether the kernel gets the requests of this host, with its port if
    /// the URL has one.
    pub(super) fn intercepts(&self, host: &str, port: Option<i64>) -> bool {
        self.intercepted_hosts.iter().any(|known| {
            known == host || port.is_some_and(|port| *known == format!("{host}:{port}"))
        })
    }
}
