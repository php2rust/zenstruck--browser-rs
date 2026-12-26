//! Upstream: zenstruck/browser tests/ConfigureBrowserTest.php

use php2rs_zenstruck_browser::{Browser as _, Htmlable as _, KernelBrowser, Result};

use crate::fixture::test_case::TestCase;

/// `browser()` of upstream's test case, which overrides that of `HasBrowser`.
fn page1_browser(case: &TestCase) -> Result<KernelBrowser> {
    case.browser()?.visit("/page1")
}

#[test]
fn browser_has_been_configured() -> Result<()> {
    page1_browser(&TestCase::web())?.assert_on("/page1")?;

    Ok(())
}
