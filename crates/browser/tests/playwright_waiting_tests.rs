//! Upstream: zenstruck/browser tests/PlaywrightWaitingTests.php

#![cfg(feature = "playwright")]

use std::time::{Duration, Instant};

use php2rs_zenstruck_browser::{Browser as _, Htmlable as _, PlaywrightBrowser, Result};

use crate::fixture::test_case::{RealBrowserCase, playwright_tests};
use crate::support::{assert_fails, assert_throws};

const LATE_BUTTON: &str = "document.body.insertAdjacentHTML('beforeend', '<button \
                           id=late-button>late button</button>');";

/// `$page->evaluate($script)`.
fn evaluate(browser: &PlaywrightBrowser, script: String) -> Result<()> {
    let page = browser.driver().page().clone();

    browser.driver().run(async move {
        page.evaluate::<serde_json::Value>(&script, ())
            .await
            .map(drop)
    })
}

/// A page with the HTML `initial`, which the script `update` changes after
/// `delay` milliseconds.
fn browser_with_update<C: RealBrowserCase>(
    case: &C,
    initial: &str,
    update: &str,
    delay: u32,
) -> Result<PlaywrightBrowser> {
    let browser = case.browser()?.visit("/nav")?;
    let html = serde_json::Value::from(initial);
    evaluate(
        &browser,
        format!("() => document.body.insertAdjacentHTML('beforeend', {html})"),
    )?;
    evaluate(
        &browser,
        format!("() => {{ setTimeout(() => {{ {update} }}, {delay}); }}"),
    )?;

    Ok(browser)
}

