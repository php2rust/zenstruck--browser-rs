//! The two test cases of upstream's browser tests: a `KernelTestCase` and a
//! `WebTestCase` over the test kernel, each with its own directory and its
//! own variables of the environment.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the kernel API shares the globals (Arc)"
)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::{env, fs, process, thread};

use php2rs_compatibility_tools::value::{PhpArray, Value};
#[cfg(feature = "playwright")]
use php2rs_zenstruck_browser::PlaywrightBrowser;
#[cfg(feature = "playwright")]
use php2rs_zenstruck_browser::playwright::{Assets, PlaywrightOptions};
use php2rs_zenstruck_browser::test::HasBrowser;
use php2rs_zenstruck_browser::{ApiBrowser, Browser, Htmlable, KernelBrowser, Result};
use symfony_dependency_injection::exception;
use symfony_dependency_injection::kernel::AbstractKernel;
use symfony_dotenv::Globals;
use symfony_framework_bundle::kernel::MicroKernel;
use symfony_framework_bundle::test::{
    KernelTestCase, KernelTestCaseHooks, TestKernel, WebTestCase,
};
use symfony_http_kernel::kernel::Kernel as BaseKernel;

use super::{browsers, kernel};

struct Hooks {
    root: PathBuf,
    globals: Arc<Mutex<Globals>>,
}

impl KernelTestCaseHooks for Hooks {
    fn class(&self) -> &'static str {
        "KernelBrowserTest"
    }

    fn new_kernel(
        &self,
        _class: &str,
        environment: &str,
        debug: bool,
    ) -> Option<exception::Result<TestKernel>> {
        let subclass = BaseKernel::wrap(MicroKernel::new(kernel::Kernel::new(&self.root)));
        let globals = Arc::clone(&self.globals);

        Some(
            AbstractKernel::with_globals(environment, debug, subclass, globals)
                .map(|kernel| kernel as TestKernel),
        )
    }
}

enum Case {
    Kernel(KernelTestCase<Hooks>),
    Web(WebTestCase<Hooks>),
}

/// A test case, whose directory is gone after it.
pub struct TestCase {
    case: Case,
    root: PathBuf,
    globals: Arc<Mutex<Globals>>,
}

impl TestCase {
    fn new(case: impl FnOnce(KernelTestCase<Hooks>) -> Case) -> Self {
        static CASES: AtomicUsize = AtomicUsize::new(0);
        let number = CASES.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!("php2rs-browser-{}-{number}", process::id()));
        fs::create_dir_all(&root).expect("a directory");
        let root = root.canonicalize().expect("a directory");
        // Windows does not accept `/` in its long form of a path.
        let root = root
            .to_str()
            .and_then(|root| root.strip_prefix(r"\\?\"))
            .map(|root| PathBuf::from(root.replace('\\', "/")))
            .unwrap_or(root);
        let mut globals = Globals::new();
        for (name, value) in [
            ("KERNEL_CLASS", kernel::CLASS),
            ("SHELL_VERBOSITY", "-1"),
            (
                "BROWSER_SOURCE_DIR",
                &*root.join("source").to_string_lossy(),
            ),
        ] {
            globals.server.insert(name, Value::string(value));
        }
        let globals = Arc::new(Mutex::new(globals));
        let hooks = Hooks {
            root: root.clone(),
            globals: Arc::clone(&globals),
        };
        browsers::declare_classes();

        Self {
            case: case(KernelTestCase::with_globals(hooks, Arc::clone(&globals))),
            root,
            globals,
        }
    }

    /// `KernelBrowserKernelTestCaseTest`.
    pub fn kernel() -> Self {
        Self::new(Case::Kernel)
    }

    /// `KernelBrowserWebTestCaseTest`.
    pub fn web() -> Self {
        Self::new(|case| Case::Web(WebTestCase::new(case)))
    }

    /// `KernelTestCase`.
    pub fn base(&self) -> &impl HasKernel {
        match &self.case {
            Case::Kernel(case) => case,
            Case::Web(case) => &**case,
        }
    }

    fn has_browser(&self) -> &dyn HasBrowser {
        match &self.case {
            Case::Kernel(case) => case,
            Case::Web(case) => case,
        }
    }

    /// `$_SERVER[$name] = $value`.
    pub fn set_server(&self, name: &str, value: &str) {
        let mut globals = self.globals.lock().expect("the globals");
        globals.server.insert(name, Value::string(value));
    }

    /// `$this->browser()`.
    pub fn browser(&self) -> Result<KernelBrowser> {
        self.has_browser()
            .browser(&PhpArray::new(), &PhpArray::new())
    }

    /// `$this->htmlBrowser()`.
    pub fn html_browser(&self) -> Result<KernelBrowser> {
        self.has_browser()
            .html_browser(&PhpArray::new(), &PhpArray::new())
    }

    /// `$this->apiBrowser()`.
    pub fn api_browser(&self) -> Result<ApiBrowser> {
        self.api_browser_with(&PhpArray::new(), &PhpArray::new())
    }

    /// `$this->apiBrowser($options, $server)`.
    pub fn api_browser_with(&self, options: &PhpArray, server: &PhpArray) -> Result<ApiBrowser> {
        self.has_browser().api_browser(options, server)
    }

    /// The file below `BROWSER_SOURCE_DIR`.
    pub fn source(&self, name: &str) -> PathBuf {
        self.root.join("source").join(name)
    }
}

/// What a test reads of a `KernelTestCase`.
pub trait HasKernel {
    /// `static::bootKernel()`.
    fn start_kernel(&self) -> TestKernel;

