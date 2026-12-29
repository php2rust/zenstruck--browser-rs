//! The tests that each kind of browser runs ([`BrowserCase`]).
//!
//! `invalid_use_callback_parameter_throws_type_error` is an error of the
//! compiler here.
//!
//! Upstream: zenstruck/browser tests/BrowserTests.php

#![expect(
    clippy::disallowed_types,
    reason = "the session and the user are shared (Arc)"
)]

use std::cell::RefCell;
use std::fs;
use std::sync::Arc;
use std::time::SystemTime;

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_zenstruck_browser::test::BrowserExtension;
use php2rs_zenstruck_browser::{Browser, Collected, CookieJar, Htmlable as _, New, Result};
use symfony_browser_kit::Cookie;
use symfony_dom_crawler::Crawler;
use symfony_framework_bundle::kernel_browser::BrowserContainer;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_http_kernel::data_collector::RequestDataCollector;
use symfony_security_core::user::in_memory_user::InMemoryUser;
use symfony_security_core::user::user_interface::UserRef;

use crate::fixture::browsers::{TestComponent1, TestComponent2};
use crate::fixture::kernel::CUSTOM_EXCEPTION;
use crate::fixture::test_case::{BrowserCase, browser_tests, playwright_tests};
use crate::support::{assert_fails, assert_throws, catch_var_dumper_output};

type SharedSession = Arc<dyn SessionInterface>;

/// This file, which the form tests attach.
const THIS_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/browser_tests.rs");

/// The path of a file of upstream's fixtures.
fn file(name: &str) -> String {
    format!("{}/tests/fixtures/files/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn user() -> UserRef {
    Arc::new(InMemoryUser::new(Some("kevin"), Some("pass"), Vec::new(), true).unwrap())
}

/// `$session->get($name)`.
fn session_value(session: &SharedSession, name: &str) -> Value {
    session.get(name, Value::Null).unwrap()
}

/// `$session->set($name, $value)`.
fn set_session_value(session: &SharedSession, name: &str, value: &str) {
    session.set(name, Value::string(value)).unwrap();
}

fn can_write_to_the_session_before_making_a_request<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .using(|session: SharedSession| set_session_value(&session, "key", "set by the test"))?
            .visit("/read-session")?
            .assert_contains("set by the test")?;

        Ok(())
    });
}

fn reading_the_session_before_making_a_request_does_not_start_one<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .using(|session: SharedSession| {
                assert_eq!(session_value(&session, "key"), Value::Null);
            })?
            .using(|jar: CookieJar| assert!(jar.get("MOCKSESSID").is_none()))?;

        Ok(())
    });
}

fn can_read_the_session_written_by_the_application<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1?start-session=1")?
            .using(|session: SharedSession| {
                assert_eq!(session_value(&session, "key"), Value::string("value"));
            })?;

        Ok(())
    });
}

fn session_written_by_the_test_is_visible_to_the_application_and_back<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1?start-session=1")?
            .using(|session: SharedSession| {
                assert_eq!(session_value(&session, "key"), Value::string("value"));

                set_session_value(&session, "key", "overwritten");
            })?
            .visit("/read-session")?
            .assert_contains("overwritten")?
            .using(|session: SharedSession| {
                assert_eq!(session_value(&session, "key"), Value::string("overwritten"));
            })?;

        Ok(())
    });
}

/// The session id must not change when the test only reads or updates it,
/// otherwise anything the application had stored under the previous id would
/// be dropped.
fn using_the_session_keeps_the_existing_session_cookie<C: BrowserCase>() {
    let session_id = |jar: &CookieJar| {
        jar.get("MOCKSESSID")
            .map(|cookie| cookie.get_value().to_string_lossy().into_owned())
    };
    C::each(|case| {
        let id = RefCell::new(None);

        case.browser()?
            .visit("/page1?start-session=1")?
            .using(|jar: CookieJar| {
                id.replace(session_id(&jar));

                assert!(id.borrow().is_some());
            })?
            .using(|session: SharedSession| {
                assert_eq!(*id.borrow(), Some(session.get_id()));

                set_session_value(&session, "key", "still the same session");
            })?
            .using(|jar: CookieJar| assert_eq!(*id.borrow(), session_id(&jar)))?
            .visit("/read-session")?
            .assert_contains("still the same session")?;

        Ok(())
    });
}

fn fails_if_trying_to_manipulate_exception_page<C: BrowserCase>() {
    let message =
        format!("The last request threw an exception: {CUSTOM_EXCEPTION} - exception thrown");
    C::each(|case| {
        assert_fails(case.browser()?.visit("/exception")?.click("foo"), &message);
        assert_fails(
            case.browser()?
                .visit("/exception")?
                .fill_field("foo", "bar"),
            &message,
        );
        assert_fails(
            case.browser()?.visit("/exception")?.assert_see("foo"),
            &message,
        );

        Ok(())
    });
}