fn actions_wait_for_elements_that_are_not_there_yet<C: RealBrowserCase>() {
    C::each(|case| {
        browser_with_update(
            case,
            "",
            "document.body.insertAdjacentHTML('beforeend', `
                <label for=\"late-input\">Late field</label>
                <input id=\"late-input\">
                <button onclick=\"document.getElementById('late-output').textContent = \
             document.getElementById('late-input').value\">Late button</button>
                <p id=\"late-output\"></p>
            `);",
            200,
        )?
        .fill_field("Late field", "typed")?
        .click("Late button")?
        .assert_see_in("#late-output", "typed")?;

        Ok(())
    });
}

fn assertions_wait_for_elements_that_are_not_there_yet<C: RealBrowserCase>() {
    C::each(|case| {
        browser_with_update(case, "", LATE_BUTTON, 200)?
            .assert_see_element("#late-button")?
            .assert_see("late button")?
            .assert_element_count("#late-button", 1)?;

        Ok(())
    });
}

fn negative_assertions_wait_for_the_element_to_go_away<C: RealBrowserCase>() {
    C::each(|case| {
        browser_with_update(
            case,
            "<p id=\"doomed\">Contents of doomed box</p>",
            "document.getElementById('doomed').remove();",
            200,
        )?
        .assert_not_see_element("#doomed")?
        .assert_not_see("Contents of doomed box")?;

        Ok(())
    });
}

fn clicks_wait_for_a_link_added_later<C: RealBrowserCase>() {
    C::each(|case| {
        browser_with_update(
            case,
            "",
            "document.body.insertAdjacentHTML('beforeend', '<a href=/nav/target>Late \
             link</a>');",
            200,
        )?
        .click("Late link")?
        .assert_on("/nav/target")?;

        Ok(())
    });
}

/// The HTML, the script that changes it, and the assertion.
type DelayedAssertion = (
    &'static str,
    &'static str,
    fn(PlaywrightBrowser) -> Result<PlaywrightBrowser>,
);

const DELAYED_ASSERTIONS: &[DelayedAssertion] = &[
    (
        "<p id=\"changing\">waiting</p>",
        "document.getElementById('changing').textContent = 'Ready';",
        |browser| browser.assert_see_in("#changing", "ready"),
    ),
    (
        "",
        "document.body.insertAdjacentHTML('beforeend', '<p>Ready now</p>');",
        |browser| browser.assert_see("ready now"),
    ),
    (
        "<p id=\"changing\">waiting</p>",
        "document.getElementById('changing').textContent = 'ready';",
        |browser| browser.assert_not_see_in("#changing", "waiting"),
    ),
    (
        "<p id=\"changing\">Contents of doomed box</p>",
        "document.getElementById('changing').remove();",
        |browser| browser.assert_not_see("Contents of doomed box"),
    ),
    (
        "<p class=\"counted\">first</p>",
        "document.body.insertAdjacentHTML('beforeend', '<p class=counted>second</p>');",
        |browser| browser.assert_element_count(".counted", 2),
    ),
    (
        "<p id=\"changing\" data-state=\"waiting\"></p>",
        "document.getElementById('changing').dataset.state = 'READY';",
        |browser| browser.assert_element_attribute_contains("#changing", "data-state", "ready"),
    ),
    (
        "<input id=\"changing\" value=\"waiting\">",
        "document.getElementById('changing').value = 'READY';",
        |browser| browser.assert_field_equals("changing", "ready"),
    ),
    (
        "<input id=\"changing\" value=\"waiting\">",
        "document.getElementById('changing').value = 'ready';",
        |browser| browser.assert_field_not_equals("changing", "waiting"),
    ),
    (
        "<select id=\"changing\"><option>waiting</option><option>ready</option></select>",
        "document.getElementById('changing').value = 'ready';",
        |browser| browser.assert_selected("changing", "ready"),
    ),
    (
        "<input id=\"changing\" type=\"checkbox\">",
        "document.getElementById('changing').checked = true;",
        |browser| browser.assert_checked("changing"),
    ),
    (
        "<p id=\"changing\" hidden>ready</p>",
        "document.getElementById('changing').hidden = false;",
        |browser| browser.assert_visible("#changing"),
    ),
    (
        "<p id=\"changing\">ready</p>",
        "document.getElementById('changing').hidden = true;",
        |browser| browser.assert_not_visible("#changing"),
    ),
    ("", "history.pushState({}, '', '/changed');", |browser| {
        browser.assert_on("/changed")
    }),
    ("", "history.pushState({}, '', '/changed');", |browser| {
        browser.assert_not_on("/nav")
    }),
    (
        "",
        "history.pushState({}, '', '/changed?currency=%E2%82%AC&progress=100%');",
        |browser| browser.assert_on("/changed?currency=\u{20ac}&progress=100%"),
    ),
];

fn assertions_wait_for_a_delayed_update<C: RealBrowserCase>() {
    C::each(|case| {
        for (initial, update, assertion) in DELAYED_ASSERTIONS {
            assertion(browser_with_update(case, initial, update, 200)?)?;
        }

        Ok(())
    });
}

fn negative_assertions_that_already_hold_return_immediately<C: RealBrowserCase>() {
    C::each(|case| {
        case.set_server("BROWSER_DEFAULT_TIMEOUT", "5000");
        let browser = case.browser()?.visit("/nav")?;
        let start = Instant::now();

        browser
            .assert_not_see_element("#never-exists")?
            .assert_element_count("#never-exists", 0)?
            .assert_not_visible("#never-exists")?;

        assert!(start.elapsed() < Duration::from_secs(1));

        Ok(())
    });
}

fn the_timeout_can_be_changed_at_runtime<C: RealBrowserCase>() {
    C::each(|case| {
        let browser = browser_with_update(case, "", LATE_BUTTON, 500)?.timeout(100)?;

        assert_fails(browser.clone().assert_see_element("#late-button"), "");

        browser.timeout(5000)?.assert_see_element("#late-button")?;

        Ok(())
    });
}

fn the_auto_wait_timeout_is_configurable<C: RealBrowserCase>() {
    C::each(|case| {
        case.set_server("BROWSER_DEFAULT_TIMEOUT", "250");
        let browser = browser_with_update(case, "", LATE_BUTTON, 1000)?;
        let start = Instant::now();

        assert_fails(browser.assert_see_element("#late-button"), "");

        assert!(start.elapsed() < Duration::from_millis(750));

        Ok(())
    });
}

fn an_expired_wait_preserves_the_assertion_message<C: RealBrowserCase>() {
    C::each(|case| {
        assert_fails(
            case.browser()?
                .visit("/nav")?
                .timeout(50)?
                .assert_see_in("h1", "never appears"),
            "The text \"never appears\" was not found in the text of the element matching css \
             \"h1\".",
        );

        Ok(())
    });
}

fn the_timeout_cannot_be_zero_or_negative<C: RealBrowserCase>() {
    C::each(|case| {
        for timeout in [0, -1] {
            assert_throws(
                case.browser()?.timeout(timeout),
                "InvalidArgumentException",
                &format!("Timeout must be a positive number of milliseconds, \"{timeout}\" given."),
            );
        }

        Ok(())
    });
}

fn the_actionability_wait_uses_the_configured_timeout<C: RealBrowserCase>() {
    let actions: [fn(PlaywrightBrowser) -> Result<PlaywrightBrowser>; 2] = [
        |browser| browser.click("Disabled button"),
        |browser| browser.fill_field("disabled-field", "typed"),
    ];
    C::each(|case| {
        for action in actions {
            let browser = browser_with_update(
                case,
                "<button disabled>Disabled button</button><input id=\"disabled-field\" disabled>",
                "",
                200,
            )?
            .timeout(50)?;
            let start = Instant::now();

            assert_throws(
                action(browser),
                "Playwright\\Exception\\TimeoutException",
                "Timeout 50ms exceeded",
            );

            assert!(start.elapsed() < Duration::from_secs(1));
        }

        Ok(())
    });
}

fn full_page_navigation_keeps_its_own_timeout<C: RealBrowserCase>() {
    type Action = fn(PlaywrightBrowser) -> Result<PlaywrightBrowser>;
    let actions: [(&str, Action); 3] = [
        ("click", |browser| browser.click("advance link")),
        ("dblclick", |browser| browser.double_click("advance link")),
        ("contextmenu", |browser| browser.right_click("advance link")),
    ];
    C::each(|case| {
        for (event, action) in actions {
            let browser = case.browser()?.visit("/nav")?.timeout(250)?;
            evaluate(
                &browser,
                "() => { document.querySelector('a').href = '/nav/target?delay=750'; }".to_owned(),
            )?;
            if event != "click" {
                evaluate(
                    &browser,
                    format!(
                        "() => {{
                            const link = document.querySelector('a');
                            link.onclick = event => event.preventDefault();
                            link['on{event}'] = () => {{ location.href = link.href; }};
                        }}"
                    ),
                )?;
            }

            action(browser)?
                .timeout(2000)?
                .assert_on("/nav/target?delay=750")?
                .assert_see("navigation target")?;
        }

        Ok(())
    });
}

playwright_tests! {
    actions_wait_for_elements_that_are_not_there_yet,
    assertions_wait_for_elements_that_are_not_there_yet,
    negative_assertions_wait_for_the_element_to_go_away,
    clicks_wait_for_a_link_added_later,
    assertions_wait_for_a_delayed_update,
    negative_assertions_that_already_hold_return_immediately,
    the_timeout_can_be_changed_at_runtime,
    the_auto_wait_timeout_is_configurable,
    an_expired_wait_preserves_the_assertion_message,
    the_timeout_cannot_be_zero_or_negative,
    the_actionability_wait_uses_the_configured_timeout,
    full_page_navigation_keeps_its_own_timeout,
}
