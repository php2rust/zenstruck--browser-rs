//! Upstream: zenstruck/browser tests/Fixture/CustomApiBrowser.php tests/Fixture/CustomHtmlBrowser.php tests/Fixture/AbstractApiBrowser.php tests/Fixture/LegacyKernelBrowser.php tests/Fixture/CustomHttpOptions.php tests/Fixture/TestComponent1.php tests/Fixture/TestComponent2.php

use php2rs_compatibility_tools::value::Value;
use php2rs_zenstruck_browser::{
    API_BROWSER, ApiMethods, Browser, ClassKind, Component, Core, HTML_BROWSER, Htmlable,
    HttpOptions, KERNEL_BROWSER, KernelBrowser, KernelBrowserMethods, Result, declare_class,
};

pub const CUSTOM_API_BROWSER: &str = "Zenstruck\\Browser\\Tests\\Fixture\\CustomApiBrowser";
pub const CUSTOM_HTML_BROWSER: &str = "Zenstruck\\Browser\\Tests\\Fixture\\CustomHtmlBrowser";
pub const ABSTRACT_API_BROWSER: &str = "Zenstruck\\Browser\\Tests\\Fixture\\AbstractApiBrowser";
pub const LEGACY_KERNEL_BROWSER: &str = "Zenstruck\\Browser\\Tests\\Fixture\\LegacyKernelBrowser";

pub fn declare_classes() {
    declare_class(CUSTOM_API_BROWSER, API_BROWSER, ClassKind::Concrete);
    declare_class(CUSTOM_HTML_BROWSER, HTML_BROWSER, ClassKind::Concrete);
    declare_class(ABSTRACT_API_BROWSER, API_BROWSER, ClassKind::Abstract);
    declare_class(LEGACY_KERNEL_BROWSER, KERNEL_BROWSER, ClassKind::Concrete);
}

#[derive(Clone, Debug)]
pub struct CustomApiBrowser(pub Core);

impl Browser for CustomApiBrowser {
    fn core(&self) -> &Core {
        &self.0
    }
}

impl ApiMethods for CustomApiBrowser {}

#[derive(Clone, Debug)]
pub struct CustomHtmlBrowser(pub Core);

impl Browser for CustomHtmlBrowser {
    fn core(&self) -> &Core {
        &self.0
    }
}

impl Htmlable for CustomHtmlBrowser {}

impl CustomHtmlBrowser {
    pub fn homepage(self) -> Result<Self> {
        self.visit("/page1")
    }
}

#[derive(Clone, Debug)]
pub struct LegacyKernelBrowser(pub Core);

impl Browser for LegacyKernelBrowser {
    fn core(&self) -> &Core {
        &self.0
    }
}

impl Htmlable for LegacyKernelBrowser {}

impl KernelBrowserMethods for LegacyKernelBrowser {
    fn post(self, url: &str, options: impl Into<HttpOptions>) -> Result<Self> {
        let options = options.into().with_header("X-Legacy", "yes");
        #[expect(deprecated, reason = "upstream's fixture calls its parent's method")]
        KernelBrowserMethods::post(KernelBrowser::from(self.0.clone()), url, options)?;

        Ok(self)
    }
}

impl LegacyKernelBrowser {
    pub fn configure_defaults(self) -> Self {
        self.0
            .set_default_http_options(HttpOptions::new().with_header("X-Legacy", "configured"));

        self
    }
}

pub struct CustomHttpOptions;

impl CustomHttpOptions {
    pub fn api(token: &str, json: impl Into<Value>) -> HttpOptions {
        HttpOptions::json(json).with_header("X-Token", token)
    }
}

pub struct TestComponent1 {
    browser: KernelBrowser,
}

impl Component for TestComponent1 {
    type Browser = KernelBrowser;

    fn new(browser: KernelBrowser) -> Self {
        Self { browser }
    }

    fn browser(&self) -> &KernelBrowser {
        &self.browser
    }

    fn pre_actions(&mut self) -> Result<()> {
        self.browser.clone().visit("/page1").map(drop)
    }

    fn pre_assertions(&mut self) -> Result<()> {
        self.browser.clone().assert_on("/page1").map(drop)
    }
}

impl TestComponent1 {
    pub fn assert_title(&self, expected: &str) -> Result<()> {
        self.browser()
            .clone()
            .assert_see_in("h1", expected)
            .map(drop)
    }
}

#[expect(clippy::struct_excessive_bools, reason = "upstream's two flags")]
pub struct TestComponent2 {
    browser: KernelBrowser,
    pub pre_actions_called: bool,
    pub pre_assertions_called: bool,
}

impl Component for TestComponent2 {
    type Browser = KernelBrowser;

    fn new(browser: KernelBrowser) -> Self {
        Self {
            browser,
            pre_actions_called: false,
            pre_assertions_called: false,
        }
    }

    fn browser(&self) -> &KernelBrowser {
        &self.browser
    }

    fn pre_actions(&mut self) -> Result<()> {
        self.pre_actions_called = true;

        Ok(())
    }

    fn pre_assertions(&mut self) -> Result<()> {
        self.pre_assertions_called = true;

        Ok(())
    }
}