fn can_enable_exception_throwing<C: BrowserCase>() {
    C::each(|case| {
        assert_throws(
            case.browser()?.throw_exceptions().visit("/exception"),
            CUSTOM_EXCEPTION,
            "exception thrown",
        );

        Ok(())
    });
}

fn can_re_enable_catching_exceptions<C: BrowserCase>() {
    C::each(|case| {
        let browser = case.browser()?;

        assert!(
            browser
                .clone()
                .throw_exceptions()
                .visit("/exception")
                .is_err()
        );
        browser
            .catch_exceptions()
            .visit("/exception")?
            .assert_status(500)?;

        Ok(())
    });
}

fn fails_if_expected_exception_not_thrown<C: BrowserCase>() {
    let message = "No exception thrown. Expected \"RuntimeException\".";
    C::each(|case| {
        // visit
        assert_fails(
            case.browser()?
                .expect_exception("RuntimeException", None)
                .visit("/page1"),
            message,
        );

        // click link
        assert_fails(
            case.browser()?
                .visit("/page1")?
                .expect_exception("RuntimeException", None)
                .click("a link"),
            message,
        );

        // submit form
        assert_fails(
            case.browser()?
                .visit("/page1")?
                .expect_exception("RuntimeException", None)
                .click("Submit"),
            message,
        );

        Ok(())
    });
}

const EXPECTED_EXCEPTION: &str =
    "The last request threw the expected exception: make another request before continuing.";

fn fails_if_acting_after_an_expected_exception<C: BrowserCase>() {
    C::each(|case| {
        // the throwing request never produced a response, the previous page is still loaded
        assert_fails(
            case.browser()?
                .visit("/page1")?
                .expect_exception("Exception", Some("exception thrown"))
                .visit("/exception")?
                .assert_see("h1 title"),
            EXPECTED_EXCEPTION,
        );

        // without a previous request there is no page at all
        assert_fails(
            case.browser()?
                .expect_exception("Exception", Some("exception thrown"))
                .visit("/exception")?
                .click("a link"),
            EXPECTED_EXCEPTION,
        );

        // a new request makes the browser usable again
        case.browser()?
            .expect_exception("Exception", Some("exception thrown"))
            .visit("/exception")?
            .visit("/page1")?
            .assert_see("h1 title")?;

        Ok(())
    });
}

/// These read the response without going through `page()`, so they need the
/// check of their own.
fn fails_if_reading_the_response_when_the_request_threw<C: BrowserCase>() {
    let accessors: [fn(C::Browser) -> Result<()>; 3] = [
        |browser| browser.assert_status(200).map(drop),
        |browser| browser.assert_successful().map(drop),
        |browser| browser.crawler().map(drop),
    ];
    C::each(|case| {
        for accessor in accessors {
            let browser = case
                .browser()?
                .visit("/page1")?
                .expect_exception("Exception", Some("exception thrown"))
                .visit("/exception")?;

            assert_fails(accessor(browser), EXPECTED_EXCEPTION);
        }

        Ok(())
    });
}

fn multiple_browsers<C: BrowserCase>() {
    C::each(|case| {
        let browser1 = case.browser()?.visit("/page1")?.assert_on("/page1")?;

        case.browser()?.visit("/page2")?.assert_on("/page2")?;

        // this ensures a different browser is actually used
        browser1.assert_on("/page1")?;

        Ok(())
    });
}

fn assert_on<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_on("/page1")?
            .assert_on("http://www.example.com/page1")?
            .assert_not_on("/page2")?
            .assert_not_on_parts("http://www.example.com/page1", &["path", "host"])?
            .visit("/page1?foo=bar")?
            .assert_on("/page1?foo=bar")?
            .assert_on_parts("/page1", &["path"])?
            .assert_on_parts("/page1", &["path", "fragment"])?
            .assert_not_on("/page1?foo=baz")?;

        Ok(())
    });
}

fn assert_on_encoded<C: BrowserCase>() {
    C::each(|case| {
        for (url, expected) in [
            ("/page1?filter[q]=value", "/page1?filter[q]=value"),
            ("/page1?filter%5Bq%5D=value", "/page1?filter[q]=value"),
            ("/page1?filter[q]=value", "/page1?filter%5Bq%5D=value"),
            ("/page1#foo bar", "/page1#foo bar"),
            ("/page1#foo%20bar", "/page1#foo bar"),
            ("/page1#foo bar", "/page1#foo%20bar"),
            ("/page1#foo+bar", "/page1#foo bar"),
            ("/page1#foo bar", "/page1#foo+bar"),
            ("/page1?progress=100%", "/page1?progress=100%25"),
            (
                "/page1?currency=%E2%82%AC&progress=100%",
                "/page1?currency=\u{20ac}&progress=100%",
            ),
        ] {
            case.browser()?.visit(url)?.assert_on(expected)?;
        }

        Ok(())
    });
}

