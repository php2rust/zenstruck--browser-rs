//! Upstream: zenstruck/browser tests/JsonPathTest.php

use std::cell::RefCell;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_zenstruck_browser::assert::Expect as _;
use php2rs_zenstruck_browser::{Json, Result};
use rstest::rstest;

use crate::support::assert_fails;

fn json_path(json: &str) -> Result<Json> {
    Ok(Json::new(json)?.using_json_path())
}

fn list<V: Into<Value>>(values: impl IntoIterator<Item = V>) -> Value {
    PhpArray::list(values.into_iter().map(Into::into)).into()
}

#[test]
fn the_default_engine_is_unchanged() -> Result<()> {
    let jmes_path = Json::new(r#"{"foo":"bar"}"#)?;

    assert_eq!(jmes_path.search("foo")?, Value::string("bar"));
    assert_eq!(jmes_path.using_json_path().search("$.foo")?, list(["bar"]));
    // the opt-in returns a new instance, it does not switch the original over
    assert_eq!(jmes_path.search("foo")?, Value::string("bar"));

    Ok(())
}

#[rstest]
#[case(r#"{"foo":"bar"}"#, "$.foo")]
#[case(r#"{"foo":{"bar": "baz"}}"#, "$.foo.bar")]
#[case(r#"[{"foo":"bar"}]"#, "$[0].foo")]
#[case(r#"{"foo":[{"bar": "baz"}]}"#, "$.foo[0].bar")]
#[case(r#"{"foo": 1}"#, "$.foo")]
#[case(r#"{"foo": ""}"#, "$.foo")]
#[case(r#"{"foo": 0}"#, "$.foo")]
#[case(r#"{"foo": false}"#, "$.foo")]
#[case(r#"{"foo": null}"#, "$.foo")]
#[case(r#"{"foo": {"bar": null}}"#, "$.foo.bar")]
#[case(r#"{"hydra:totalItems": 0}"#, "$['hydra:totalItems']")]
fn assert_has_passes_if_selector_exists(#[case] json: &str, #[case] selector: &str) -> Result<()> {
    assert_missing_fails_if_selector_exists(json, selector)?;
    json_path(json)?.assert_has(selector)?;

    Ok(())
}

fn assert_missing_fails_if_selector_exists(json: &str, selector: &str) -> Result<()> {
    assert_fails(
        json_path(json)?.assert_missing(selector),
        &format!("Element with selector \"{selector}\" exists but it should not."),
    );

    Ok(())
}

#[rstest]
#[case("{}", "$.foo")]
#[case(r#"{"foo":"bar"}"#, "$.bar")]
#[case(r#"{"foo":{"bar": "baz"}}"#, "$.foo.baz")]
#[case(r#"{"foo":[]}"#, "$.foo[*]")]
#[case("", "$.foo")]
fn assert_has_fails_if_selector_does_not_exist(
    #[case] json: &str,
    #[case] selector: &str,
) -> Result<()> {
    assert_missing_passes_if_selector_does_not_exist(json, selector)?;
    assert_fails(
        json_path(json)?.assert_has(selector),
        &format!("Element with selector \"{selector}\" not found."),
    );

    Ok(())
}

fn assert_missing_passes_if_selector_does_not_exist(json: &str, selector: &str) -> Result<()> {
    json_path(json)?.assert_missing(selector).map(drop)
}

// a query selects a LIST of nodes, so a single match is a one-element list
#[rstest]
#[case(r#"{"foo":"bar"}"#, "$.foo", list(["bar"]))]
#[case(r#"{"foo":{"bar":"baz"}}"#, "$.foo", list([php_array!["bar" => "baz"]]))]
#[case(r#"{"foo":[{"bar":1},{"bar":2}]}"#, "$.foo[*].bar", list([1, 2]))]
#[case(
    r#"{"foo":"bar","bar":"baz"}"#,
    "$",
    list([php_array!["foo" => "bar", "bar" => "baz"]])
)]
#[case(r#"{"foo":"bar"}"#, "$.missing", PhpArray::new().into())]
fn can_assert_a_query_matches(
    #[case] json: &str,
    #[case] expression: &str,
    #[case] expected: Value,
) -> Result<()> {
    json_path(json)?.assert_matches(expression, expected)?;

    Ok(())
}

#[test]
fn can_perform_assertion_on_a_selected_node() -> Result<()> {
    json_path(r#"{"foo":{"bar":"baz"}}"#)?
        .assert_that("$.foo.bar", |json| json.is_not_empty()?.equals("baz"))?;

    Ok(())
}

#[test]
fn an_assertion_on_a_single_node_receives_the_node_itself() -> Result<()> {
    assert_fails(
        json_path(r#"{"foo":{"bar":-5}}"#)?
            .assert_that("$.foo.bar", |json| json.is_greater_than(0)),
        "",
    );

    Ok(())
}

#[test]
fn an_assertion_on_a_query_selecting_several_nodes_is_refused() -> Result<()> {
    assert_fails(
        json_path(r#"{"foo":[1,2]}"#)?.assert_that("$.foo[*]", |_| Ok(())),
        "",
    );

    Ok(())
}

#[test]
fn a_nested_assertion_keeps_the_json_path_engine() -> Result<()> {
    json_path(r#"{"foo":{"bar":"baz"}}"#)?
        .assert_that("$.foo", |json| json.assert_matches("$.bar", list(["baz"])))?;

    Ok(())
}

#[rstest]
#[case(r#"{"foo":[1, 2]}"#, "$.foo[*]")]
#[case(r#"{"foo":[{"bar": 1}, {"bar": 2}]}"#, "$.foo[*].bar")]
fn can_perform_assertion_on_each_selected_node(
    #[case] json: &str,
    #[case] expression: &str,
) -> Result<()> {
    json_path(json)?.assert_that_each(expression, |json| json.is_greater_than(0))?;

    Ok(())
}

#[test]
fn assert_that_each_iterates_the_selected_nodes() -> Result<()> {
    for (expression, expected) in [
        ("$.foo", vec![list([1, 2])]),
        ("$.foo[*]", vec![1.into(), 2.into()]),
    ] {
        let seen = RefCell::new(Vec::new());
        json_path(r#"{"foo":[1, 2]}"#)?.assert_that_each(expression, |json| {
            seen.borrow_mut().push(json.decoded()?);

            Ok(())
        })?;
        assert_eq!(seen.into_inner(), expected);
    }

    Ok(())
}

#[rstest]
#[case("{}", "$.foo[*]")]
#[case(r#"{"foo": []}"#, "$.foo[*]")]
fn assert_that_each_fails_if_no_node_is_selected(
    #[case] json: &str,
    #[case] expression: &str,
) -> Result<()> {
    assert_fails(
        json_path(json)?.assert_that_each(expression, |_| Ok(())),
        "",
    );

    Ok(())
}

#[test]
fn an_invalid_expression_reports_the_syntax_error() -> Result<()> {
    let error = json_path(r#"{"foo":"bar"}"#)?
        .search("foo.bar")
        .unwrap_err();

    assert_eq!(
        error.class,
        "Symfony\\Component\\JsonPath\\Exception\\JsonCrawlerException"
    );

    Ok(())
}
