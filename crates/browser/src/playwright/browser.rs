//! Upstream: zenstruck/browser src/Browser/PlaywrightBrowser.php

#![expect(
    clippy::disallowed_types,
    reason = "the browser and the test share the globals"
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, fmt, fs};

use php2rs_compatibility_tools::value::json::{JSON_PRETTY_PRINT, JSON_THROW_ON_ERROR, encode};
use php2rs_compatibility_tools::value::numeric::int_cast;
use php2rs_compatibility_tools::value::{Handle, PhpArray, Value};
use playwright_rs::protocol::WaitForState;
use playwright_rs::{Locator, WaitForOptions};
use symfony_dotenv::Globals;
use symfony_filesystem::Filesystem;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_http_kernel::exception::to_thrown;

use super::driver::PlaywrightDriver;
use super::error::playwright;
use super::options::PlaywrightOptions;
use crate::browser::{save_current_state, saved_artifacts};
use crate::core::Core;
use crate::error::runtime;
use crate::json::encode_exception;
use crate::mink::TraversableElement as _;
use crate::session::{Session, var_dump};
use crate::test::RegisteredBrowser;
use crate::{Browser, Htmlable, Result};

/// The files that the browser saved.
#[derive(Default)]
struct Saved {
    screenshots: Vec<String>,
    console_logs: Vec<String>,
}

/// A browser that controls a real browser, such as Chrome: the scripts of a
/// page run.
///
/// The actions wait for their element, and the assertions wait until they are
/// correct: see [`Self::timeout`].
#[derive(Clone)]
pub struct PlaywrightBrowser {
    core: Core,
    driver: PlaywrightDriver,
    saved: Handle<Saved>,
}

impl fmt::Debug for PlaywrightBrowser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaywrightBrowser")
            .field("core", &self.core)
            .finish_non_exhaustive()
    }
}

impl Browser for PlaywrightBrowser {
    fn core(&self) -> &Core {
        &self.core
    }

    fn save_current_state(&self, filename: &str) -> Result<()> {
        RegisteredBrowser::save_current_state(self, filename)
    }

    fn saved_artifacts(&self) -> Vec<(String, Vec<String>)> {
        RegisteredBrowser::saved_artifacts(self)
    }
}

impl Htmlable for PlaywrightBrowser {}

impl RegisteredBrowser for PlaywrightBrowser {
    fn client(&self) -> Option<&SharedClient> {
        Some(self.core.session().client())
    }

    fn save_current_state(&self, filename: &str) -> Result<()> {
        save_current_state(&self.core, filename)?;
        self.clone()
            .take_screenshot(&format!("{filename}.png"))?
            .save_console_log(&format!("{filename}.log"))
            .map(drop)
    }

    fn saved_artifacts(&self) -> Vec<(String, Vec<String>)> {
        let mut artifacts = saved_artifacts(&self.core);
        self.saved.with(|saved| {
            artifacts.push(("Saved Console Logs".to_owned(), saved.console_logs.clone()));
            artifacts.push(("Saved Screenshots".to_owned(), saved.screenshots.clone()));
        });

        artifacts
    }
}

/// Each method gives an error when Playwright cannot make the action, or
/// when the kernel throws an exception.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
impl PlaywrightBrowser {
    /// `new $class($client, $options)`, over the kernel of `client`.
    ///
    /// The options are those of [`Core::new`], `screenshot_dir`,
    /// `console_log_dir` and `default_timeout`.
    pub fn new(
        class: &str,
        client: SharedClient,
        playwright: PlaywrightOptions,
        options: PhpArray,
        globals: Arc<Mutex<Globals>>,
    ) -> Result<Self> {
        let driver = PlaywrightDriver::new(client, playwright)?;
        let timeout = options
            .get(&"default_timeout".into())
            .filter(|timeout| !timeout.is_null())
            .map_or(2000, int_cast);
        driver.timeout(timeout)?;

        Ok(Self {
            core: Core::with_session(class, Session::new(driver.clone()), options, globals),
            driver,
            saved: Handle::new(Saved::default()),
        })
    }

    /// The driver, whose page has all the functions of Playwright.
    #[must_use]
    pub const fn driver(&self) -> &PlaywrightDriver {
        &self.driver
    }

    /// The page shows the element.
    pub fn assert_visible(self, selector: &str) -> Result<Self> {
        self.session().assert()?.element_visible(selector, false)?;

        Ok(self)
    }

    /// The page does not show the element, or does not have it.
    pub fn assert_not_visible(self, selector: &str) -> Result<Self> {
        self.session().assert()?.element_visible(selector, true)?;

        Ok(self)
    }

    /// How long an action waits for its element, and an assertion until it
    /// is correct.
    pub fn timeout(self, milliseconds: i64) -> Result<Self> {
        self.driver.timeout(milliseconds)?;

        Ok(self)
    }

    /// Waits. The kernel answers the requests of the page.
    pub fn wait(self, milliseconds: u64) -> Result<Self> {
        self.driver.wait(Duration::from_millis(milliseconds))?;

        Ok(self)
    }

