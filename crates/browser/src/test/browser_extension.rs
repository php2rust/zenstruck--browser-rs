//! Upstream: zenstruck/browser src/Browser/Test/BrowserExtension.php src/Browser/Test/LegacyExtension.php

use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::IsTerminal as _;
use std::{env, fmt, fs, io};

use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::{PhpString, Value};
use symfony_dotenv::Globals;
use symfony_error_handler::error_renderer::file_link_formatter::FileLinkFormatter;
use symfony_framework_bundle::test::web_test_case::SharedClient;

use crate::Result;
use crate::assert::translate;
use crate::browser::{save_current_state, saved_artifacts};
use crate::core::Core;

/// A browser whose state the extension saves when a test fails.
pub trait RegisteredBrowser {
    /// The client: a browser replaces another one of the same client.
    fn client(&self) -> Option<&SharedClient>;

    /// Saves the current state.
    ///
    /// # Errors
    ///
    /// There is no response, or the file cannot be written.
    fn save_current_state(&self, filename: &str) -> Result<()>;

    /// The saved files, by their categories.
    fn saved_artifacts(&self) -> Vec<(String, Vec<String>)>;
}

impl RegisteredBrowser for Core {
    fn client(&self) -> Option<&SharedClient> {
        Some(self.session().client())
    }

    fn save_current_state(&self, filename: &str) -> Result<()> {
        save_current_state(self, filename)
    }

    fn saved_artifacts(&self) -> Vec<(String, Vec<String>)> {
        saved_artifacts(self)
    }
}

/// `None` until an extension starts.
type Registry = Option<Vec<Box<dyn RegisteredBrowser>>>;

thread_local! {
    static BROWSERS: RefCell<Registry> = const { RefCell::new(None) };
}

fn reset() {
    BROWSERS.with_borrow_mut(|browsers| {
        if let Some(browsers) = browsers {
            browsers.clear();
        }
    });
}

/// Registers a browser of the current test, if an extension started.
pub fn register_browser(browser: impl RegisteredBrowser + 'static) {
    BROWSERS.with_borrow_mut(|browsers| {
        let Some(browsers) = browsers else {
            return;
        };
        let is_same = |known: &dyn RegisteredBrowser| {
            known
                .client()
                .zip(browser.client())
                .is_some_and(|(known, new)| known.same(new))
        };
        match browsers.iter().position(|known| is_same(&**known)) {
            Some(position) => browsers[position] = Box::new(browser),
            None => browsers.push(Box::new(browser)),
        }
    });
}

/// The files that the browsers of a test saved, by their categories.
type Artifacts = Vec<(String, Vec<String>)>;

/// Saves the state of the browsers of a test that fails.
///
/// PHPUnit calls the PHP class. A Rust test harness, or a test, calls these
/// methods. The browsers are those of the current thread, because the tests
/// of a Rust program run in different threads.
#[derive(Default)]
pub struct BrowserExtension {
    saved_artifacts: Vec<(String, Artifacts)>,
}

impl fmt::Debug for BrowserExtension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrowserExtension").finish_non_exhaustive()
    }
}

impl BrowserExtension {
    /// `new BrowserExtension()`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `registerBrowser($browser)`.
    pub fn register_browser(browser: impl RegisteredBrowser + 'static) {
        register_browser(browser);
    }

