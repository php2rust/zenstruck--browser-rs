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
use php2rs_zenstruck_browser::test::HasBrowser;
use php2rs_zenstruck_browser::{ApiBrowser, KernelBrowser, Result};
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

/// Runs a test in the two test cases, as PHPUnit runs the tests of
/// upstream's trait `KernelBrowserTests`.
pub fn each_case(test: impl Fn(&TestCase) -> Result<()>) {
    for case in [TestCase::kernel(), TestCase::web()] {
        test(&case).expect("the test");
    }
}
