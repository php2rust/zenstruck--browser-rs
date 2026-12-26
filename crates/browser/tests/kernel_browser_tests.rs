//! The tests of the browser of a kernel, which both kinds of test case run
//! (`each_case`), and the two tests of the `WebTestCase`.
//!
//! Upstream: zenstruck/browser tests/KernelBrowserTests.php tests/KernelBrowserKernelTestCaseTest.php tests/KernelBrowserWebTestCaseTest.php

#![expect(clippy::disallowed_types, reason = "the session is shared (Arc)")]

use std::cell::RefCell;
use std::fs;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_zenstruck_browser::assert::ExpectedException;
use php2rs_zenstruck_browser::{
    ApiMethods as _, Browser as _, Htmlable as _, HttpOptions, Json, KernelBrowser, Result,
};
use symfony_framework_bundle::kernel_browser::BrowserContainer;
use symfony_framework_bundle::test::web_test_assertions::assert_response_status_code_same;
use symfony_http_foundation::session::session_interface::SessionInterface;

use crate::fixture::browsers::CustomHttpOptions;
use crate::fixture::test_case::{HasKernel as _, TestCase, each_case};
use crate::support::catch_var_dumper_output;

fn options() -> HttpOptions {
    HttpOptions::new()
}

/// `['headers' => [$name => $value]]`.
fn header(name: &str, value: &str) -> HttpOptions {
    options().with_header(name, value)
}

#[test]
fn session_started_by_the_test_is_available_on_any_host() {
    each_case(|case| {
        case.browser()?
            .using(|session: Arc<dyn SessionInterface>| {
                session
                    .set("key", Value::string("no domain on the cookie"))
                    .unwrap();
            })?
            .visit("http://example.test/read-session")?
            .assert_contains("no domain on the cookie")?;

        Ok(())
    });
}

#[test]
fn can_use_kernel_browser_as_typehint() {
    each_case(|case| {
        case.browser()?
            .using(|browser: KernelBrowser| browser.visit("/redirect1"))?
            .assert_on("/page1")?;

        Ok(())
    });
}

/// `$first === $second`.
fn same_container(containers: &[BrowserContainer]) -> bool {
    match containers {
        [
            BrowserContainer::Test(first),
            BrowserContainer::Test(second),
        ] => first == second,
        [
            BrowserContainer::Kernel(first),
            BrowserContainer::Kernel(second),
        ] => Arc::ptr_eq(first, second),
        _ => panic!("not two containers of the same kind"),
    }
}

#[test]
fn reboots_the_kernel_between_requests_by_default() {
    each_case(|case| {
        let containers = RefCell::new(Vec::new());
        let collect = |container: BrowserContainer| containers.borrow_mut().push(container);

        case.browser()?
            .visit("/page1")?
            .using(collect)?
            .visit("/page2")?
            .using(collect)?;

        // a reboot rebuilds the container, so two requests cannot share one
        assert!(!same_container(&containers.borrow()));

        Ok(())
    });
}

#[test]
fn can_disable_reboot() {
    each_case(|case| {
        let containers = RefCell::new(Vec::new());
        let collect = |container: BrowserContainer| containers.borrow_mut().push(container);

        case.browser()?
            .disable_reboot()
            .visit("/page1")?
            .using(collect)?
            .visit("/page2")?
            .using(collect)?;

        assert!(same_container(&containers.borrow()));

        Ok(())
    });
}

#[test]
fn can_re_enable_reboot() {
    each_case(|case| {
        let containers = RefCell::new(Vec::new());
        let collect = |container: BrowserContainer| containers.borrow_mut().push(container);

        case.browser()?
            .disable_reboot()
            .visit("/page1")?
            .using(collect)?
            .enable_reboot()
            .visit("/page2")?
            .using(collect)?;

        assert!(!same_container(&containers.borrow()));

        Ok(())
    });
}