fn can_use_current_browser<C: BrowserCase>() {
    C::each(|case| {
        let browser = case.browser()?;

        browser
            .clone()
            .using(|b: C::Browser| {
                assert!(b.same(&browser));

                browser.clone().visit("/redirect1")
            })?
            .assert_on("/page1")?
            .using(|| ())?;

        Ok(())
    });
}

fn can_use_components<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .using(|component: New<TestComponent1<C::Browser>>| component.assert_title("h1 title"))?
            .assert_on("/page1")?;

        Ok(())
    });
}

fn component_pre_assertions_and_actions_are_called<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .using(|component: New<TestComponent2<C::Browser>>| {
                assert!(component.pre_actions_called);
                assert!(component.pre_assertions_called);
            })?;

        Ok(())
    });
}

fn can_use_crawler<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?.visit("/page1")?.using(|crawler: Crawler| {
            let title = crawler.filter("h1").unwrap().text(None, true).unwrap();

            assert_eq!(title, "h1 title");
        })?;

        Ok(())
    });
}

fn can_use_cookie_jar<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1?start-session=1")?
            .using(|jar: CookieJar| assert!(jar.get("MOCKSESSID").is_some()))?;

        Ok(())
    });
}

fn can_manipulate_cookies<C: BrowserCase>() {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let expires = i64::try_from(now).unwrap() + 3600;
    let mine = Cookie::with(
        "mine",
        Some("a value"),
        Some(expires.into()),
        Some("/"),
        "localhost",
        false,
        true,
        false,
        Some("lax"),
    )
    .unwrap();
    let scoped = Cookie::with(
        "scoped",
        Some("value"),
        None,
        Some("/page1"),
        "",
        false,
        true,
        false,
        None,
    )
    .unwrap();

    C::each(|case| {
        case.browser()?
            .visit("/page1?start-session=1")?
            .using(|jar: CookieJar| {
                assert!(jar.get("not-a-cookie").is_none());

                jar.set(mine.clone());

                let cookie = jar.get("mine").unwrap();

                assert_eq!(cookie.get_value().to_string_lossy(), "a value");
                assert_eq!(cookie.get_expires_time(), Some(&*expires.to_string()));
                assert_eq!(cookie.get_path(), "/");
                assert!(cookie.is_http_only());
                assert_eq!(cookie.get_same_site(), Some("lax"));
                assert!(
                    jar.get_for("mine", "/", Some("localhost")).is_some(),
                    "its own domain"
                );
                assert!(jar.all().iter().any(|cookie| cookie.get_name() == "mine"));

                // cookies are scoped to their path
                jar.set(scoped.clone());

                assert!(jar.get("scoped").is_none(), "not visible at \"/\"");
                assert!(
                    jar.get_for("scoped", "/page1", None).is_some(),
                    "visible at \"/page1\""
                );
                assert!(
                    jar.get_for("scoped", "/page1/sub", None).is_some(),
                    "visible below \"/page1\""
                );

                jar.expire("mine");

                assert!(jar.get("mine").is_none());
                assert!(jar.get("MOCKSESSID").is_some());

                jar.clear();

                assert!(jar.get("MOCKSESSID").is_none());
                assert_eq!(jar.all(), [] as [symfony_browser_kit::Cookie; 0]);
            })?;

        Ok(())
    });
}

fn with_can_accept_multiple_browsers_and_components<C: BrowserCase>() {
    C::each(|case| {
        let browser = case.browser()?;

        browser.clone().using(
            |browser1: C::Browser,
             browser2: C::Browser,
             component1: New<TestComponent1<C::Browser>>,
             _: New<TestComponent2<C::Browser>>,
             _: Crawler,
             client: SharedClient| {
                assert_eq!(browser1.class(), browser.class());
                assert_eq!(browser2.class(), browser.class());
                assert!(client.same(browser.client()));

                component1.assert_title("h1 title")
            },
        )?;

        Ok(())
    });
}

const NOT_INTERCEPTING: &str = "Cannot assert redirected if not intercepting redirects. Call ->interceptRedirects() before making the request.";

fn exception_thrown_if_asserting_redirected_and_not_intercepting_redirects<C: BrowserCase>() {
    C::each(|case| {
        assert_throws(
            case.browser()?.visit("/redirect1")?.assert_redirected(),
            "RuntimeException",
            NOT_INTERCEPTING,
        );

        Ok(())
    });
}