    fn wait_for(self, selector: &str, state: WaitForState) -> Result<Self> {
        let element: Locator = self.driver.page().locator(selector).first();
        let options = WaitForOptions::builder().state(state).build();
        self.driver
            .run(async move { element.wait_for(options).await })?;

        Ok(self)
    }

    /// Waits until the page shows the element.
    pub fn wait_until_visible(self, selector: &str) -> Result<Self> {
        self.wait_for(selector, WaitForState::Visible)
    }

    /// Waits until the page does not show the element.
    pub fn wait_until_not_visible(self, selector: &str) -> Result<Self> {
        self.wait_for(selector, WaitForState::Hidden)
    }

    fn wait_for_text(self, condition: &str, selector: &str, expected: &str) -> Result<Self> {
        let script = format!(
            "() => {{ const el = document.querySelector({}); const text = {}; return {condition}; \
             }}",
            serde_json::Value::from(selector),
            serde_json::Value::from(expected),
        );
        let page = self.driver.page().clone();
        self.driver
            .run(async move { page.wait_for_function(&script, None).await.map(drop) })?;

        Ok(self)
    }

    /// Waits until the element shows the text.
    pub fn wait_until_see_in(self, selector: &str, expected: &str) -> Result<Self> {
        self.wait_for_text(
            "null !== el && el.checkVisibility() && el.textContent.includes(text)",
            selector,
            expected,
        )
    }

    /// Waits until the element does not show the text.
    pub fn wait_until_not_see_in(self, selector: &str, expected: &str) -> Result<Self> {
        self.wait_for_text(
            "null === el || !el.checkVisibility() || !el.textContent.includes(text)",
            selector,
            expected,
        )
    }

    /// Stops the test and opens Playwright's inspector. The browser must not
    /// be headless.
    pub fn pause(self) -> Result<Self> {
        let page = self.driver.page().clone();
        self.driver.run(async move { page.pause().await })?;

        Ok(self)
    }

    fn file(&self, option: &str, filename: &str) -> String {
        self.core
            .options()
            .get(&option.into())
            .filter(|directory| directory.is_truthy())
            .and_then(Value::to_php_string)
            .map_or_else(
                || filename.to_owned(),
                |directory| {
                    format!(
                        "{}/{}",
                        directory.to_string_lossy().trim_end_matches('/'),
                        filename.trim_start_matches('/')
                    )
                },
            )
    }

    /// Saves a picture of the page in the option `screenshot_dir`.
    pub fn take_screenshot(self, filename: &str) -> Result<Self> {
        let filename = self.file("screenshot_dir", filename);
        self.saved
            .with_mut(|saved| saved.screenshots.push(filename.clone()));
        let page = self.driver.page().clone();
        let picture = self
            .driver
            .run(async move { page.screenshot(None).await })?;
        write(&absolute(&filename)?, &picture)?;

        Ok(self)
    }

    /// Saves what the page wrote to the console, in the option
    /// `console_log_dir`.
    pub fn save_console_log(self, filename: &str) -> Result<Self> {
        let filename = self.file("console_log_dir", filename);
        let log = self.driver.console()?;
        let flags = JSON_PRETTY_PRINT | JSON_THROW_ON_ERROR;
        let log = encode(&Value::Array(PhpArray::list(log)), flags, 512)
            .map_err(encode_exception)?
            .json
            .unwrap_or_default();
        self.saved
            .with_mut(|saved| saved.console_logs.push(filename.clone()));
        Filesystem::new()
            .dump_file(filename.as_bytes(), log.as_bytes())
            .map_err(|error| to_thrown(&error))?;

        Ok(self)
    }

    /// Dumps what the page wrote to the console.
    pub fn dump_console_log(self) -> Result<Self> {
        let log = self.driver.console()?;
        var_dump(&Value::Array(PhpArray::list(log)))?;

        Ok(self)
    }

    /// Dumps what the page wrote to the console, and ends the process.
    pub fn dd_console_log(self) -> Result<()> {
        let browser = self.dump_console_log()?;
        browser.session().exit()
    }

    /// Saves a picture of the page, and ends the process.
    #[expect(clippy::print_stdout, reason = "upstream writes the name")]
    pub fn dd_screenshot(self, filename: &str) -> Result<()> {
        let browser = self.take_screenshot(filename)?;
        let filename = browser
            .saved
            .with(|saved| saved.screenshots.last().cloned())
            .unwrap_or_default();
        println!("\n\nScreenshot saved as \"{filename}\".\n");
        browser.session().exit()
    }

    /// Clicks an element two times.
    pub fn double_click(self, selector: &str) -> Result<Self> {
        let element = self.get_clickable_element(selector)?;
        self.driver.double_click(element.xpath())?;

        Ok(self)
    }

    /// Clicks an element with the right button.
    pub fn right_click(self, selector: &str) -> Result<Self> {
        let element = self.get_clickable_element(selector)?;
        self.driver.right_click(element.xpath())?;

        Ok(self)
    }
}

fn absolute(filename: &str) -> Result<PathBuf> {
    env::current_dir()
        .map(|directory| directory.join(filename))
        .map_err(|error| runtime(error.to_string()))
}

fn write(file: &Path, content: &[u8]) -> Result<()> {
    file.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(file, content))
        .map_err(|error| playwright(format!("Cannot write \"{}\": {error}", file.display())))
}