#[test]
fn http_method_actions() {
    each_case(|case| {
        case.api_browser()?
            .get("/http-method", options())?
            .assert_successful()?
            .assert_contains(r#""method":"GET""#)?
            .post("/http-method", options())?
            .assert_successful()?
            .assert_contains(r#""method":"POST""#)?
            .patch("/http-method", options())?
            .assert_successful()?
            .assert_contains(r#""method":"PATCH""#)?
            .delete("/http-method", options())?
            .assert_successful()?
            .assert_contains(r#""method":"DELETE""#)?
            .put("/http-method", options())?
            .assert_successful()?
            .assert_contains(r#""method":"PUT""#)?
            .assert_contains(r#""ajax":false"#)?
            .post(
                "/http-method",
                options()
                    .as_json(php_array!["foo" => "bar"])
                    .with_headers(php_array!["X-Foo" => "Bar"])
                    .as_ajax(),
            )?
            .assert_contains(r#""content-type":["application\/json"]"#)?
            .assert_contains(r#""x-foo":["Bar"]"#)?
            .assert_contains(r#""content":{"foo":"bar"}"#)?
            .assert_contains(r#""ajax":true"#)?
            .post(
                "/http-method",
                HttpOptions::json_ajax(php_array!["foo" => "bar"]).with_header("X-Foo", "Bar"),
            )?
            .assert_contains(r#""content-type":["application\/json"]"#)?
            .assert_contains(r#""x-foo":["Bar"]"#)?
            .assert_contains(r#""content":{"foo":"bar"}"#)?
            .assert_contains(r#""ajax":true"#)?
            .post(
                "/http-method",
                CustomHttpOptions::api("my-token", Value::Null),
            )?
            .assert_contains(r#""content-type":["application\/json"]"#)?
            .assert_contains(r#""x-token":["my-token"]"#)?
            .post(
                "/http-method",
                HttpOptions::json(Value::Null).with_header("content-type", "application/ld+json"),
            )?
            .assert_contains(r#""content-type":["application\/ld+json"]"#)?
            .post("/http-method?q1=qv1", options())?
            .assert_contains(r#""query":{"q1":"qv1"}"#)?
            .post(
                "/http-method",
                options().with_query(php_array!["q1" => "qv1"]),
            )?
            .assert_contains(r#""query":{"q1":"qv1"}"#)?
            .post(
                "/http-method?q1=qv1",
                options().with_query(php_array!["q2" => "qv2"]),
            )?
            .assert_contains(r#""query":{"q1":"qv1","q2":"qv2"}"#)?
            .post(
                "/http-method",
                options().with_body(php_array!["b1" => "bv1"]),
            )?
            .assert_contains(r#""request":{"b1":"bv1"}"#)?;

        Ok(())
    });
}

#[test]
fn can_set_default_http_options() {
    each_case(|case| {
        case.api_browser()?
            .set_default_http_options(header("x-foo", "bar"))
            .post("/http-method", options())?
            .assert_contains(r#""x-foo":["Bar"]"#)?
            .post("/http-method", header("x-bar", "foo"))?
            .assert_contains(r#""x-bar":["Foo"]"#)?
            .assert_contains(r#""x-foo":["Bar"]"#)?;

        Ok(())
    });
}

#[test]
fn default_http_options_are_not_mutated_by_request_options() {
    each_case(|case| {
        case.api_browser()?
            .set_default_http_options(header("x-foo", "bar"))
            .post(
                "/http-method",
                header("x-foo", "baz")
                    .with_query(php_array!["q1" => "qv1"])
                    .as_json(php_array!["b1" => "bv1"])
                    .as_ajax(),
            )?
            .assert_contains(r#""x-foo":["Baz"]"#)?
            .assert_contains(r#""query":{"q1":"qv1"}"#)?
            .assert_contains(r#""content":{"b1":"bv1"}"#)?
            .assert_contains(r#""ajax":true"#)?
            .post("/http-method", options())?
            .assert_contains(r#""x-foo":["Bar"]"#)?
            .assert_contains(r#""query":[]"#)?
            .assert_contains(r#""content":null"#)?
            .assert_contains(r#""ajax":false"#)?;

        Ok(())
    });
}

#[test]
fn can_handle_any_content_type() {
    each_case(|case| {
        case.api_browser()?
            .get("/text", options())?
            .assert_header_contains("content-type", "text/plain")?
            .assert_successful()?
            .assert_status(200)?
            .assert_contains("text content")?;

        Ok(())
    });
}

/// `['json' => ['foo' => ['bar' => …, 'bam' => …, 'boo' => …]]]`.
fn nested() -> Value {
    php_array![
        "bar" => php_array!["baz" => 1],
        "bam" => php_array!["baz" => 2],
        "boo" => php_array!["baz" => 3],
    ]
    .into()
}

#[test]
fn can_assert_json_matches() {
    each_case(|case| {
        case.api_browser()?
            .post(
                "/json",
                HttpOptions::json(php_array!["foo" => nested(), "@some:count" => 6]),
            )?
            .assert_json()?
            .assert_json_matches("foo.bar.baz", 1)?
            .assert_json_matches("foo.*.baz", php_array![1, 2, 3])?
            .assert_json_matches("length(foo)", 3)?
            .assert_json_matches("\"@some:count\"", 6)?;

        Ok(())
    });
}

#[test]
fn assert_content_types() {
    each_case(|case| {
        case.api_browser()?
            .get("/json", options())?
            .assert_successful()?
            .assert_json()?
            .get("/xml", options())?
            .assert_xml()?
            .get("/page1", options())?
            .assert_content_type("html")?
            .get("/zip", options())?
            .assert_content_type("zip")?;

        Ok(())
    });
}

/// The first dump, which is a text.
fn first_text(output: &[Value]) -> String {
    match output {
        [Value::String(text), ..] => text.to_string_lossy().into_owned(),
        _ => panic!("no text: {output:?}"),
    }
}

#[test]
fn can_dump_empty_json_request() {
    each_case(|case| {
        let output = catch_var_dumper_output(|| {
            case.api_browser()?
                .post("/json", options())?
                .dump()
                .map(drop)
        })?;

        assert!(first_text(&output).contains("content-type: application/json"));

        Ok(())
    });
}

fn foo_bar() -> HttpOptions {
    HttpOptions::json(php_array!["foo" => "bar"])
}

#[test]
fn can_dump_json_response_as_array() {
    each_case(|case| {
        let output = catch_var_dumper_output(|| {
            case.api_browser()?
                .post("/json", foo_bar())?
                .dump()
                .map(drop)
        })?;

        assert!(first_text(&output).contains("    \"foo\": \"bar\""));

        Ok(())
    });
}

#[test]
fn dump_includes_headers_and_status() {
    each_case(|case| {
        let output = catch_var_dumper_output(|| {
            case.api_browser()?
                .get("/page1", options())?
                .dump()
                .map(drop)
        })?;
        let output = first_text(&output);

        assert!(output.contains("(200)"));
        assert!(output.contains("content-type: text/html;"));

        Ok(())
    });
}

#[test]
fn can_dump_json_array_key() {
    each_case(|case| {
        let output = catch_var_dumper_output(|| {
            case.api_browser()?
                .post("/json", foo_bar())?
                .dump_selected("foo")
                .map(drop)
        })?;

        assert_eq!(output[0], Value::string("bar"));

        Ok(())
    });
}

#[test]
fn can_dump_json_path_expression() {
    each_case(|case| {
        let output = catch_var_dumper_output(|| {
            case.api_browser()?
                .post("/json", HttpOptions::json(php_array!["foo" => nested()]))?
                .dump_selected("foo.*.baz")
                .map(drop)
        })?;

        assert_eq!(output[0], php_array![1, 2, 3].into());

        Ok(())
    });
}

#[test]
fn can_save_formatted_json_source() {
    each_case(|case| {
        case.api_browser()?
            .get("/http-method", options())?
            .save_source("/source.txt")?;
        let contents = fs::read_to_string(case.source("source.txt")).unwrap();

        assert!(contents.contains("/http-method"));
        assert!(contents.contains("    \"content\": null,"));

        Ok(())
    });
}

#[test]
fn can_save_source_when_exception() {
    each_case(|case| {
        case.api_browser()?
            .get("/invalid-page", options())?
            .assert_status(404)?
            .save_source("/source.txt")?;
        let contents = fs::read_to_string(case.source("source.txt")).unwrap();

        assert!(contents.contains("No route found for"));

        Ok(())
    });
}

#[test]
fn can_access_json_object() {
    each_case(|case| {
        let json = case
            .api_browser()?
            .post("/json", foo_bar())?
            .assert_successful()?
            .json()?;

        assert_eq!(json.decoded()?, php_array!["foo" => "bar"].into());

        Ok(())
    });
}

#[test]
fn can_use_json_object() {
    each_case(|case| {
        case.api_browser()?
            .post("/json", foo_bar())?
            .assert_successful()?
            .using(|json: Json| json.assert_matches("foo", "bar"))?;

        Ok(())
    });
}

#[test]
fn can_dump_xml_selector() {
    each_case(|case| {
        let output = catch_var_dumper_output(|| {
            case.api_browser()?
                .get("/xml", options())?
                .dump_selected("url loc")
                .map(drop)
        })?;

        assert_eq!(
            output,
            [
                Value::string("<loc>https://www.example.com/page1</loc>"),
                Value::string("<loc attr=\"attribute\">https://www.example.com/page2</loc>"),
            ]
        );

        Ok(())
    });
}

#[test]
fn can_access_the_xml_crawler() {
    each_case(|case| {
        let crawler = case
            .api_browser()?
            .get("/xml", options())?
            .crawler()?
            .filter("url loc")
            .unwrap();

        assert_eq!(crawler.count(), 2);

        Ok(())
    });
}

#[test]
fn can_expect_exception_for_http_request() {
    each_case(|case| {
        case.api_browser()?
            .expect_exception("Exception", None)
            .get("/exception", options())?
            .get("/page1", options())?
            .assert_successful()?
            .expect_exception("Exception", Some("exception thrown"))
            .post("/exception", options())?
            .expect_exception(
                ExpectedException::with("Throwable", |error| {
                    assert_eq!(error.message.to_string_lossy(), "exception thrown");

                    Ok(())
                }),
                None,
            )
            .put("/exception", options())?;

        Ok(())
    });
}

#[test]
fn calling_browser_ensures_kernel_is_shutdown() -> Result<()> {
    let case = TestCase::web();
    case.base().start_kernel();

    case.browser()?.visit("/page1")?.assert_successful()?;

    Ok(())
}

#[test]
fn can_use_native_web_test_case_assertions() -> Result<()> {
    let case = TestCase::web();
    case.browser()?.visit("/invalid-page")?.assert_status(404)?;

    assert_response_status_code_same(404, "", None).unwrap();

    Ok(())
}