fn exception_thrown_if_asserting_redirected_to_and_not_intercepting_redirects<C: BrowserCase>() {
    C::each(|case| {
        assert_throws(
            case.browser()?
                .visit("/redirect1")?
                .assert_redirected_to("/page1"),
            "RuntimeException",
            NOT_INTERCEPTING,
        );

        Ok(())
    });
}

/// `$collector->getPathInfo()`.
fn path_info(collector: &Collected<RequestDataCollector>) -> Result<String> {
    collector.with(|collector| collector.get_path_info().to_string_lossy().into_owned())
}

fn click_and_intercept<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .click_and_intercept("Submit Redirect")?
            .assert_on("/submit-form")?
            .using(|collector: Collected<RequestDataCollector>| -> Result<()> {
                assert_eq!(path_info(&collector)?, "/submit-form");

                Ok(())
            })?
            .assert_redirected_to("/page1")?;

        Ok(())
    });
}

fn can_use_container_as_typehint<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?.using(|container: BrowserContainer| {
            // a private service: only the test container can resolve it
            assert!(container.has("security.token_storage").unwrap());
        })?;

        Ok(())
    });
}

fn can_make_authentication_assertions<C: BrowserCase>() {
    C::each(|case| {
        let user = user();

        case.browser()?
            .assert_not_authenticated()?
            .acting_as(Arc::clone(&user))?
            .assert_authenticated()?
            .assert_authenticated_as("kevin")?
            .assert_authenticated_as(&user)?
            .visit("/user")?
            .assert_authenticated()?
            .assert_authenticated_as("kevin")?;

        Ok(())
    });
}

fn can_login_with_a_form_and_be_remembered<C: BrowserCase>() {
    let token = "Symfony\\Component\\Security\\Core\\Authentication\\Token";
    C::each(|case| {
        case.browser()?
            .visit("/login")?
            .fill_field("Username", "kevin")?
            .fill_field("Password", "pass")?
            .check_field("Remember me")?
            .click("Log in")?
            .assert_on("/page1")?
            .assert_authenticated_as("kevin")?
            .visit("/user")?
            .assert_see(&format!("user: kevin/pass/{token}\\UsernamePasswordToken"))?
            // dropping the session leaves only the remember-me cookie to authenticate with
            .using(|cookies: CookieJar| {
                assert!(cookies.get("REMEMBERME").is_some());
                cookies.expire("MOCKSESSID");
            })?
            .with_profiling()? // required to trigger a security operation
            .visit("/user")?
            .assert_authenticated_as("kevin")?
            .assert_see(&format!("user: kevin/pass/{token}\\RememberMeToken"))?;

        Ok(())
    });
}

fn can_enable_the_profiler<C: BrowserCase>() {
    C::each(|case| {
        let profile = case
            .browser()?
            .with_profiling()?
            .visit("/page1")?
            .profile()?;

        assert!(profile.has_collector("request"));

        Ok(())
    });
}

fn extension_saves_the_browser_state_when_a_test_fails<C: BrowserCase>() {
    C::each(|case| {
        // drives the hooks of the test runner: a state that cannot be saved is
        // no error, so a regression there is invisible without asserting the
        // artifacts land
        let extension = BrowserExtension::new();
        extension.execute_before_first_test();
        extension.execute_before_test("X::y");

        case.browser()?.visit("/page1")?;

        extension.execute_after_test_failure("X::y", "the failure message");

        assert!(case.source("failure_X__y__0.html").is_file());

        Ok(())
    });
}

fn can_profile_multiple_requests<C: BrowserCase>() {
    C::each(|case| {
        let browser = case.browser()?;

        let first = browser
            .clone()
            .with_profiling()?
            .visit("/page1")?
            .profile()?;
        let second = browser.with_profiling()?.visit("/page2")?.profile()?;

        assert!(first.get_url().unwrap().as_bytes().ends_with(b"/page1"));
        assert!(second.get_url().unwrap().as_bytes().ends_with(b"/page2"));
        assert_ne!(first.get_token(), second.get_token());

        Ok(())
    });
}

fn can_access_the_profiler<C: BrowserCase>() {
    C::each(|case| {
        let profile = case
            .browser()?
            .with_profiling()?
            .visit("/page1")?
            .profile()?;

        assert!(profile.has_collector("request"));

        Ok(())
    });
}

fn can_use_data_collector<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?.with_profiling()?.visit("/page1")?.using(
            |collector: Collected<RequestDataCollector>| -> Result<()> {
                assert_eq!(path_info(&collector)?, "/page1");

                Ok(())
            },
        )?;

        Ok(())
    });
}

