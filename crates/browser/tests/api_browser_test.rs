//! The API browser and its switches with the HTML browser.
//!
//! The last part of `api_browsers_expose_xml_crawlers_but_no_html_operations`
//! is an error of the compiler here.
//!
//! Upstream: zenstruck/browser tests/ApiBrowserTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the session and the user are shared (Arc)"
)]

use std::fs;
use std::sync::Arc;

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_zenstruck_browser::test::BrowserExtension;
use php2rs_zenstruck_browser::{
    API_BROWSER, ApiMethods as _, Browser as _, HTML_BROWSER, Htmlable as _, HttpOptions, Json,
    KERNEL_BROWSER, KernelBrowserMethods, Result,
};
use rstest::rstest;
use symfony_deprecation_contracts::collect;
use symfony_dom_crawler::Crawler;
use symfony_framework_bundle::kernel_browser::BrowserContainer;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_security_core::user::in_memory_user::InMemoryUser;
use symfony_security_core::user::user_interface::UserRef;

use crate::fixture::browsers::{
    ABSTRACT_API_BROWSER, CUSTOM_API_BROWSER, CUSTOM_HTML_BROWSER, CustomApiBrowser,
    CustomHtmlBrowser, LEGACY_KERNEL_BROWSER, LegacyKernelBrowser,
};
use crate::fixture::kernel::CUSTOM_EXCEPTION;
use crate::fixture::test_case::{HasKernel as _, TestCase};
use crate::support::{assert_fails, assert_throws};

fn options() -> HttpOptions {
    HttpOptions::new()
}

fn token(value: &str) -> HttpOptions {
    options().with_header("X-Token", value)
}

fn user() -> UserRef {
    Arc::new(InMemoryUser::new(Some("kevin"), Some("pass"), Vec::new(), true).unwrap())
}

/// `$this->captureDeprecations($callback)`: those of the browser.
///
/// In PHP the container is in the cache, and its build, which has its own
/// deprecation, is before these tests.
fn capture_deprecations(callback: impl FnOnce() -> Result<()>) -> Result<Vec<String>> {
    let (result, deprecations) = collect(callback);

    result.map(|()| {
        deprecations
            .iter()
            .map(|deprecation| String::from_utf8_lossy(&deprecation.message).into_owned())
            .filter(|message| message.starts_with("Since zenstruck/browser "))
            .collect()
    })
}

#[test]
fn switches_preserve_the_response_without_making_a_request() -> Result<()> {
    let case = TestCase::kernel();
    // each request has its own token
    let html = case.html_browser()?.with_profiling()?.visit("/page1")?;
    let token = html.profile()?.get_token();
    let api = html.api()?.assert_on("/page1")?.assert_successful()?;

    assert!(html.is_instance(HTML_BROWSER));
    assert!(html.client().same(api.client()));
    assert_eq!(api.profile()?.get_token(), token);
    assert!(html.same(&api.html()?));
    assert!(api.same(&html.api()?));
    assert!(api.same(&api.api()?));
    assert!(html.same(&html.html()?));

    api.get("/page2", options())?
        .html()?
        .assert_see("success")?;

    Ok(())
}

#[test]
fn an_api_browser_can_create_its_html_view_before_making_a_request() -> Result<()> {
    let case = TestCase::kernel();
    let api = case.api_browser()?;
    let html = api.html()?.visit("/page1")?.assert_see("h1 title")?;

    assert!(api.same(&html.api()?));
    assert!(html.same(&api.html()?));

    Ok(())
}

const X_TOKEN: &str = "headers.\"x-token\"";

#[test]
fn api_defaults_survive_switching_and_do_not_apply_to_html_navigation() -> Result<()> {
    let case = TestCase::kernel();
    let api = case
        .api_browser()?
        .set_default_http_options(token("secret"));

    api.clone()
        .get("/http-method", options())?
        .assert_json_matches(X_TOKEN, php_array!["secret"])?;
    api.html()?
        .visit("/http-method")?
        .assert_not_contains("x-token")?;
    api.html()?
        .api()?
        .get("/http-method", options())?
        .assert_json_matches(X_TOKEN, php_array!["secret"])?;

    Ok(())
}

#[test]
#[expect(deprecated, reason = "tests the deprecated method")]
fn legacy_defaults_set_after_switching_reach_the_existing_api_view() -> Result<()> {
    let case = TestCase::kernel();
    let html = case.html_browser()?;
    let api = html.api()?;
    let configured = token("configured");

    let deprecations = capture_deprecations(|| {
        let result =
            KernelBrowserMethods::set_default_http_options(html.clone(), configured.clone());
        assert!(html.same(&result));

        Ok(())
    })?;

    drop(configured.with_header("X-Token", "changed"));

    assert_eq!(deprecations.len(), 1);
    assert!(api.same(&html.api()?));

    api.get("/http-method", options())?
        .assert_json_matches(X_TOKEN, php_array!["configured"])?;
    html.visit("/http-method")?.assert_not_contains("x-token")?;

    Ok(())
}

