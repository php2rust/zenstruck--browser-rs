//! Upstream: zenstruck/browser tests/JsonTest.php

use php2rs_compatibility_tools::value::php_array;
use php2rs_zenstruck_browser::assert::Expect as _;
use php2rs_zenstruck_browser::{Json, Result};
use rstest::rstest;

use crate::support::assert_fails;

#[rstest]
#[case(r#"{"foo":"bar"}"#, "foo")]
#[case(r#"{"foo":{"bar": "baz"}}"#, "foo.bar")]
#[case(r#"[{"foo":"bar"}]"#, "[0].foo")]
#[case(r#"{"foo":[{"bar": "baz"}]}"#, "foo[0].bar")]
#[case(r#"{"foo": 1}"#, "foo")]
#[case(r#"{"foo": ""}"#, "foo")]
#[case(r#"{"foo": 0}"#, "foo")]
#[case(r#"{"foo": false}"#, "foo")]
#[case(r#"{"foo": null}"#, "foo")]
#[case(r#"{"foo": {"bar": null}}"#, "foo.bar")]
#[case(r#"{"foo": [{"bar": null}]}"#, "foo[0].bar")]
fn assert_has_passes_if_selector_exists(#[case] json: &str, #[case] selector: &str) -> Result<()> {
    assert_missing_fails_if_selector_exists(json, selector)?;
    Json::new(json)?.assert_has(selector)?;

    Ok(())
}

fn assert_missing_fails_if_selector_exists(json: &str, selector: &str) -> Result<()> {
    assert_fails(
        Json::new(json)?.assert_missing(selector),
        &format!("Element with selector \"{selector}\" exists but it should not."),
    );

    Ok(())
}

#[rstest]
#[case("{}", "foo")]
#[case(r#"{"foo":"bar"}"#, "bar")]
#[case(r#"{"foo":{"bar": "baz"}}"#, "foo.baz")]
fn assert_has_fails_if_selector_does_not_exist(
    #[case] json: &str,
    #[case] selector: &str,
) -> Result<()> {
    assert_missing_passes_if_selector_does_not_exist(json, selector)?;
    assert_fails(
        Json::new(json)?.assert_has(selector),
        &format!("Element with selector \"{selector}\" not found."),
    );

    Ok(())
}

fn assert_missing_passes_if_selector_does_not_exist(json: &str, selector: &str) -> Result<()> {
    Json::new(json)?.assert_missing(selector).map(drop)
}

#[rstest]
#[case("[]", 0)]
#[case("[1,2,3]", 3)]
fn can_assert_a_selector_has_count(
    #[case] json: &str,
    #[case] expected_count: usize,
) -> Result<()> {
    Json::new(json)?.has_count(expected_count)?;

    Ok(())
}

#[test]
fn can_perform_assertions_on_itself() -> Result<()> {
    Json::new(r#"["foo","bar"]"#)?
        .contains("bar")?
        .does_not_contain("food")?;

    Ok(())
}

type Asserter = fn(Json) -> Result<()>;

#[rstest]
#[case(r#"{"foo":{"bar":"baz"}}"#, "noop", |json: Json| json.is_null().map(drop))]
#[case(r#"{"foo":{"bar":"baz"}}"#, "foo.bar", |json: Json| {
    json.is_not_empty()?.equals("baz").map(drop)
})]
#[case(r#"{"hydra:totalItems":0}"#, "\"hydra:totalItems\"", |json: Json| json.is(0).map(drop))]
#[case(r#"{"hydra":{"totalItems":0}}"#, "hydra.totalItems", |json: Json| json.is(0).map(drop))]
fn can_perform_assertion_on_scalar_child(
    #[case] json: &str,
    #[case] selector: &str,
    #[case] asserter: Asserter,
) -> Result<()> {
    Json::new(json)?.assert_that(selector, asserter)?;

    Ok(())
}

#[rstest]
#[case(r#"{"foo":[1, 2]}"#, "foo")]
#[case(r#"{"foo":[{"bar": 1}, {"bar": 2}]}"#, "foo[*].bar")]
fn can_perform_assertion_on_array_child(#[case] json: &str, #[case] selector: &str) -> Result<()> {
    Json::new(json)?.assert_that_each(selector, |json| json.is_greater_than(0))?;

    Ok(())
}

#[rstest]
#[case("{}")]
#[case(r#"{"foo": "bar"}"#)]
#[case(r#"{"foo": []}"#)]
fn assert_that_each_throws_if_invalid_array_given(#[case] json: &str) -> Result<()> {
    assert_fails(Json::new(json)?.assert_that_each("foo", |_| Ok(())), "");

    Ok(())
}

#[test]
fn can_match_json_schema() -> Result<()> {
    Json::new(
        r#"{"foo1": "bar", "foo2": [1, 2], "foo3": {"bar": "baz"}, "foo4": [{"bar": "baz"}]}"#,
    )?
    .assert_matches_schema(
        r#"{
            "$schema": "http://json-schema.org/draft-04/schema#",
            "type": "object",
            "properties": {
                "foo1": { "type": "string" },
                "foo2": { "type": "array", "items": [ { "type": "integer" }, { "type": "integer" } ] },
                "foo3": { "type": "object", "properties": { "bar": { "type": "string" } }, "required": [ "bar" ] },
                "foo4": { "type": "array", "items": [ { "type": "object", "properties": { "bar": { "type": "string" } }, "required": [ "bar" ] } ] }
            },
            "required": [
                "foo1",
                "foo2",
                "foo3",
                "foo4"
            ]
        }"#,
    )?;

    Ok(())
}

#[test]
fn assoc_array_equals() -> Result<()> {
    Json::new(r#"{"foo": "bar", "bar": "baz"}"#)?
        .assert_matches("@", php_array!["bar" => "baz", "foo" => "bar"])?;

    Ok(())
}
