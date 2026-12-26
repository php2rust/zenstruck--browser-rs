//! Upstream: zenstruck/browser tests/HttpOptionsTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_zenstruck_browser::{HttpOptions, Result};
use symfony_http_foundation::uploaded_file::UploadedFile;

fn upload() -> UploadedFile {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/files/attachment.txt"
    );

    UploadedFile::new(path, "attachment.txt", None, None, true).unwrap()
}

fn body(options: &HttpOptions) -> Result<Value> {
    Ok(options.body()?.unwrap_or_default())
}

#[test]
fn defaults() -> Result<()> {
    let options = HttpOptions::new();

    assert_eq!(options.add_query_to_url("/")?, "/");
    assert!(options.files().is_empty());
    assert!(options.server().is_empty());
    assert_eq!(options.body()?, None);

    Ok(())
}

#[test]
fn can_configure_via_withers() -> Result<()> {
    let options = HttpOptions::new()
        .with_body("body value")
        .with_headers(php_array!["header1" => "header1 value"])
        .with_header("header2", "header2 value")
        .with_files([("file", upload())])
        .with_server(php_array!["server" => "server value"])
        .with_query(php_array!["param" => "param value"]);

    assert_eq!(options.add_query_to_url("/")?, "/?param=param+value");
    assert_eq!(options.files().len(), 1);
    assert!(options.files().contains_key(&"file".into()));
    assert_eq!(body(&options)?, Value::string("body value"));
    assert_eq!(
        options.server(),
        php_array![
            "server" => "server value",
            "HTTP_HEADER1" => "header1 value",
            "HTTP_HEADER2" => "header2 value",
        ]
    );

    Ok(())
}

/// PHP gives the options to the constructor. Here each has a method.
#[test]
fn can_configure_json_and_ajax_with_constructor_array() -> Result<()> {
    let options = HttpOptions::new()
        .with_headers(php_array!["header" => "header value"])
        .with_server(php_array!["server" => "server value"])
        .with_body("not used")
        .as_json(php_array!["json" => "body"])
        .as_ajax();

    assert_eq!(body(&options)?, Value::string(r#"{"json":"body"}"#));
    assert_eq!(
        options.server(),
        php_array![
            "server" => "server value",
            "HTTP_HEADER" => "header value",
            "HTTP_ACCEPT" => "application/json",
            "CONTENT_TYPE" => "application/json",
            "HTTP_X_REQUESTED_WITH" => "XMLHttpRequest",
        ]
    );

    Ok(())
}

#[test]
fn ajax_constructor() -> Result<()> {
    let options = HttpOptions::ajax();

    assert_eq!(options.body()?, None);
    assert_eq!(
        options.server(),
        php_array!["HTTP_X_REQUESTED_WITH" => "XMLHttpRequest"]
    );

    Ok(())
}

fn json_server() -> PhpArray {
    php_array!["HTTP_ACCEPT" => "application/json", "CONTENT_TYPE" => "application/json"]
}

fn json_ajax_server() -> PhpArray {
    php_array![
        "HTTP_ACCEPT" => "application/json",
        "CONTENT_TYPE" => "application/json",
        "HTTP_X_REQUESTED_WITH" => "XMLHttpRequest",
    ]
}

#[test]
fn json_constructor_with_value() -> Result<()> {
    let options = HttpOptions::json("value");

    assert_eq!(body(&options)?, Value::string("\"value\""));
    assert_eq!(options.server(), json_server());

    Ok(())
}

#[test]
fn json_constructor_with_no_value() -> Result<()> {
    let options = HttpOptions::json(Value::Null);

    assert_eq!(options.body()?, None);
    assert_eq!(options.server(), json_server());

    Ok(())
}

#[test]
fn json_ajax_constructor_with_value() -> Result<()> {
    let options = HttpOptions::json_ajax("value");

    assert_eq!(body(&options)?, Value::string("\"value\""));
    assert_eq!(options.server(), json_ajax_server());

    Ok(())
}

#[test]
fn json_ajax_constructor_with_no_value() -> Result<()> {
    let options = HttpOptions::json_ajax(Value::Null);

    assert_eq!(options.body()?, None);
    assert_eq!(options.server(), json_ajax_server());

    Ok(())
}

fn merged(other: HttpOptions) -> HttpOptions {
    HttpOptions::json_ajax(Value::Null)
        .with_headers(php_array!["header1" => "header1 value"])
        .with_query(php_array!["param" => "param value"])
        .with_files([("file", upload())])
        .with_server(php_array!["server" => "server value"])
        .merge(other)
}

/// PHP merges an array or an object; both are options here.
#[test]
fn can_merge_with_http_options_object() -> Result<()> {
    let options = merged(
        HttpOptions::json(php_array!["json" => "body"]).with_header("header2", "header2 value"),
    );

    assert_eq!(options.add_query_to_url("/")?, "/?param=param+value");
    assert!(options.files().contains_key(&"file".into()));
    assert_eq!(body(&options)?, Value::string(r#"{"json":"body"}"#));
    assert_eq!(
        options.server(),
        php_array![
            "server" => "server value",
            "HTTP_HEADER1" => "header1 value",
            "HTTP_HEADER2" => "header2 value",
            "HTTP_ACCEPT" => "application/json",
            "CONTENT_TYPE" => "application/json",
            "HTTP_X_REQUESTED_WITH" => "XMLHttpRequest",
        ]
    );

    let options = HttpOptions::ajax()
        .with_header("header1", "header1 value")
        .merge(HttpOptions::new().with_header("header2", "header2 value"));
    assert_eq!(options.body()?, None);
    assert_eq!(
        options.server(),
        php_array![
            "HTTP_HEADER1" => "header1 value",
            "HTTP_HEADER2" => "header2 value",
            "HTTP_X_REQUESTED_WITH" => "XMLHttpRequest",
        ]
    );

    Ok(())
}

#[test]
fn can_override_json_and_ajax_headers() -> Result<()> {
    let options = HttpOptions::json_ajax(Value::Null)
        .with_header("Accept", "application/ld+json")
        .with_header("Content-Type", "application/ld+json")
        .with_header("X-Requested-With", "something");

    assert_eq!(options.body()?, None);
    assert_eq!(
        options.server(),
        php_array![
            "HTTP_ACCEPT" => "application/ld+json",
            "CONTENT_TYPE" => "application/ld+json",
            "HTTP_X_REQUESTED_WITH" => "something",
        ]
    );

    Ok(())
}

#[test]
fn dots_in_query_string_are_preserved() -> Result<()> {
    let url = "/?nested.param=value&deeper.nested.param=y";

    assert_eq!(HttpOptions::new().add_query_to_url(url)?, url);

    Ok(())
}