/// The text of the value that the browser dumps.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.to_string_lossy().into_owned(),
        _ => panic!("not a string: {value:?}"),
    }
}

fn can_dump_response<C: BrowserCase>() {
    C::each(|case| {
        let output = catch_var_dumper_output(|| case.browser()?.visit("/page1")?.dump().map(drop))?;
        let output = text(&output[0]);

        assert!(output.contains("/page1"));
        assert!(output.contains("<html"));
        assert!(output.contains("<h1>h1 title</h1>"));

        Ok(())
    });
}

fn can_save_source<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?.visit("/page1")?.save_source("source.txt")?;
        let contents = fs::read_to_string(case.source("source.txt")).unwrap();

        assert!(contents.contains("<html"));
        assert!(contents.contains("<h1>h1 title</h1>"));

        Ok(())
    });
}

/// PHP compares the file with itself. Here it must have the archive.
fn can_save_source_as_zip<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/zip")?
            .save_source("attachment.zip")?;
        let contents = fs::read(case.source("attachment.zip")).unwrap();

        assert!(
            contents.windows(4).any(|bytes| bytes == b"PK\x05\x06"),
            "{contents:?}"
        );

        Ok(())
    });
}

fn html_head_assertions<C: BrowserCase>() {
    let description = "meta[name=\"description\"]";
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_see_in("title", "meta title")?
            .assert_element_attribute_contains(description, "content", "meta")?
            .assert_element_attribute_not_contains(description, "content", "invalid")?
            .assert_element_attribute_contains("html", "lang", "en")?;

        Ok(())
    });
}

/// The answer to the form that the three tests below fill.
fn assert_submitted<B: Browser>(browser: B) -> Result<B> {
    browser
        .assert_on("/submit-form")?
        .assert_contains("\"input_1\":\"Kevin\"")?
        .assert_contains("\"input_2\":\"on\"")?
        .assert_not_contains("\"input_3")?
        .assert_contains("\"input_4\":\"option 2\"")?
        .assert_contains("\"input_5\":\"browser_tests.rs\"")?
        .assert_contains("\"input_6\":[\"option 1\",\"option 3\"]")?
        .assert_contains("\"input_8\":\"option 3\"")
}

const NO_OPTIONS: [&str; 0] = [];

fn form_actions_by_field_label<C: BrowserCase>() {
    C::each(|case| {
        let browser = case
            .browser()?
            .visit("/page1")?
            .fill_field("Input 1", "Kevin")?
            .check_field("Input 2")?
            .uncheck_field("Input 3")?
            .select_field_option("Input 4", "option 2")?
            .attach_file("Input 5", THIS_FILE)?
            .select_field_options("Input 6", &["option 1", "option 3"])?
            .select_field_options("Input 7", &NO_OPTIONS)?
            .check_field("Radio 3")?
            .click("Submit")?;
        assert_submitted(browser)?.assert_not_contains("\"input_7")?;

        Ok(())
    });
}

fn form_actions_by_field_id<C: BrowserCase>() {
    C::each(|case| {
        let browser = case
            .browser()?
            .visit("/page1")?
            .fill_field("input1", "Kevin")?
            .check_field("input2")?
            .uncheck_field("input3")?
            .select_field_option("input4", "option 2")?
            .attach_file("input5", THIS_FILE)?
            .select_field_options("input6", &["option 1", "option 3"])?
            .select_field_options("input7", &NO_OPTIONS)?
            .check_field("radio3")?
            .click("Submit")?;
        assert_submitted(browser)?.assert_not_contains("\"input_7")?;

        Ok(())
    });
}

fn form_actions_by_field_name<C: BrowserCase>() {
    C::each(|case| {
        let browser = case
            .browser()?
            .visit("/page1")?
            .fill_field("input_1", "Kevin")?
            .check_field("input_2")?
            .uncheck_field("input_3")?
            .select_field_option("input_4", "option 2")?
            .attach_file("input_5", THIS_FILE)?
            .select_field_options("input_6[]", &["option 1", "option 3"])?
            .select_field_option("input_8", "option 3")?
            .click("Submit")?;
        assert_submitted(browser)?;

        Ok(())
    });
}

fn select_field<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .select_field("Input 2", Value::Null)?
            .select_field("Input 4", "option 2")?
            .select_field("Input 6", php_array!["option 1", "option 3"])?
            .select_field("Radio 3", Value::Null)?
            .click("Submit")?
            .assert_on("/submit-form")?
            .assert_contains("\"input_2\":\"on\"")?
            .assert_contains("\"input_4\":\"option 2\"")?
            .assert_contains("\"input_6\":[\"option 1\",\"option 3\"]")?
            .assert_contains("\"input_8\":\"option 3\"")?;

        Ok(())
    });
}