#[test]
#[expect(deprecated, reason = "tests the deprecated method")]
fn resetting_legacy_defaults_clears_the_existing_api_defaults() -> Result<()> {
    let case = TestCase::kernel();
    let html = case.html_browser()?;
    let api = html.api()?.set_default_http_options(token("secret"));

    let deprecations = capture_deprecations(|| {
        let _ = KernelBrowserMethods::set_default_http_options(html.clone(), options());

        Ok(())
    })?;

    assert_eq!(deprecations.len(), 1);

    api.get("/http-method", options())?
        .assert_not_contains("x-token")?;

    Ok(())
}

#[test]
fn form_authentication_is_shared_with_the_api_view() -> Result<()> {
    let case = TestCase::kernel();
    let html = case
        .html_browser()?
        .visit("/login")?
        .fill_field("Username", "kevin")?
        .fill_field("Password", "pass")?
        .click("Log in")?;

    html.api()?
        .get("/user", options())?
        .assert_authenticated_as("kevin")?
        .assert_contains("user: kevin/pass/")?;
    html.visit("/user")?.assert_authenticated_as("kevin")?;

    Ok(())
}

#[test]
fn acting_as_and_session_callbacks_work_across_views() -> Result<()> {
    let case = TestCase::kernel();
    let api = case.api_browser()?.acting_as(user())?;

    api.html()?
        .visit("/user")?
        .assert_authenticated_as("kevin")?;
    let api = api.using(|session: Arc<dyn SessionInterface>| {
        session.set("key", Value::string("shared")).unwrap();
    })?;
    api.html()?
        .visit("/read-session")?
        .assert_contains("shared")?;
    api.get("/read-session", options())?
        .assert_contains("shared")?;

    Ok(())
}

#[test]
fn switching_preserves_redirect_and_exception_settings() -> Result<()> {
    let case = TestCase::kernel();
    let html = case
        .html_browser()?
        .intercept_redirects()
        .throw_exceptions()
        .disable_reboot();
    let api = html
        .api()?
        .get("/redirect1", options())?
        .assert_status(302)?
        .assert_redirected()?;

    api.html()?
        .api()?
        .get("/redirect1", options())?
        .assert_status(302)?;

    assert_throws(
        api.get("/exception", options()),
        CUSTOM_EXCEPTION,
        "exception thrown",
    );

    Ok(())
}

#[test]
fn switching_preserves_exception_expectations_and_invalidates_stale_responses() -> Result<()> {
    let case = TestCase::kernel();
    let html = case
        .html_browser()?
        .visit("/page1")?
        .expect_exception("RuntimeException", None);
    let api = html.api()?.get("/exception", options())?;

    assert_fails(
        api.html()?.assert_successful(),
        "The last request threw the expected exception",
    );

    Ok(())
}

/// `$first === $second`.
fn same_container(first: &BrowserContainer, second: &BrowserContainer) -> bool {
    match (first, second) {
        (BrowserContainer::Test(first), BrowserContainer::Test(second)) => first == second,
        (BrowserContainer::Kernel(first), BrowserContainer::Kernel(second)) => {
            Arc::ptr_eq(first, second)
        }
        _ => false,
    }
}

#[test]
fn reboot_controls_apply_across_views() -> Result<()> {
    let case = TestCase::kernel();
    let html = case.html_browser()?.disable_reboot().visit("/page1")?;
    let container = |browser: &php2rs_zenstruck_browser::KernelBrowser| {
        browser
            .client()
            .with(|client| client.client().get_container())
            .unwrap()
    };
    let first = container(&html);
    let api = html.api()?.get("/page2", options())?;

    assert!(same_container(&first, &container(&api.html()?)));

    api.enable_reboot().html()?.visit("/page1")?;

    assert!(!same_container(&first, &container(&html)));

    Ok(())
}

#[test]
fn api_factory_accepts_kernel_and_server_options() -> Result<()> {
    let case = TestCase::kernel();
    case.api_browser_with(
        &php_array!["debug" => false],
        &php_array!["HTTP_X_FACTORY" => "configured"],
    )?
    .get("/http-method", options())?
    .assert_json_matches("headers.\"x-factory\"", php_array!["configured"])?;

    assert!(!case.base().current_kernel().unwrap().is_debug());

    Ok(())
}

