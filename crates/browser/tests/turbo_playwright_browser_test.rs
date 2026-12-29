//! The tests that need Turbo. The other tests of `PlaywrightBrowser` run
//! again with Turbo in every page.
//!
//! Upstream: zenstruck/browser tests/TurboPlaywrightBrowserTest.php

#![cfg(feature = "playwright")]

use php2rs_compatibility_tools::value::Handle;
use php2rs_zenstruck_browser::{Browser as _, Htmlable as _};

use crate::fixture::test_case::{BrowserCase as _, PlaywrightCase};

type Case = PlaywrightCase<true>;

#[test]
#[ignore = "needs a real browser"]
fn turbo_is_loaded() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav")?
            .assert_see_in("#turbo-status", "turbo active")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn visits_keep_permanent_elements() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav")?
            .fill_field("Permanent", "kept")?
            .click("advance link")?
            .assert_on("/nav/target")?
            .assert_field_equals("Permanent", "kept")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn can_follow_a_turbo_method_link() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav")?
            .click("delete link")?
            .assert_on("/nav/target?deleted=1")?
            .assert_see_in("#query", "deleted=1")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn link_inside_a_frame_only_updates_the_frame() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .click("frame link")?
            .assert_on("/nav/frames")?
            .assert_see_in("#frame1", "frame1 content loaded")?
            .assert_see("outside frame")?
            .assert_not_see("outside of the frames")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn link_outside_a_frame_can_target_it() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .click("outside link targeting frame")?
            .assert_on("/nav/frames")?
            .assert_see_in("#frame1", "frame1 content loaded")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn link_inside_a_frame_can_target_the_whole_page() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .click("top link")?
            .assert_on("/nav/target")?
            .assert_see("navigation target")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn advancing_frame_updates_the_url() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .click("advancing frame link")?
            .assert_on("/nav/frames/content")?
            .assert_see_in("#advance-frame", "advance-frame content loaded")?
            .assert_see("outside frame")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn frame_missing_from_the_response_shows_an_error() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .click("missing frame link")?
            .assert_on("/nav/frames")?
            .assert_see_in("#missing-frame", "Content missing")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn can_submit_a_form_inside_a_frame() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .fill_field("Frame Title", "framed")?
            .click("save in frame")?
            .assert_on("/nav/frames")?
            .assert_see_in("#form-frame", "form-frame content loaded framed")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn eager_frame_loads_its_source() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .assert_see_in("#eager-frame", "eager-frame content loaded")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn lazy_frame_loads_its_source_when_scrolled_into_view() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/frames")?
            .assert_see_in("#lazy-frame", "lazy frame loading")?
            .click("#lazy-frame")?
            .assert_see_in("#lazy-frame", "lazy-frame content loaded")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn form_response_can_stream_a_removal() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/streams")?
            .assert_see_element("#item-2")?
            .click("remove stream")?
            .assert_on("/nav/streams")?
            .assert_not_see_element("#item-2")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn form_response_can_stream_a_page_refresh() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/streams")?
            .assert_see_in("#refreshes", "refreshes: 0")?
            .click("refresh stream")?
            .assert_on("/nav/streams")?
            .assert_see_in("#refreshes", "refreshes: 1")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn stream_element_added_to_the_page_is_applied() {
    Case::each(|case| {
        case.browser()?
            .visit("/nav/streams")?
            .click("inline stream")?
            .assert_see_in("#message", "inline message")?;

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn can_accept_a_turbo_confirmation() {
    Case::each(|case| {
        let browser = case.browser()?.visit("/nav")?;
        let confirmation = Handle::new(None);
        let page = browser.driver().page().clone();
        let seen = confirmation.clone();
        browser.driver().run(async move {
            page.on_dialog(move |dialog| {
                seen.with_mut(|seen| *seen = Some(dialog.message().to_owned()));

                async move { dialog.accept(None).await }
            })
            .await
            .map(drop)
        })?;

        browser
            .click("confirm link")?
            .assert_on("/nav/target")?
            .assert_see("navigation target")?;

        assert_eq!(
            confirmation.with(Clone::clone).as_deref(),
            Some("Are you sure?")
        );

        Ok(())
    });
}

#[test]
#[ignore = "needs a real browser"]
fn form_response_can_stream_into_the_page() {
    Case::each(|case| {
        for (button, selector, expected) in [
            ("append stream", "#items li:last-child", "appended item"),
            ("prepend stream", "#items li:first-child", "prepended item"),
            ("replace stream", "#item-1", "replaced item"),
            ("update stream", "#message", "updated message"),
            ("before stream", "#items li:first-child", "before item"),
            ("after stream", "#items li:nth-child(2)", "after item"),
        ] {
            case.browser()?
                .visit("/nav/streams")?
                .click(button)?
                .assert_on("/nav/streams")?
                .assert_see_in(selector, expected)?;
        }

        Ok(())
    });
}