    /// `static::$kernel`.
    fn current_kernel(&self) -> Option<TestKernel>;
}

impl HasKernel for KernelTestCase<Hooks> {
    fn start_kernel(&self) -> TestKernel {
        self.boot_kernel(&PhpArray::new()).expect("bootKernel()")
    }

    fn current_kernel(&self) -> Option<TestKernel> {
        self.kernel()
    }
}

impl Drop for TestCase {
    fn drop(&mut self) {
        let result = match &self.case {
            Case::Kernel(case) => case.tear_down(),
            Case::Web(case) => case.tear_down(),
        };
        let _ = fs::remove_dir_all(&self.root);
        if !thread::panicking() {
            result.expect("tearDown()");
        }
    }
}

/// A test case for the tests of upstream's trait `BrowserTests`.
pub trait BrowserCase {
    /// What `$this->browser()` gives.
    type Browser: Browser + Htmlable + 'static;

    /// `$this->browser()`.
    fn browser(&self) -> Result<Self::Browser>;

    /// The file below `BROWSER_SOURCE_DIR`.
    fn source(&self, name: &str) -> PathBuf;

    /// Runs a test in each test case of this kind.
    fn each(test: impl Fn(&Self) -> Result<()>);
}

impl BrowserCase for TestCase {
    type Browser = KernelBrowser;

    fn browser(&self) -> Result<KernelBrowser> {
        Self::browser(self)
    }

    fn source(&self, name: &str) -> PathBuf {
        Self::source(self, name)
    }

    fn each(test: impl Fn(&Self) -> Result<()>) {
        each_case(test);
    }
}

/// `PlaywrightBrowserTest`, and, with Turbo, `TurboPlaywrightBrowserTest`.
#[cfg(feature = "playwright")]
pub struct PlaywrightCase<const TURBO: bool>(TestCase);

#[cfg(feature = "playwright")]
impl<const TURBO: bool> PlaywrightCase<TURBO> {
    /// The variables `PLAYWRIGHT_*` of the process select the browser.
    pub fn new() -> Self {
        let case = TestCase::kernel();
        for (name, directory) in [
            ("BROWSER_SCREENSHOT_DIR", "screenshots"),
            ("BROWSER_CONSOLE_LOG_DIR", "console-logs"),
        ] {
            case.set_server(name, &case.root.join(directory).to_string_lossy());
        }
        for (name, value) in env::vars().filter(|(name, _)| name.starts_with("PLAYWRIGHT_")) {
            case.set_server(&name, &value);
        }
        kernel::set_turbo(TURBO);

        Self(case)
    }
}

/// What only the tests of `PlaywrightBrowser` use.
#[cfg(feature = "playwright")]
pub trait RealBrowserCase: BrowserCase<Browser = PlaywrightBrowser> {
    /// `$_SERVER[$name] = $value`.
    fn set_server(&self, name: &str, value: &str);

    /// The file that a browser saved.
    fn saved(&self, name: &str) -> PathBuf;
}

#[cfg(feature = "playwright")]
impl<const TURBO: bool> RealBrowserCase for PlaywrightCase<TURBO> {
    fn set_server(&self, name: &str, value: &str) {
        self.0.set_server(name, value);
    }

    fn saved(&self, name: &str) -> PathBuf {
        self.0.root.join(name)
    }
}

#[cfg(feature = "playwright")]
impl<const TURBO: bool> Drop for PlaywrightCase<TURBO> {
    fn drop(&mut self) {
        kernel::set_turbo(false);
    }
}

#[cfg(feature = "playwright")]
impl<const TURBO: bool> BrowserCase for PlaywrightCase<TURBO> {
    type Browser = PlaywrightBrowser;

    fn browser(&self) -> Result<PlaywrightBrowser> {
        let mut options = PlaywrightOptions::from_environment(&self.0.globals.lock().unwrap());
        // The configuration of upstream's kernel.
        options.assets = Assets {
            public_roots: vec![concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/files").into()],
            prefixes: vec!["/turbo.js".to_owned()],
        };

        self.0.has_browser().playwright_browser_with(options)
    }

    fn source(&self, name: &str) -> PathBuf {
        self.0.source(name)
    }

    fn each(test: impl Fn(&Self) -> Result<()>) {
        test(&Self::new()).expect("the test");
    }
}

/// Runs each test for the browsers over a kernel, and, with a real browser,
/// for `PlaywrightBrowser`, without and with Turbo.
macro_rules! browser_tests {
    ($($name:ident),* $(,)?) => {
        mod kernel {
            use crate::fixture::test_case::TestCase;

            $(
                #[test]
                fn $name() {
                    super::$name::<TestCase>();
                }
            )*
        }

        playwright_tests! { $($name),* }
    };
}

/// Runs each test for `PlaywrightBrowser`, without and with Turbo.
macro_rules! playwright_tests {
    ($($name:ident),* $(,)?) => {
        #[cfg(feature = "playwright")]
        mod playwright {
            use crate::fixture::test_case::PlaywrightCase;

            $(
                #[test]
                #[ignore = "needs a real browser"]
                fn $name() {
                    super::$name::<PlaywrightCase<false>>();
                }
            )*
        }

        #[cfg(feature = "playwright")]
        mod turbo {
            use crate::fixture::test_case::PlaywrightCase;

            $(
                #[test]
                #[ignore = "needs a real browser"]
                fn $name() {
                    super::$name::<PlaywrightCase<true>>();
                }
            )*
        }
    };
}

pub(crate) use browser_tests;
pub(crate) use playwright_tests;

/// Runs a test in the two test cases, as PHPUnit runs the tests of
/// upstream's trait `KernelBrowserTests`.
pub fn each_case(test: impl Fn(&TestCase) -> Result<()>) {
    for case in [TestCase::kernel(), TestCase::web()] {
        test(&case).expect("the test");
    }
}
