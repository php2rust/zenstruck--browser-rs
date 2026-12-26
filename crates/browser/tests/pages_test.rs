//! Steps of the browser on upstream's pages and on random pages, compared
//! with those of PHP (`scripts/record.sh pages`).
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the browser shares the globals; a panic is one of the differences"
)]

use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex};
use std::{fs, result};

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_zenstruck_browser::assert::AssertionFailed;
use php2rs_zenstruck_browser::{
    Browser as _, Core, HTML_BROWSER, Htmlable as _, KernelBrowser, Result,
};
use rstest::rstest;
use serde_json::{Value as Json, json};
use symfony_dotenv::Globals;
use symfony_framework_bundle::test::web_test_case::SharedClient;

use crate::fixture::kernel::with_page1;
use crate::fixture::test_case::TestCase;

const FILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/files/");

fn value(json: &Json) -> Value {
    decode_assoc(json.to_string().as_bytes(), 512, false).unwrap()
}

fn strings(json: &Json) -> Vec<&str> {
    json.as_array()
        .unwrap()
        .iter()
        .map(|text| text.as_str().unwrap())
        .collect()
}

fn click(browser: KernelBrowser, method: &str, arguments: &[Json]) -> Result<KernelBrowser> {
    let text = |index: usize| arguments[index].as_str().unwrap();
    match method {
        "visit" => browser.visit(text(0)),
        "click" => browser.click(text(0)),
        "clickAndIntercept" => browser.click_and_intercept(text(0)),
        "fillField" => browser.fill_field(text(0), text(1)),
        "checkField" => browser.check_field(text(0)),
        "uncheckField" => browser.uncheck_field(text(0)),
        "selectField" => browser.select_field(text(0), value(&arguments[1])),
        "selectFieldOption" => browser.select_field_option(text(0), text(1)),
        "selectFieldOptions" => browser.select_field_options(text(0), &strings(&arguments[1])),
        "attachFile" => {
            let files: Vec<_> = strings(&arguments[1])
                .iter()
                .map(|name| format!("{FILES}{name}"))
                .collect();
            match &*files {
                [file] => browser.attach_file(text(0), file),
                files => browser.attach_files(text(0), files),
            }
        }
        method => panic!("{method}"),
    }
}

fn check_page(browser: KernelBrowser, method: &str, arguments: &[Json]) -> Result<KernelBrowser> {
    let text = |index: usize| arguments[index].as_str().unwrap();
    match method {
        "assertSee" => browser.assert_see(text(0)),
        "assertNotSee" => browser.assert_not_see(text(0)),
        "assertSeeIn" => browser.assert_see_in(text(0), text(1)),
        "assertNotSeeIn" => browser.assert_not_see_in(text(0), text(1)),
        "assertSeeElement" => browser.assert_see_element(text(0)),
        "assertNotSeeElement" => browser.assert_not_see_element(text(0)),
        "assertElementCount" => browser
            .assert_element_count(text(0), arguments[1].as_u64().unwrap().try_into().unwrap()),
        "assertElementAttributeContains" => {
            browser.assert_element_attribute_contains(text(0), text(1), text(2))
        }
        "assertElementAttributeNotContains" => {
            browser.assert_element_attribute_not_contains(text(0), text(1), text(2))
        }
        "assertFieldEquals" => browser.assert_field_equals(text(0), text(1)),
        "assertFieldNotEquals" => browser.assert_field_not_equals(text(0), text(1)),
        "assertSelected" => browser.assert_selected(text(0), text(1)),
        "assertNotSelected" => browser.assert_not_selected(text(0), text(1)),
        "assertChecked" => browser.assert_checked(text(0)),
        "assertNotChecked" => browser.assert_not_checked(text(0)),
        "assertHtml" => browser.assert_html(),
        method => click(browser, method, arguments),
    }
}

fn step(browser: KernelBrowser, method: &str, arguments: &[Json]) -> Result<KernelBrowser> {
    let text = |index: usize| arguments[index].as_str().unwrap();
    match method {
        "assertContains" => browser.assert_contains(text(0)),
        "assertNotContains" => browser.assert_not_contains(text(0)),
        "assertOn" => browser.assert_on(text(0)),
        "assertNotOn" => browser.assert_not_on(text(0)),
        "assertStatus" => browser.assert_status(arguments[0].as_i64().unwrap()),
        "assertSuccessful" => browser.assert_successful(),
        "assertHeaderEquals" => browser.assert_header_equals(text(0), arguments[1].as_str()),
        "assertHeaderContains" => browser.assert_header_contains(text(0), text(1)),
        "assertContentType" => browser.assert_content_type(text(0)),
        "assertRedirected" => browser.assert_redirected(),
        method => check_page(browser, method, arguments),
    }
}

