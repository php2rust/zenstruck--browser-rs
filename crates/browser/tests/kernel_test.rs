//! The answers of the test kernel compared with those of PHP
//! (`scripts/record.sh kernel`).
//!
//! Upstream: none

#![expect(clippy::disallowed_types, reason = "the browser shares its user")]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_zenstruck_browser::{ApiMethods as _, Browser as _, HttpOptions};
use symfony_security_core::user::in_memory_user::InMemoryUser;

use crate::fixture::kernel::DATA;
use crate::fixture::test_case::TestCase;

/// The kernel gives the status codes and the pages that PHP gave.
#[test]
fn answers_as_php() {
    let case = TestCase::kernel();
    let mut browser = case.api_browser().unwrap().intercept_redirects();
    let requests = DATA["requests"].as_array().unwrap();
    for (i, request) in requests.iter().enumerate() {
        let (method, url) = (request[0].as_str().unwrap(), request[1].as_str().unwrap());
        // The page has more than the errors of a request: see the recorder.
        if i == requests.len() - 1 {
            let user = InMemoryUser::new(Some("kevin"), Some("pass"), Vec::new(), true).unwrap();
            browser = browser.acting_as(Arc::new(user)).unwrap();
        }
        if i == requests.len() - 4 {
            browser.client().with_mut(|client| {
                client.get_cookie_jar().expire("MOCKSESSID", None, None);
            });
        }
        let mut options = HttpOptions::new();
        if let Some(parameters) = request[2].as_object() {
            let mut body = PhpArray::new();
            for (name, value) in parameters {
                body.insert(name.as_str(), Value::string(value.as_str().unwrap()));
            }
            options = options.with_body(body);
        }
        browser = browser.request(method, url, options).unwrap();
        let status = browser.session().get_status_code().unwrap();
        assert_eq!(status, request[3].as_i64().unwrap(), "{method} {url}");
        // The page of an error has the versions of PHP and Symfony.
        if status < 400 {
            let content = browser.content().unwrap();
            let (content, expected) = (content.to_string_lossy(), request[5].as_str().unwrap());
            // Mink trims the content.
            assert_eq!(content, expected.trim(), "{method} {url}");
        }
    }
}
