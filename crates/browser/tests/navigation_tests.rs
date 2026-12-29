//! Navigations that must be the same with and without Turbo.
//!
//! Upstream: zenstruck/browser tests/NavigationTests.php

#![cfg(feature = "playwright")]

use php2rs_zenstruck_browser::{Browser as _, Htmlable as _};

use crate::fixture::test_case::{BrowserCase, playwright_tests};

fn can_follow_a_link<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("advance link")?
            .assert_on("/nav/target")?
            .assert_see("navigation target")?;

        Ok(())
    });
}

fn can_follow_a_replace_link<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("replace link")?
            .assert_on("/nav/target")?
            .assert_see("navigation target")?;

        Ok(())
    });
}

fn can_follow_a_link_with_a_fragment<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("fragment link")?
            .assert_on("/nav/target#section")?
            .assert_see("navigation target")?;

        Ok(())
    });
}

fn can_follow_an_anchor_link<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("anchor link")?
            .assert_on("/nav#local")?
            .assert_see("navigation index")?;

        Ok(())
    });
}

fn can_follow_a_redirecting_link<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("redirect link")?
            .assert_on("/nav/target?redirected=1")?
            .assert_see_in("#query", "redirected=1")?;

        Ok(())
    });
}

fn can_follow_a_link_that_opts_out_of_turbo<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("opt out link")?
            .assert_on("/nav/target")?
            .assert_see("navigation target")?;

        Ok(())
    });
}

fn following_a_download_link_stays_on_the_page<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("download link")?
            .assert_on("/nav")?
            .assert_see("navigation index")?;

        Ok(())
    });
}

fn can_follow_a_link_to_a_page_that_requires_a_full_reload<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("reload link")?
            .assert_on("/nav/reload")?
            .assert_see("reloaded page")?;

        Ok(())
    });
}

fn can_submit_a_get_form<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .fill_field("Search", "turbo")?
            .click("search")?
            .assert_on("/nav/search?q=turbo")?
            .assert_see_in("#results", "results for: turbo")?;

        Ok(())
    });
}

fn can_submit_a_post_form_that_redirects<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .fill_field("Title", "my-title")?
            .click("create")?
            .assert_on("/nav/target?created=my-title")?
            .assert_see_in("#query", "created=my-title")?;

        Ok(())
    });
}

fn can_submit_a_post_form_that_fails_validation<C: BrowserCase>() {
    // no url assertion: without Turbo the browser is on /nav/create, Turbo renders it on /nav
    C::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("create")?
            .assert_see_in("#error", "title is required")?;

        Ok(())
    });
}

fn can_submit_a_form_that_redirects_back_to_the_same_page<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/nav/morph")?
            .assert_see_in("#name", "name: (none)")?
            .fill_field("Name", "kevin")?
            .click("save name")?
            .assert_on("/nav/morph")?
            .assert_see_in("#name", "name: kevin")?;

        Ok(())
    });
}

playwright_tests! {
    can_follow_a_link,
    can_follow_a_replace_link,
    can_follow_a_link_with_a_fragment,
    can_follow_an_anchor_link,
    can_follow_a_redirecting_link,
    can_follow_a_link_that_opts_out_of_turbo,
    following_a_download_link_stays_on_the_page,
    can_follow_a_link_to_a_page_that_requires_a_full_reload,
    can_submit_a_get_form,
    can_submit_a_post_form_that_redirects,
    can_submit_a_post_form_that_fails_validation,
    can_submit_a_form_that_redirects_back_to_the_same_page,
}