/// The class and the message of a failure as the recorder writes them,
/// without the comparison of the two values that PHPUnit formats and the place
/// of a call.
fn failure(class: &str, message: &str) -> Json {
    let class = if class == AssertionFailed::CLASS {
        "PHPUnit\\Framework\\AssertionFailedError"
    } else {
        class
    };
    let end = ["\n--- Expected", "\nExpected: ", ", called in "]
        .iter()
        .filter_map(|text| message.find(text))
        .min();

    json!([
        class,
        message[..end.unwrap_or(message.len())].replace(FILES, "FILES/")
    ])
}

/// The URL and what the page tells about the request.
fn answer(browser: &KernelBrowser) -> Json {
    let (url, content) = browser.client().with(|client| {
        let url = client.get_history().current().unwrap().get_uri().to_owned();
        let content = client
            .get_internal_response()
            .unwrap()
            .get_content()
            .to_string_lossy();

        (url, content.into_owned())
    });
    let mut answer = serde_json::from_str(&content).unwrap_or_default();
    if let (Json::Object(members), true) = (&mut answer, url.contains("/http-method")) {
        members.retain(|name, _| matches!(&**name, "method" | "query" | "request" | "files"));
    }
    if !answer.is_object() && !answer.is_array() {
        answer = Json::Null;
    }

    json!([url, answer])
}

/// The first difference of a scenario.
fn run(client: &SharedClient, scenario: &Json) -> result::Result<(), String> {
    client.with_mut(|client| client.get_cookie_jar().clear());
    let globals = Arc::new(Mutex::new(Globals::new()));
    let core = Core::new(HTML_BROWSER, client.clone(), PhpArray::new(), globals);
    let browser = KernelBrowser::from(core).follow_redirects().unwrap();
    for step_ in scenario[1].as_array().unwrap() {
        let (method, arguments) = (step_[0].as_str().unwrap(), step_[1].as_array().unwrap());
        let expected = match &step_[2] {
            Json::Null => Json::Null,
            error => failure(error[0].as_str().unwrap(), error[1].as_str().unwrap()),
        };
        let result = step(browser.clone(), method, arguments);
        let actual = result.err().map_or(Json::Null, |error| {
            failure(&error.class, &error.message.to_string_lossy())
        });
        if actual != expected {
            return Err(format!(
                "{method} {arguments:?}\n  PHP:  {expected}\n  Rust: {actual}"
            ));
        }
    }
    let actual = answer(&browser);
    if actual == scenario[2] {
        return Ok(());
    }

    Err(format!(
        "the answer\n  PHP:  {}\n  Rust: {actual}",
        scenario[2]
    ))
}

const PARTS: usize = 4;

#[rstest]
fn steps_as_php(#[values(0, 1, 2, 3)] part: usize) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/pages.json");
    let data: Json = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let scenarios = data["scenarios"].as_array().unwrap();
    let scenarios: Vec<_> = scenarios.iter().skip(part).step_by(PARTS).collect();
    let mut differences = Vec::new();
    let case = TestCase::kernel();
    let browser = case.browser().unwrap().disable_reboot();
    for scenario in &scenarios {
        let page = scenario[0].as_str();
        let result = with_page1(page, || {
            panic::catch_unwind(AssertUnwindSafe(|| run(browser.client(), scenario)))
                .unwrap_or_else(|_| Err("a panic".to_owned()))
        });
        if let Err(difference) = result {
            let steps: Vec<_> = scenario[1]
                .as_array()
                .unwrap()
                .iter()
                .map(|step| format!("{} {}", step[0], step[1]))
                .collect();
            let page = page.unwrap_or_default();
            differences.push(format!("{difference}\n  in {steps:?}\n{page}"));
        }
    }

    assert_ne!(scenarios, [] as [&serde_json::Value; 0]);
    assert!(
        differences.is_empty(),
        "{} of {} scenarios differ:\n{}",
        differences.len(),
        scenarios.len(),
        differences[..differences.len().min(40)].join("\n")
    );
}