fn cannot_attach_file_that_does_not_exist<C: BrowserCase>() {
    C::each(|case| {
        assert_throws(
            case.browser()?
                .visit("/page1")?
                .attach_file("Input 5", "/invalid/file"),
            "InvalidArgumentException",
            "",
        );

        Ok(())
    });
}

fn can_attach_multiple_files<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .attach_files("Input 9", &[file("attachment.txt"), file("xml.xml")])?
            .click("Submit")?
            .assert_contains("\"input_9\":[\"attachment.txt\",\"xml.xml\"]")?;

        Ok(())
    });
}

fn cannot_attach_multiple_files_to_a_non_multiple_input<C: BrowserCase>() {
    C::each(|case| {
        assert_throws(
            case.browser()?
                .visit("/page1")?
                .attach_files("Input 5", &[file("attachment.txt"), file("xml.xml")]),
            "InvalidArgumentException",
            "",
        );

        Ok(())
    });
}

fn can_dump_html_element<C: BrowserCase>() {
    C::each(|case| {
        let output = catch_var_dumper_output(|| {
            case.browser()?
                .visit("/page1")?
                .dump_selected("p#link")
                .map(drop)
        })?;

        assert_eq!(
            output,
            [Value::string(
                "<p id=\"link\"><a href=\"/page2\">a link</a> not a link</p>"
            )]
        );

        Ok(())
    });
}

fn if_dump_selector_matches_multiple_elements_all_are_dumped<C: BrowserCase>() {
    C::each(|case| {
        let output = catch_var_dumper_output(|| {
            case.browser()?
                .visit("/page1")?
                .dump_selected("li")
                .map(drop)
        })?;

        assert_eq!(
            output,
            [
                Value::string("<li>list 1</li>"),
                Value::string("<li>list 2</li>")
            ]
        );

        Ok(())
    });
}

fn can_access_the_html_crawler<C: BrowserCase>() {
    C::each(|case| {
        let crawler = case
            .browser()?
            .visit("/page1")?
            .crawler()?
            .filter("ul li")
            .unwrap();

        assert_eq!(crawler.count(), 2);

        Ok(())
    });
}

fn can_get_content<C: BrowserCase>() {
    C::each(|case| {
        let content = case.browser()?.visit("/text")?.content()?;

        assert!(content.to_string_lossy().contains("text content"));

        Ok(())
    });
}

fn can_get_content_of_an_exception_page<C: BrowserCase>() {
    C::each(|case| {
        let content = case.browser()?.visit("/exception")?.content()?;

        assert!(content.to_string_lossy().contains("exception thrown"));

        Ok(())
    });
}

fn exceptions_are_caught_by_default<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?.visit("/exception")?.assert_status(500)?;

        Ok(())
    });
}

fn can_expect_exception_for_form_submit<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .expect_exception("RuntimeException", Some("fail!"))
            .click("Submit Exception")?;

        Ok(())
    });
}

fn can_expect_exception_for_link_click<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            // a real browser gets no response for a request the kernel failed to answer, so it
            // stays where it was: the url after the click is not part of the shared behaviour
            .expect_exception("Exception", Some("exception thrown"))
            .click("exception link")?;

        Ok(())
    });
}

fn following_redirect_follows_all_by_default<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .intercept_redirects()
            .visit("/redirect1")?
            .assert_on("/redirect1")?
            .follow_redirect()?
            .assert_on("/page1")?
            .assert_successful()?;

        Ok(())
    });
}

fn can_re_enable_following_redirects<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .intercept_redirects()
            .visit("/redirect1")?
            .assert_on("/redirect1")?
            .follow_redirects()?
            .visit("/redirect1")?
            .assert_on("/page1")?;

        Ok(())
    });
}

fn calling_follow_redirects_when_the_response_is_a_redirect_follows_the_redirect<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .intercept_redirects()
            .visit("/redirect1")?
            .follow_redirects()?
            .assert_on("/page1")?
            .intercept_redirects()
            .visit("/page1")?
            .follow_redirects()?
            .assert_on("/page1")?;

        Ok(())
    });
}

fn calling_follow_redirects_before_a_request_has_been_made_just_enables_following_redirects<
    C: BrowserCase,
>() {
    C::each(|case| {
        case.browser()?
            .follow_redirects()?
            .visit("/redirect1")?
            .assert_on("/page1")?;

        Ok(())
    });
}

fn can_limit_redirects_followed<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .intercept_redirects()
            .visit("/redirect1")?
            .assert_on("/redirect1")?
            .assert_redirected()?
            .follow_redirect_up_to(1)?
            .assert_on("/redirect2")?
            .assert_redirected()?
            .follow_redirect_up_to(1)?
            .assert_on("/redirect3")?
            .assert_redirected()?
            .follow_redirect_up_to(1)?
            .assert_on("/page1")?
            .assert_successful()?;

        Ok(())
    });
}