#[test]
fn fresh_factories_create_independent_clients() -> Result<()> {
    let case = TestCase::kernel();
    let first = case.api_browser()?.acting_as(user())?;
    let second = case
        .api_browser()?
        .get("/user", options())?
        .assert_not_authenticated()?;

    assert!(!first.client().same(second.client()));

    first
        .get("/user", options())?
        .assert_authenticated_as("kevin")?;

    Ok(())
}

#[test]
fn configured_api_class_is_used_by_factories_switches_and_callbacks() -> Result<()> {
    let case = TestCase::kernel();
    case.set_server("API_BROWSER_CLASS", CUSTOM_API_BROWSER);

    assert!(case.api_browser()?.is_instance(CUSTOM_API_BROWSER));

    let api = case.html_browser()?.api()?;
    assert_eq!(api.class(), CUSTOM_API_BROWSER);
    CustomApiBrowser(api.core().clone()).using(|browser: CustomApiBrowser| {
        browser.get("/page2", options())?.assert_contains("success")
    })?;

    Ok(())
}

#[rstest]
fn invalid_api_classes_are_rejected(
    #[values(HTML_BROWSER, ABSTRACT_API_BROWSER, "MissingApiBrowser")] class: &str,
    #[values(false, true)] switch: bool,
) -> Result<()> {
    let case = TestCase::kernel();
    case.set_server("API_BROWSER_CLASS", class);

    let result = if switch {
        case.html_browser()?.api()
    } else {
        case.api_browser()
    };
    assert_throws(
        result,
        "LogicException",
        "\"API_BROWSER_CLASS\" env variable must reference a concrete class",
    );

    Ok(())
}

#[rstest]
#[case::name(KERNEL_BROWSER.to_owned())]
#[case::absolute_name(format!("\\{KERNEL_BROWSER}"))]
#[case::small_letters(KERNEL_BROWSER.to_lowercase())]
fn the_old_kernel_browser_default_is_mapped_to_html(
    #[case] class: String,
    #[values(false, true)] switch: bool,
) -> Result<()> {
    let case = TestCase::kernel();
    case.set_server("KERNEL_BROWSER_CLASS", &class);

    let deprecations = capture_deprecations(|| {
        let html = if switch {
            case.api_browser()?.html()?
        } else {
            case.html_browser()?
        };

        assert!(html.is_instance(HTML_BROWSER));

        html.visit("/page1")?.assert_see("h1 title").map(drop)
    })?;

    assert_eq!(deprecations.len(), 1);
    assert!(deprecations[0].contains("1.16"));
    assert!(deprecations[0].contains("KERNEL_BROWSER_CLASS"));
    assert!(deprecations[0].contains(HTML_BROWSER));

    Ok(())
}

#[test]
fn switching_back_preserves_the_custom_html_browser() -> Result<()> {
    let case = TestCase::kernel();
    case.set_server("KERNEL_BROWSER_CLASS", CUSTOM_HTML_BROWSER);

    let html = case.html_browser()?;

    assert!(html.is_instance(CUSTOM_HTML_BROWSER));
    assert!(html.same(&html.api()?.html()?));

    CustomHtmlBrowser(html.api()?.html()?.core().clone())
        .homepage()?
        .assert_on("/page1")?;

    assert!(case.api_browser()?.html()?.is_instance(CUSTOM_HTML_BROWSER));

    Ok(())
}

#[test]
fn legacy_subclasses_keep_their_overrides_defaults_and_identity() -> Result<()> {
    let case = TestCase::kernel();
    case.set_server("KERNEL_BROWSER_CLASS", LEGACY_KERNEL_BROWSER);

    let deprecations = capture_deprecations(|| {
        let browser = case
            .html_browser()?
            .visit("/page1")?
            .assert_see("h1 title")?;
        let html = LegacyKernelBrowser(browser.core().clone());

        #[expect(deprecated, reason = "tests the deprecated method")]
        let posted = KernelBrowserMethods::post(html.clone(), "/http-method", options())?;
        assert!(html.same(&posted));

        let html = html.assert_contains("\"x-legacy\":[\"yes\"]")?;
        html.clone()
            .configure_defaults()
            .api()?
            .get("/http-method", options())?
            .assert_json_matches("headers.\"x-legacy\"", php_array!["configured"])?;

        assert!(html.same(&html.api()?.html()?));

        Ok(())
    })?;

    assert_eq!(deprecations.len(), 2, "{deprecations:?}");
    assert!(deprecations[0].contains("extend Zenstruck\\Browser\\HtmlBrowser instead"));
    assert!(deprecations[1].contains("->api()->post()"));

    Ok(())
}