    /// Before the first test: the extension registers the browsers from now.
    #[expect(
        clippy::unused_self,
        reason = "the method of an extension object, as in PHP"
    )]
    pub fn execute_before_first_test(&self) {
        BROWSERS.with_borrow_mut(|browsers| {
            browsers.get_or_insert_default();
        });
    }

    /// Before each test.
    #[expect(
        clippy::unused_self,
        reason = "the method of an extension object, as in PHP"
    )]
    pub fn execute_before_test(&self, _test: &str) {
        reset();
    }

    /// After each test: remembers the files that its browsers saved.
    pub fn execute_after_test(&mut self, test: &str) {
        let artifacts: Artifacts = BROWSERS.with_borrow(|browsers| {
            browsers
                .iter()
                .flatten()
                .flat_map(|browser| browser.saved_artifacts())
                .collect()
        });
        for (category, files) in artifacts.into_iter().filter(|(_, files)| !files.is_empty()) {
            let position = self
                .saved_artifacts
                .iter()
                .position(|(known, _)| known == test);
            let position = position.unwrap_or_else(|| {
                self.saved_artifacts.push((test.to_owned(), Vec::new()));
                self.saved_artifacts.len() - 1
            });
            let categories = &mut self.saved_artifacts[position].1;
            match categories.iter_mut().find(|(known, _)| *known == category) {
                Some((_, known)) => *known = files,
                None => categories.push((category, files)),
            }
        }
        reset();
    }

    /// After the last test: the list of the saved files, which PHP prints.
    #[must_use]
    pub fn execute_after_last_test(&self) -> String {
        let mut text = String::new();
        if self.saved_artifacts.is_empty() {
            return text;
        }
        let mut formatter = file_link_formatter();
        text.push_str("\n\nSaved Browser Artifacts:");
        for (test, categories) in &self.saved_artifacts {
            let _ = write!(text, "\n\n  {test}");
            for (category, artifacts) in categories {
                let _ = write!(text, "\n    {category}:");
                for artifact in artifacts {
                    let _ = write!(
                        text,
                        "\n      * {}",
                        hyperlink(formatter.as_mut(), artifact)
                    );
                }
            }
        }

        text
    }

    /// After an error of a test: saves the state of its browsers.
    #[expect(
        clippy::unused_self,
        reason = "the method of an extension object, as in PHP"
    )]
    pub fn execute_after_test_error(&self, test: &str, _message: &str) {
        save_browser_states(test, "error");
    }

    /// After a failure of a test: saves the state of its browsers.
    #[expect(
        clippy::unused_self,
        reason = "the method of an extension object, as in PHP"
    )]
    pub fn execute_after_test_failure(&self, test: &str, _message: &str) {
        save_browser_states(test, "failure");
    }
}

/// What makes links of files, for a terminal.
fn file_link_formatter() -> Option<FileLinkFormatter> {
    if !io::stdout().is_terminal() || env::var_os("NO_COLOR").is_some() {
        return None;
    }
    let globals = Globals::from_process(true);
    let name = "BROWSER_FILE_LINK_FORMAT".into();
    let format = [&globals.env, &globals.server]
        .into_iter()
        .find_map(|variables| variables.get(&name).and_then(Value::to_php_string))
        .unwrap_or_else(|| PhpString::from("file://%f#L%l"));

    Some(FileLinkFormatter::new(Some(format.as_bytes())))
}

fn hyperlink(formatter: Option<&mut FileLinkFormatter>, artifact: &str) -> String {
    let path =
        fs::canonicalize(artifact).map_or_default(|path| path.to_string_lossy().into_owned());
    let link = formatter
        .and_then(|formatter| formatter.format(path.as_bytes(), 1))
        .filter(|link| !link.is_empty());

    link.map_or_else(
        || artifact.to_owned(),
        |link| {
            format!(
                "\u{1b}]8;;{}\u{1b}\\{artifact}\u{1b}]8;;\u{1b}\\",
                link.to_string_lossy()
            )
        },
    )
}

fn save_browser_states(test: &str, kind: &str) {
    BROWSERS.with_borrow(|browsers| {
        let filename = format!("{kind}_{}", normalize_test_name(test));
        for (i, browser) in browsers.iter().flatten().enumerate() {
            // Swallow exceptions related to dumping the current state so as to not lose the
            // actual error or failure.
            let _ = browser.save_current_state(&format!("{filename}__{i}"));
        }
    });
}

fn normalize_test_name(name: &str) -> String {
    let normalize = |name: &str| {
        translate(
            name,
            &[
                ("\\".to_owned(), "-".to_owned()),
                (":".to_owned(), "_".to_owned()),
            ],
        )
    };
    if !name.contains("with data set") {
        return normalize(name);
    }

    // Try to match for a numeric data set index. If it didn't, match for a string one.
    let groups = [
        r"#^(?<test>[\w:\\]+) with data set \#(?<dataset>\d+)#",
        "#^(?<test>[\\w:\\\\]+) with data set \"(?<dataset>.*)\"#",
    ]
    .iter()
    .find_map(|pattern| {
        let groups = Pcre::new(pattern.as_bytes())
            .ok()?
            .captures_from(name.as_bytes(), 0)
            .ok()??;
        let text = |group: usize| {
            let span: Option<(usize, usize)> = groups.get(group).copied().flatten();
            span.and_then(|(start, end)| name.get(start..end))
                .unwrap_or_default()
                .to_owned()
        };

        Some((text(1), text(2)))
    });
    let Some((test, data_set)) = groups else {
        return String::new();
    };
    let data_set = Pcre::new(br"/\W+/")
        .ok()
        .and_then(|pattern| pattern.replace(data_set.as_bytes(), b"-").ok())
        .map_or_default(|text| String::from_utf8_lossy(&text).into_owned());

    format!("{}__data-set-{data_set}", normalize(&test))
}
