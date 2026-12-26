//! Upstream: zenstruck/browser src/Browser/Test/HasBrowser.php

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the browsers and the test case share the globals"
)]

use std::sync::{Arc, Mutex, PoisonError};

use php2rs_compatibility_tools::value::{Handle, PhpArray, Value};
use symfony_dependency_injection::exception::to_thrown;
use symfony_dotenv::Globals;
use symfony_framework_bundle::kernel_browser::KernelBrowser as SymfonyKernelBrowser;
use symfony_framework_bundle::test::kernel_test_case::{KernelTestCase, KernelTestCaseHooks};
use symfony_framework_bundle::test::web_test_case::{SharedClient, WebTestCase};

use super::register_browser;
use crate::core::{Core, api_class, html_class};
use crate::error::runtime;
use crate::{ApiBrowser, KernelBrowser, Result};

/// The browsers of a test case.
pub trait HasBrowser {
    /// The variables of the environment of the test case.
    fn browser_globals(&self) -> Arc<Mutex<Globals>>;

    /// The client of a kernel that starts now.
    ///
    /// # Errors
    ///
    /// The kernel does not start, or its test client is not enabled.
    fn browser_client(&self, options: &PhpArray, server: &PhpArray) -> Result<SharedClient>;

    /// A browser for pages, whose class is `KERNEL_BROWSER_CLASS`.
    ///
    /// `options` are the options of the kernel, and `server` the server
    /// variables of the requests.
    ///
    /// # Errors
    ///
    /// Those of [`Self::browser_client`], or the class is not correct.
    fn browser(&self, options: &PhpArray, server: &PhpArray) -> Result<KernelBrowser> {
        let class = with(&self.browser_globals(), html_class)?;

        self.create_browser(&class, options, server)
            .map(KernelBrowser::from_core)
    }

    /// [`Self::browser`].
    ///
    /// # Errors
    ///
    /// Those of [`Self::browser`].
    fn html_browser(&self, options: &PhpArray, server: &PhpArray) -> Result<KernelBrowser> {
        self.browser(options, server)
    }

    /// A browser for an API, whose class is `API_BROWSER_CLASS`.
    ///
    /// # Errors
    ///
    /// Those of [`Self::browser`].
    fn api_browser(&self, options: &PhpArray, server: &PhpArray) -> Result<ApiBrowser> {
        let class = with(&self.browser_globals(), api_class)?;

        self.create_browser(&class, options, server)
            .map(ApiBrowser::from_core)
    }

    /// A browser of the class.
    ///
    /// # Errors
    ///
    /// Those of [`Self::browser_client`].
    fn create_browser(&self, class: &str, options: &PhpArray, server: &PhpArray) -> Result<Core> {
        let globals = self.browser_globals();
        let browser_options = with(&globals, browser_options);
        let client = self.browser_client(options, server)?;
        let core = Core::new(class, client, browser_options, globals);
        register_browser(core.clone());

        Ok(core)
    }
}

fn with<R>(globals: &Mutex<Globals>, callback: impl FnOnce(&Globals) -> R) -> R {
    callback(&globals.lock().unwrap_or_else(PoisonError::into_inner))
}

fn browser_options(globals: &Globals) -> PhpArray {
    let variable = |name: &str, default: Value| {
        globals
            .server
            .get(&name.into())
            .filter(|value| !value.is_null())
            .cloned()
            .unwrap_or(default)
    };
    let mut options = PhpArray::new();
    options.insert(
        "source_dir",
        variable("BROWSER_SOURCE_DIR", Value::string("./var/browser/source")),
    );
    options.insert(
        "source_debug",
        variable("BROWSER_SOURCE_DEBUG", Value::Bool(false)),
    );
    options.insert(
        "follow_redirects",
        variable("BROWSER_FOLLOW_REDIRECTS", Value::Bool(true)),
    );
    options.insert(
        "catch_exceptions",
        variable("BROWSER_CATCH_EXCEPTIONS", Value::Bool(true)),
    );

    options
}

impl<H: KernelTestCaseHooks> HasBrowser for WebTestCase<H> {
    fn browser_globals(&self) -> Arc<Mutex<Globals>> {
        self.globals_handle()
    }

    fn browser_client(&self, options: &PhpArray, server: &PhpArray) -> Result<SharedClient> {
        self.ensure_kernel_shutdown().map_err(to_thrown)?;

        self.create_client(options, server).map_err(to_thrown)
    }
}

impl<H: KernelTestCaseHooks> HasBrowser for KernelTestCase<H> {
    fn browser_globals(&self) -> Arc<Mutex<Globals>> {
        self.globals_handle()
    }

    fn browser_client(&self, options: &PhpArray, server: &PhpArray) -> Result<SharedClient> {
        // reboot kernel before starting browser
        let kernel = self.boot_kernel(options).map_err(to_thrown)?;
        let has_client = self
            .with_test_container(|container| container.has("test.client"))
            .map_err(to_thrown)?;
        if !has_client {
            return Err(runtime("The Symfony test client is not enabled."));
        }
        let class = self.class().unwrap_or_default();
        let mut client =
            SymfonyKernelBrowser::browser(&class, kernel, &PhpArray::new(), None, None);
        client.set_server_parameters(server);

        Ok(Handle::new(client))
    }
}
