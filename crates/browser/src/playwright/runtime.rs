//! The browsers of the process, which the tests share: each test has its own
//! context, without the time to start a browser.
//!
//! Upstream: playwright-php/playwright-symfony src/Client/BrowserRegistry.php

#![expect(
    clippy::disallowed_methods,
    reason = "a failed test must not stop the others"
)]

use std::io;
use std::sync::{LazyLock, Mutex, PoisonError, mpsc};
use std::time::Duration;

use playwright_rs::protocol::BrowserType as Launcher;
use playwright_rs::{Browser, LaunchOptions, Playwright};
use tokio::runtime::{Builder, Runtime};

use super::error::{playwright, thrown};
use super::options::{BrowserType, PlaywrightOptions};
use crate::Result;

/// The threads that speak with Playwright. The kernel does not run there.
static RUNTIME: LazyLock<io::Result<Runtime>> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("playwright")
        .enable_all()
        .build()
});

/// A browser, with the Playwright that started it.
struct Started {
    browser_type: BrowserType,
    headless: bool,
    channel: Option<String>,
    ws_endpoint: Option<String>,
    browser: Browser,
    _playwright: Playwright,
}

static BROWSERS: Mutex<Vec<Started>> = Mutex::new(Vec::new());

/// The threads of Playwright.
pub fn runtime() -> Result<&'static Runtime> {
    RUNTIME
        .as_ref()
        .map_err(|error| playwright(format!("Playwright cannot start: {error}")))
}

/// The browser for the options: a running one, or a new one.
#[expect(
    clippy::significant_drop_tightening,
    reason = "the lock stays until the end: only one test starts the browser"
)]
pub fn browser(options: &PlaywrightOptions) -> Result<Browser> {
    let runtime = runtime()?;
    let mut browsers = BROWSERS.lock().unwrap_or_else(PoisonError::into_inner);
    browsers.retain(|started| started.browser.is_connected());
    if let Some(started) = browsers.iter().find(|started| {
        started.browser_type == options.browser_type
            && started.headless == options.headless
            && started.channel == options.channel
            && started.ws_endpoint == options.ws_endpoint
    }) {
        return Ok(started.browser.clone());
    }

    let (sender, receiver) = mpsc::channel();
    let wanted = options.clone();
    runtime.spawn(async move {
        // The test waits for the answer.
        let _ = sender.send(start(&wanted).await);
    });
    let (playwright, browser) = receiver
        .recv_timeout(Duration::from_mins(2))
        .map_err(|_| self::playwright("Playwright did not start a browser."))?
        .map_err(|error| thrown(&error))?;
    browsers.push(Started {
        browser_type: options.browser_type,
        headless: options.headless,
        channel: options.channel.clone(),
        ws_endpoint: options.ws_endpoint.clone(),
        browser: browser.clone(),
        _playwright: playwright,
    });

    Ok(browser)
}

async fn start(options: &PlaywrightOptions) -> playwright_rs::Result<(Playwright, Browser)> {
    let playwright = Playwright::launch().await?;
    let launcher: &Launcher = match options.browser_type {
        BrowserType::Chromium => playwright.chromium(),
        BrowserType::Firefox => playwright.firefox(),
        BrowserType::Webkit => playwright.webkit(),
    };
    let browser = if let Some(endpoint) = &options.ws_endpoint {
        launcher.connect(endpoint, None).await?
    } else {
        let mut launch = LaunchOptions::default().headless(options.headless);
        if let Some(channel) = &options.channel {
            launch = launch.channel(channel.clone());
        }
        launcher.launch_with_options(launch).await?
    };

    Ok((playwright, browser))
}