#[test]
#[expect(deprecated, reason = "tests the deprecated methods")]
fn legacy_json_helpers_and_injection_emit_one_deprecation_per_call() -> Result<()> {
    let case = TestCase::kernel();
    let html = case.html_browser()?;
    let foo_bar = php_array!["foo" => "bar"];
    html.api()?
        .post("/json", HttpOptions::json(foo_bar.clone()))?;

    let deprecations = capture_deprecations(|| {
        assert!(html.same(&KernelBrowserMethods::set_default_http_options(
            html.clone(),
            HttpOptions::json(Value::Null),
        )));
        assert!(html.same(&KernelBrowserMethods::assert_json(html.clone())?));
        assert!(html.same(&KernelBrowserMethods::assert_json_matches(
            html.clone(),
            "foo",
            "bar"
        )?));
        assert_eq!(
            KernelBrowserMethods::json(&html)?.decoded()?,
            foo_bar.clone().into()
        );

        html.clone()
            .using(|json: Json| json.assert_matches("foo", "bar"))
            .map(drop)
    })?;

    assert_eq!(deprecations.len(), 5, "{deprecations:?}");

    Ok(())
}

#[test]
fn api_methods_do_not_emit_migration_deprecations() -> Result<()> {
    let case = TestCase::kernel();
    let deprecations = capture_deprecations(|| {
        case.api_browser()?
            .set_default_http_options(HttpOptions::json(Value::Null))
            .post("/json", HttpOptions::json(php_array!["foo" => "bar"]))?
            .assert_json()?
            .assert_json_matches("foo", "bar")?
            .using(|json: Json| json.assert_matches("foo", "bar"))?
            .get("/xml", options())?
            .assert_xml()?
            .html()?
            .visit("/page1")?
            .assert_html()
            .map(drop)
    })?;

    assert!(deprecations.is_empty(), "{deprecations:?}");

    Ok(())
}

#[test]
fn api_browsers_expose_xml_crawlers_but_no_html_operations() -> Result<()> {
    let case = TestCase::kernel();
    let api = case.api_browser()?.get("/xml", options())?.assert_xml()?;

    assert_eq!(api.class(), API_BROWSER);
    api.using(|crawler: Crawler| {
        assert_eq!(crawler.filter("url loc").unwrap().count(), 2);
    })?;

    Ok(())
}

#[test]
fn failure_capture_uses_the_active_view_once_and_keeps_shared_artifacts() -> Result<()> {
    let case = TestCase::kernel();
    let extension = BrowserExtension::new();
    extension.execute_before_first_test();
    extension.execute_before_test("api");
    let html = case.html_browser()?.visit("/page1")?;
    let api = html.api()?.get("/http-method", options())?;
    api.html()?.api()?.save_source("api.txt")?;

    assert_eq!(html.saved_artifacts(), api.saved_artifacts());

    extension.execute_after_test_failure("api", "failure");

    let contents = fs::read(case.source("failure_api__0.json")).unwrap();
    let Value::Array(contents) = decode_assoc(&contents, 512, false).unwrap() else {
        panic!("not an object");
    };
    assert_eq!(contents.get(&"method".into()), Some(&Value::string("GET")));
    assert!(!case.source("failure_api__1.json").exists());
    assert!(!case.source("failure_api__0.html").exists());
    let artifacts = html.saved_artifacts();
    let (_, files) = artifacts
        .iter()
        .find(|(name, _)| name == "Saved Source Files")
        .unwrap();
    assert_eq!(files.len(), 2);

    Ok(())
}

#[rstest]
#[case::html_from_an_existing_html_view(false, "/page1", "html")]
#[case::json_from_an_existing_api_view(true, "/http-method", "json")]
#[case::xml_from_an_existing_html_view(false, "/xml", "xml")]
#[case::text_from_an_existing_api_view(true, "/text", "txt")]
fn failure_capture_uses_the_current_response_format(
    #[case] api_request: bool,
    #[case] uri: &str,
    #[case] extension: &str,
) -> Result<()> {
    let case = TestCase::kernel();
    let handler = BrowserExtension::new();
    handler.execute_before_first_test();
    handler.execute_before_test("response");
    if api_request {
        let browser = case.api_browser()?;
        browser.html()?;
        browser.get(uri, options())?;
    } else {
        let browser = case.html_browser()?;
        browser.api()?;
        browser.visit(uri)?;
    }

    handler.execute_after_test_failure("response", "failure");

    assert!(
        case.source(&format!("failure_response__0.{extension}"))
            .is_file()
    );
    assert_eq!(fs::read_dir(case.source("")).unwrap().count(), 1);

    Ok(())
}