fn assert_redirected_to_follows_all_redirects_by_default<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .intercept_redirects()
            .visit("/redirect1")?
            .assert_redirected_to("/page1")?;

        Ok(())
    });
}

fn assert_redirected_to_can_configure_number_of_redirects_to_follow<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .intercept_redirects()
            .visit("/redirect1")?
            .assert_redirected_to_within("/redirect2", 1)?;

        Ok(())
    });
}

fn redirects_are_followed_by_default<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?.visit("/redirect1")?.assert_on("/page1")?;

        Ok(())
    });
}

fn response_header_assertions<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_header_equals("Content-Type", Some("text/html; charset=UTF-8"))?
            .assert_header_contains("Content-Type", "text/html")?
            .assert_header_equals("X-Not-Present-Header", None)?;

        Ok(())
    });
}

fn response_status_assertions<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_status(200)?
            .assert_successful()?
            .assert_content_type("text/html")?;

        Ok(())
    });
}

fn can_act_as_user<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .acting_as(user())?
            .visit("/user")?
            .assert_see("user: kevin/pass")?;

        Ok(())
    });
}

fn can_check_if_not_authenticated_after_request<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_not_authenticated()?
            .assert_see_in("a", "a link")?;

        Ok(())
    });
}

fn content_assertions<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_contains("h1 title")?
            .assert_not_contains("invalid text")?;

        Ok(())
    });
}

fn html_assertions<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_see("h1 title")?
            .assert_not_see("invalid text")?
            .assert_see_in("h1", "title")?
            .assert_not_see_in("h1", "invalid text")?
            .assert_see_element("h1")?
            .assert_not_see_element("h2")?
            .assert_element_count("ul li", 2)?;

        Ok(())
    });
}

fn form_assertions<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .assert_field_equals("Input 1", "input 1")?
            .assert_field_equals("input1", "input 1")?
            .assert_field_equals("input_1", "input 1")?
            .assert_field_not_equals("Input 1", "invalid")?
            .assert_field_not_equals("input1", "invalid")?
            .assert_field_not_equals("input_1", "invalid")?
            .assert_checked("Input 3")?
            .assert_checked("input3")?
            .assert_checked("input_3")?
            .assert_not_checked("Input 2")?
            .assert_not_checked("input2")?
            .assert_not_checked("input_2")?
            .assert_selected("Input 4", "option 1")?
            .assert_selected("input4", "option 1")?
            .assert_selected("input_4", "option 1")?
            .assert_selected("Input 7", "option 1")?
            .assert_selected("input7", "option 1")?
            .assert_selected("input_7[]", "option 1")?
            .assert_selected("Input 7", "option 3")?
            .assert_selected("input7", "option 3")?
            .assert_selected("input_7[]", "option 3")?
            .assert_not_selected("Input 4", "option 2")?
            .assert_not_selected("input4", "option 2")?
            .assert_not_selected("input_4", "option 2")?
            .assert_not_selected("Input 7", "option 2")?
            .assert_not_selected("input7", "option 2")?
            .assert_not_selected("input_7[]", "option 2")?
            .assert_not_selected("input_8", "option 1")?
            .assert_selected("input_8", "option 2")?
            .assert_not_checked("Radio 1")?
            .assert_not_checked("radio1")?
            .assert_not_checked("Radio 3")?
            .assert_not_checked("radio3")?
            .assert_checked("Radio 2")?
            .assert_checked("radio2")?;

        Ok(())
    });
}

fn link_action<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .click("a link")?
            .assert_on("/page2")?;

        Ok(())
    });
}

fn click_on_element<C: BrowserCase>() {
    C::each(|case| {
        case.browser()?
            .visit("/page1")?
            .click("#link a")?
            .assert_on("/page2")?;

        Ok(())
    });
}

