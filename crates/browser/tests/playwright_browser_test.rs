//! The other tests of upstream's class are in `browser_tests`,
//! `navigation_tests` and `playwright_waiting_tests`.
//!
//! Upstream: zenstruck/browser tests/PlaywrightBrowserTest.php tests/Session/Playwright/CookieJarTest.php

#![cfg(feature = "playwright")]

use std::fs;

use php2rs_compatibility_tools::value::json;
use php2rs_zenstruck_browser::test::BrowserExtension;
use php2rs_zenstruck_browser::{Browser as _, Htmlable as _, PlaywrightBrowser};

use crate::fixture::test_case::{RealBrowserCase, playwright_tests};
use crate::support::{assert_fails, catch_var_dumper_output};

fn can_use_playwright_browser_as_typehint<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .using(|browser: PlaywrightBrowser| browser.visit("/page1"))?
            .assert_on("/page1")?;

        Ok(())
    });
}

fn a_kernel_exception_does_not_prevent_reusing_the_shared_browser<C: RealBrowserCase>() {
    C::each(|case| {
        let browser = case.browser()?.visit("/page1")?;

        browser
            .clone()
            .expect_exception("RuntimeException", Some("exception thrown"))
            .click("exception link")?;

        case.browser()?.visit("/page1")?.assert_see("h1 title")?;

        browser.visit("/page1")?.assert_see("h1 title")?;

        Ok(())
    });
}

fn extension_saves_a_screenshot_and_console_log_when_a_test_fails<C: RealBrowserCase>() {
    C::each(|case| {
        let extension = BrowserExtension::new();
        extension.execute_before_first_test();
        extension.execute_before_test("X::y");

        case.browser()?.visit("/javascript")?;

        extension.execute_after_test_error("X::y", "the error message");

        for file in [
            "source/error_X__y__0.html",
            "screenshots/error_X__y__0.png",
            "console-logs/error_X__y__0.log",
        ] {
            assert!(case.saved(file).is_file(), "{file}");
        }

        Ok(())
    });
}

fn can_take_screenshot<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .take_screenshot("screen.png")?;
        let picture = fs::read(case.saved("screenshots/screen.png")).unwrap();

        assert!(picture.starts_with(b"\x89PNG"));

        Ok(())
    });
}

fn can_wait<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/javascript")?
            .assert_not_see_in("#timeout-box", "Contents of timeout box")?
            .wait(600)?
            .assert_see_in("#timeout-box", "Contents of timeout box")?;

        Ok(())
    });
}

fn can_wait_until_visible_and_not_visible<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/javascript")?
            .assert_not_see_in("#timeout-box", "Contents of timeout box")?
            .wait_until_visible("#timeout-box")?
            .assert_see_in("#timeout-box", "Contents of timeout box")?
            .assert_not_see_in("#show-box", "Contents of show box")?
            .click("show")?
            .wait_until_visible("#show-box")?
            .assert_see_in("#show-box", "Contents of show box")?
            .assert_see_in("#hide-box", "Contents of hide box")?
            .click("hide")?
            .wait_until_not_visible("#hide-box")?
            .assert_not_see_in("#hide-box", "Contents of hide box")?
            .assert_see_in("#toggle-box", "Contents of toggle box")?
            .click("toggle")?
            .wait_until_not_visible("#toggle-box")?
            .assert_not_see_in("#toggle-box", "Contents of toggle box")?
            .click("toggle")?
            .wait_until_visible("#toggle-box")?
            .assert_see_in("#toggle-box", "Contents of toggle box")?;

        Ok(())
    });
}

