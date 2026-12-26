//! The JSON assertions compared with those of PHP
//! (`scripts/record.sh json`).
//!
//! Upstream: none

use std::panic::{self, AssertUnwindSafe};
use std::sync::LazyLock;
use std::{fmt, fs, result};

use php2rs_compatibility_tools::value::{Thrown, Value, vectors};
use php2rs_zenstruck_browser::assert::{AssertionFailed, Expect as _};
use php2rs_zenstruck_browser::{Json, Result};
use serde_json::Value as Recorded;

static DATA: LazyLock<Recorded> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/json.json");

    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
});

/// The text of an exception without what `docs/differences.md` lists: the
/// comparison of two values that PHPUnit formats, the place of a call, and
/// the order of the types in a sequence that cannot be sorted.
fn comparable(message: &str) -> String {
    let end = ["\n--- Expected", "\nExpected: ", ", called in "]
        .iter()
        .filter_map(|text| message.find(text))
        .min()
        .unwrap_or(message.len());
    let message = &message[..end];
    if let Some((start, types)) = message.split_once("encountered a type mismatch in sequence: ") {
        let mut types: Vec<&str> = types.split(", ").collect();
        types.sort_unstable();
        return format!("{start}{types:?}");
    }

    message.to_owned()
}

/// The exception as the recorder writes it: PHPUnit has the failures.
fn failure(error: &Thrown) -> (String, String) {
    let class = if error.class == AssertionFailed::CLASS {
        "PHPUnit\\Framework\\AssertionFailedError"
    } else {
        &error.class
    };

    (
        class.to_owned(),
        comparable(&error.message.to_string_lossy()),
    )
}

fn text(value: &Recorded) -> &str {
    value.as_str().unwrap()
}

/// Collects the cases that differ, and shows the first of them.
#[derive(Default)]
struct Report {
    cases: usize,
    differences: Vec<String>,
}

impl Report {
    #[expect(
        clippy::disallowed_methods,
        reason = "a panic is one of the differences"
    )]
    fn check<T: PartialEq + fmt::Debug>(
        &mut self,
        case: impl FnOnce() -> String,
        expected: &T,
        actual: impl FnOnce() -> T,
    ) {
        self.cases += 1;
        let actual = panic::catch_unwind(AssertUnwindSafe(actual));
        if actual.as_ref().ok() != Some(expected) {
            let actual = actual.map_or_else(|_| "a panic".to_owned(), |v| format!("{v:?}"));
            let case = case();
            self.differences
                .push(format!("{case}\n  PHP:  {expected:?}\n  Rust: {actual}"));
        }
    }

    fn finish(self) {
        let (count, cases) = (self.differences.len(), self.cases);
        assert!(cases > 0);
        assert!(
            count == 0,
            "{count} of {cases} cases differ:\n{}",
            self.differences[..count.min(40)].join("\n")
        );
    }
}

type Answer = result::Result<String, (String, String)>;

/// The value with its types. A closure is only its class.
fn describe(value: &Value) -> String {
    format!("{value:?}").replace(
        "GenericObject { class: \"Closure\", properties: {} }",
        "Closure",
    )
}

fn check_searches(name: &str, json: impl Fn(&str) -> Result<Json>) {
    let mut report = Report::default();
    for document in DATA[name].as_array().unwrap() {
        let (source, searches) = (text(&document[0]), document[1].as_array().unwrap());
        for search in searches {
            let expression = text(&search[0]);
            let expected: Answer = if search[1][0] == "throws" {
                Err((
                    text(&search[1][1]).to_owned(),
                    comparable(text(&search[1][2])),
                ))
            } else {
                Ok(describe(&vectors::decode(&search[1]).unwrap()))
            };
            report.check(
                || format!("{expression}\n  in {source}"),
                &expected,
                || {
                    json(source)
                        .and_then(|json| json.search(expression))
                        .map(|value| describe(&value))
                        .map_err(|error| failure(&error))
                },
            );
        }
    }
    report.finish();
}

#[test]
fn jmespath_searches_as_php() {
    check_searches("search", |source| Json::new(source));
}

#[test]
fn json_path_searches_as_php() {
    check_searches("json_path", |source| {
        Json::new(source).map(|json| json.using_json_path())
    });
}

fn recorded_failure(recorded: &Recorded) -> Option<(String, String)> {
    recorded
        .as_array()
        .map(|error| (text(&error[0]).to_owned(), comparable(text(&error[1]))))
}

#[test]
fn schemas_validate_as_php() {
    let mut report = Report::default();
    for case in DATA["schema"].as_array().unwrap() {
        let (document, schema) = (text(&case[0]), text(&case[1]));
        report.check(
            || format!("{document}\n  with {schema}"),
            &recorded_failure(&case[2]),
            || {
                Json::new(document)
                    .and_then(|json| json.assert_matches_schema(schema))
                    .err()
                    .map(|error| failure(&error))
            },
        );
    }
    report.finish();
}

fn call(json: Json, method: &str, arguments: &[Value]) -> Result<Json> {
    let value = || arguments[0].clone();
    let selector = || {
        value()
            .to_php_string()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let count = || match value() {
        Value::Int(count) => usize::try_from(count).unwrap(),
        value => panic!("{value:?}"),
    };
    match method {
        "isEmpty" => json.is_empty(),
        "isNotEmpty" => json.is_not_empty(),
        "isNull" => json.is_null(),
        "isNotNull" => json.is_not_null(),
        "hasCount" => json.has_count(count()),
        "doesNotHaveCount" => json.does_not_have_count(count()),
        "contains" => json.contains(value()),
        "doesNotContain" => json.does_not_contain(value()),
        "equals" => json.equals(value()),
        "isNotEqualTo" => json.is_not_equal_to(value()),
        "is" => json.is(value()),
        "isNot" => json.is_not(value()),
        "isTrue" => json.is_true(),
        "isFalse" => json.is_false(),
        "isTruthy" => json.is_truthy(),
        "isFalsy" => json.is_falsy(),
        "isGreaterThan" => json.is_greater_than(value()),
        "isGreaterThanOrEqualTo" => json.is_greater_than_or_equal_to(value()),
        "isLessThan" => json.is_less_than(value()),
        "isLessThanOrEqualTo" => json.is_less_than_or_equal_to(value()),
        "isSubsetOf" => json.is_subset_of(value()),
        "hasSubset" => json.has_subset(value()),
        "isNotSubsetOf" => json.is_not_subset_of(value()),
        "notHasSubset" => json.not_has_subset(value()),
        "assertHas" => json.assert_has(&selector()),
        "assertMissing" => json.assert_missing(&selector()),
        "assertMatches" => json.assert_matches(&selector(), arguments[1].clone()),
        "assertThat" => json.assert_that(&selector(), Json::is_not_empty),
        "assertThatEach" => json.assert_that_each(&selector(), Json::is_not_empty),
        method => panic!("{method}"),
    }
}

#[test]
fn asserts_as_php() {
    let mut report = Report::default();
    for case in DATA["assertions"].as_array().unwrap() {
        let (document, method) = (text(&case[0]), text(&case[1]));
        let arguments: Vec<Value> = case[2]
            .as_array()
            .unwrap()
            .iter()
            .map(|argument| vectors::decode(argument).unwrap())
            .collect();
        report.check(
            || format!("{method} {arguments:?}\n  of {document}"),
            &recorded_failure(&case[3]),
            || {
                Json::new(document)
                    .and_then(|json| call(json, method, &arguments))
                    .err()
                    .map(|error| failure(&error))
            },
        );
    }
    report.finish();
}