fn can_submit_form_with_different_submit_buttons<C: BrowserCase>() {
    C::each(|case| {
        // Submit and Submit B, have the same field name but different values
        // Submit C has a different field name (and value)

        case.browser()?
            .visit("/page1")?
            .click("Submit")?
            .assert_on("/submit-form")?
            .assert_contains(r#""submit_1":"a""#)?
            .assert_not_contains("submit_2")?
            .visit("/page1")?
            .click("Submit B")?
            .assert_on("/submit-form")?
            .assert_contains(r#""submit_1":"b""#)?
            .assert_not_contains("submit_2")?
            .visit("/page1")?
            .click("Submit C")?
            .assert_on("/submit-form")?
            .assert_contains(r#""submit_2":"c""#)?
            .assert_not_contains("submit_1")?
            .visit("/page1")?
            .click("Submit D")?
            .assert_on("/submit-form")?
            .assert_contains(r#""submit_2":"d""#)?
            .assert_not_contains("submit_1")?;

        Ok(())
    });
}

fn can_submit_filled_form_with_different_submit_buttons<C: BrowserCase>() {
    C::each(|case| {
        // Submit and Submit B, have the same field name but different values
        // Submit C has a different field name (and value)

        case.browser()?
            .visit("/page1")?
            .fill_field("input_1", "Kevin")?
            .click("Submit")?
            .assert_on("/submit-form")?
            .assert_contains(r#""input_1":"Kevin""#)?
            .assert_contains(r#""submit_1":"a""#)?
            .assert_not_contains("submit_2")?
            .visit("/page1")?
            .fill_field("input_1", "Kevin")?
            .click("Submit B")?
            .assert_on("/submit-form")?
            .assert_contains(r#""input_1":"Kevin""#)?
            .assert_contains(r#""submit_1":"b""#)?
            .assert_not_contains("submit_2")?
            .visit("/page1")?
            .fill_field("input_1", "Kevin")?
            .click("Submit C")?
            .assert_on("/submit-form")?
            .assert_contains(r#""input_1":"Kevin""#)?
            .assert_contains(r#""submit_2":"c""#)?
            .assert_not_contains("submit_1")?
            .visit("/page1")?
            .fill_field("input_1", "Kevin")?
            .click("Submit D")?
            .assert_on("/submit-form")?
            .assert_contains(r#""input_1":"Kevin""#)?
            .assert_contains(r#""submit_2":"d""#)?
            .assert_not_contains("submit_1")?;

        Ok(())
    });
}

browser_tests! {
    can_write_to_the_session_before_making_a_request,
    reading_the_session_before_making_a_request_does_not_start_one,
    can_read_the_session_written_by_the_application,
    session_written_by_the_test_is_visible_to_the_application_and_back,
    using_the_session_keeps_the_existing_session_cookie,
    fails_if_trying_to_manipulate_exception_page,
    can_enable_exception_throwing,
    can_re_enable_catching_exceptions,
    fails_if_expected_exception_not_thrown,
    fails_if_acting_after_an_expected_exception,
    fails_if_reading_the_response_when_the_request_threw,
    multiple_browsers,
    assert_on,
    assert_on_encoded,
    can_use_current_browser,
    can_use_components,
    component_pre_assertions_and_actions_are_called,
    can_use_crawler,
    can_use_cookie_jar,
    can_manipulate_cookies,
    with_can_accept_multiple_browsers_and_components,
    exception_thrown_if_asserting_redirected_and_not_intercepting_redirects,
    exception_thrown_if_asserting_redirected_to_and_not_intercepting_redirects,
    click_and_intercept,
    can_use_container_as_typehint,
    can_make_authentication_assertions,
    can_login_with_a_form_and_be_remembered,
    can_enable_the_profiler,
    extension_saves_the_browser_state_when_a_test_fails,
    can_profile_multiple_requests,
    can_access_the_profiler,
    can_use_data_collector,
    can_dump_response,
    can_save_source,
    can_save_source_as_zip,
    html_head_assertions,
    form_actions_by_field_label,
    form_actions_by_field_id,
    form_actions_by_field_name,
    select_field,
    cannot_attach_file_that_does_not_exist,
    can_attach_multiple_files,
    cannot_attach_multiple_files_to_a_non_multiple_input,
    can_dump_html_element,
    if_dump_selector_matches_multiple_elements_all_are_dumped,
    can_access_the_html_crawler,
    can_get_content,
    can_get_content_of_an_exception_page,
    exceptions_are_caught_by_default,
    can_expect_exception_for_form_submit,
    can_expect_exception_for_link_click,
    following_redirect_follows_all_by_default,
    can_re_enable_following_redirects,
    calling_follow_redirects_when_the_response_is_a_redirect_follows_the_redirect,
    calling_follow_redirects_before_a_request_has_been_made_just_enables_following_redirects,
    can_limit_redirects_followed,
    assert_redirected_to_follows_all_redirects_by_default,
    assert_redirected_to_can_configure_number_of_redirects_to_follow,
    redirects_are_followed_by_default,
    response_header_assertions,
    response_status_assertions,
    can_act_as_user,
    can_check_if_not_authenticated_after_request,
    content_assertions,
    html_assertions,
    form_assertions,
    link_action,
    click_on_element,
    can_submit_form_with_different_submit_buttons,
    can_submit_filled_form_with_different_submit_buttons
}
