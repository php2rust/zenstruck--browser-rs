//! Upstream: zenstruck/browser tests/JsonEngineTest.php

use php2rs_zenstruck_browser::assert::Expect as _;
use php2rs_zenstruck_browser::{Json, Result};
use rstest::rstest;
use symfony_dotenv::Globals;

const NAME: &str = "BROWSER_JSON_ENGINE";

fn server(value: &str) -> Globals {
    let mut globals = Globals::new();
    globals.server.insert(NAME, value.into());

    globals
}

fn json(globals: &Globals) -> Result<Json> {
    Json::with_globals(r#"{"foo":{"bar":"baz"}}"#, globals)
}

#[test]
fn jmespath_is_the_default() -> Result<()> {
    json(&Globals::new())?.assert_that("foo.bar", |json| json.equals("baz"))?;

    Ok(())
}

#[rstest]
#[case::underscored("json_path")]
#[case::run_together("jsonpath")]
#[case::hyphenated("json-path")]
#[case::upper_case("JSON_PATH")]
fn the_variable_selects_json_path_for_an_instance_that_never_opted_in(
    #[case] spelling: &str,
) -> Result<()> {
    json(&server(spelling))?.assert_that("$.foo.bar", |json| json.equals("baz"))?;

    Ok(())
}

#[test]
fn the_variable_is_read_from_env_as_well_as_server() -> Result<()> {
    let mut globals = Globals::new();
    globals.env.insert(NAME, "json_path".into());
    json(&globals)?.assert_that("$.foo.bar", |json| json.equals("baz"))?;

    Ok(())
}

#[test]
fn naming_jmespath_leaves_it_selected() -> Result<()> {
    json(&server("jmespath"))?.assert_that("foo.bar", |json| json.equals("baz"))?;

    Ok(())
}

#[test]
fn an_unrecognised_engine_is_refused_and_names_both() {
    let error = json(&server("jsonpth")).unwrap_err();

    assert_eq!(error.class, "LogicException");
    assert_eq!(
        error.message.to_string_lossy(),
        "\"jsonpth\" is not a valid BROWSER_JSON_ENGINE: expected \"jmespath\" or \"json_path\"."
    );
}

#[test]
fn an_empty_variable_leaves_the_default_alone() -> Result<()> {
    json(&server("   "))?.assert_that("foo.bar", |json| json.equals("baz"))?;

    Ok(())
}

#[test]
fn opting_in_on_top_of_the_variable_is_harmless() -> Result<()> {
    json(&server("json_path"))?
        .using_json_path()
        .assert_that("$.foo.bar", |json| json.equals("baz"))?;

    Ok(())
}