fn can_wait_until_see_in_and_not_see_in<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/javascript")?
            .assert_not_see_in("#timeout-box", "Contents of timeout box")?
            .wait_until_see_in("#timeout-box", "timeout")?
            .assert_see_in("#timeout-box", "Contents of timeout box")?
            .assert_not_see_in("#show-box", "Contents of show box")?
            .click("show")?
            .wait_until_see_in("#show-box", "show")?
            .assert_see_in("#show-box", "Contents of show box")?
            .assert_see_in("#hide-box", "Contents of hide box")?
            .click("hide")?
            .wait_until_not_see_in("#hide-box", "hide")?
            .assert_not_see_in("#hide-box", "Contents of hide box")?
            .assert_not_see_in("#output", "some text")?
            .fill_field("input", "some text")?
            .click("submit")?
            .wait_until_see_in("#output", "some text")?
            .assert_see_in("#output", "some text")?
            .click("clear")?
            .wait_until_not_see_in("#output", "some text")?
            .assert_not_see_in("#output", "some text")?;

        Ok(())
    });
}

fn can_check_if_element_is_visible_and_not_visible<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/javascript")?
            .assert_visible("#hide-box")?
            .assert_not_visible("#show-box")?
            .assert_not_visible("#invalid-element")?;

        Ok(())
    });
}

fn can_save_console_log<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/javascript")?
            .click("log error")?
            .save_console_log("console.log")?;
        let contents = fs::read_to_string(case.saved("console-logs/console.log")).unwrap();

        assert!(contents.contains("\"type\": \"error\""), "{contents}");
        assert!(contents.contains("console.error message"), "{contents}");

        Ok(())
    });
}

fn can_dump_console_log_with_console_error<C: RealBrowserCase>() {
    C::each(|case| {
        let output = catch_var_dumper_output(|| {
            case.browser()?
                .visit("/javascript")?
                .click("log error")?
                .dump_console_log()
                .map(drop)
        })?;

        assert!(format!("{output:?}").contains("console.error message"));

        Ok(())
    });
}

fn can_save_and_dump_console_log_with_an_uncaught_error<C: RealBrowserCase>() {
    C::each(|case| {
        let browser = case
            .browser()?
            .visit("/javascript")?
            .click("throw error")?
            .visit("/page1")?;

        let output = catch_var_dumper_output(|| browser.clone().dump_console_log().map(drop))?;
        browser.save_console_log("page-errors.log")?;
        let contents = fs::read_to_string(case.saved("console-logs/page-errors.log")).unwrap();

        assert!(contents.contains("\"type\": \"pageerror\""), "{contents}");
        assert!(
            contents.contains("Error: error object message"),
            "{contents}"
        );
        assert_eq!(
            output[0],
            json::decode_assoc(contents.as_bytes(), 512, false).unwrap()
        );

        Ok(())
    });
}

fn cannot_follow_invisible_link<C: RealBrowserCase>() {
    C::each(|case| {
        assert_fails(
            case.browser()?
                .visit("/javascript")?
                .click("invisible link"),
            "Clickable element \"invisible link\" is not visible.",
        );

        Ok(())
    });
}

fn can_double_click_an_element<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .click("#double-click-link a")?
            .assert_on("/page1")?;

        case.browser()?
            .visit("/page1")?
            .double_click("#double-click-link a")?
            .assert_on("/page2")?;

        Ok(())
    });
}

fn context_menu_on_element<C: RealBrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .click("#double-click-link a")?
            .assert_on("/page1")?;

        case.browser()?
            .visit("/page1")?
            .right_click("#context-menu-link a")?
            .assert_on("/page2")?;

        Ok(())
    });
}

playwright_tests! {
    can_use_playwright_browser_as_typehint,
    a_kernel_exception_does_not_prevent_reusing_the_shared_browser,
    extension_saves_a_screenshot_and_console_log_when_a_test_fails,
    can_take_screenshot,
    can_wait,
    can_wait_until_visible_and_not_visible,
    can_wait_until_see_in_and_not_see_in,
    can_check_if_element_is_visible_and_not_visible,
    can_save_console_log,
    can_dump_console_log_with_console_error,
    can_save_and_dump_console_log_with_an_uncaught_error,
    cannot_follow_invisible_link,
    can_double_click_an_element,
    context_menu_on_element,
}
