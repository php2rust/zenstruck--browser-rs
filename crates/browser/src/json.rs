//! Upstream: zenstruck/browser src/Browser/Json.php

#![expect(
    clippy::literal_string_with_formatting_args,
    reason = "the messages have placeholders"
)]

use php2rs_compatibility_tools::value::json::{
    EncodeFailure, JSON_PRETTY_PRINT, JSON_THROW_ON_ERROR, JSON_UNESCAPED_SLASHES, JsonError,
    decode_assoc, encode,
};
use php2rs_compatibility_tools::value::string::trim;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value};
use symfony_dotenv::Globals;
use symfony_json_path::{JsonCrawler, JsonCrawlerInterface};

use crate::assert::{self, Expect, context};
use crate::error::logic;
use crate::{Result, jmespath, json_schema};

const ENGINE_ENV_VAR: &str = "BROWSER_JSON_ENGINE";

/// What a JSON text is, with its error, for `JSON_THROW_ON_ERROR`.
pub fn json_exception(error: JsonError) -> Thrown {
    Thrown::new("JsonException", error.message(), error.code())
}

/// The error of `json_encode()`, for `JSON_THROW_ON_ERROR`.
pub fn encode_exception(failure: EncodeFailure) -> Thrown {
    match failure {
        EncodeFailure::Thrown(thrown) => thrown,
        EncodeFailure::Json { error, previous } => {
            let mut thrown = json_exception(error);
            thrown.previous = previous.map(Box::new);
            thrown
        }
    }
}

/// A JSON document, with assertions about its parts.
///
/// The methods of [`Expect`] are assertions about the decoded document.
#[derive(Clone, Debug)]
pub struct Json {
    source: PhpString,
    json_path: bool,
}

impl Json {
    /// `new Json($source)`: `source` with the engine that `BROWSER_JSON_ENGINE`
    /// in the environment of the process selects.
    ///
    /// # Errors
    ///
    /// A `LogicException` for an engine that is not known.
    pub fn new(source: impl Into<PhpString>) -> Result<Self> {
        Self::with_globals(source, &Globals::from_process(true))
    }

    /// As [`Self::new`], with the `$_ENV` and `$_SERVER` of a test.
    ///
    /// # Errors
    ///
    /// A `LogicException` for an engine that is not known.
    pub fn with_globals(source: impl Into<PhpString>, globals: &Globals) -> Result<Self> {
        Ok(Self {
            source: source.into(),
            json_path: json_path_is_configured(globals)?,
        })
    }

    /// A copy that resolves expressions with `JSONPath` (RFC 9535) instead of
    /// `JMESPath`.
    ///
    /// A `JSONPath` query selects a *list* of nodes, so every method works on
    /// that list: a query that matches one node gives a list with one element,
    /// and one that matches nothing gives an empty list.
    #[must_use]
    pub fn using_json_path(&self) -> Self {
        Self {
            source: self.source.clone(),
            json_path: true,
        }
    }

    /// The value of `expression` is `==` to `expected`.
    ///
    /// # Errors
    ///
    /// The failure, or the exception of the expression.
    pub fn assert_matches(self, expression: &str, expected: impl Into<Value>) -> Result<Self> {
        assert::that(self.search(expression)?).equals(expected)?;

        Ok(self)
    }

    /// `selector` selects an element.
    ///
    /// # Errors
    ///
    /// The failure, or the exception of the expression.
    pub fn assert_has(self, selector: &str) -> Result<Self> {
        assert::that(self.has(selector)?)
            .message(
                "Element with selector \"{selector}\" not found.",
                context([("selector", Value::string(selector))]),
            )
            .equals(true)?;

        Ok(self)
    }

    /// `selector` selects no element.
    ///
    /// # Errors
    ///
    /// The failure, or the exception of the expression.
    pub fn assert_missing(self, selector: &str) -> Result<Self> {
        assert::that(self.has(selector)?)
            .message(
                "Element with selector \"{selector}\" exists but it should not.",
                context([("selector", Value::string(selector))]),
            )
            .equals(false)?;

        Ok(self)
    }

    fn has(&self, selector: &str) -> Result<Value> {
        if self.json_path {
            return Ok(Value::Bool(!self.find_with_json_path(selector)?.is_empty()));
        }
        let selector = if selector.starts_with('[') {
            selector.to_owned()
        } else {
            format!("@.{selector}")
        };
        let (keys, key) = selector.rsplit_once('.').unwrap_or(("", &selector));

        self.search(&format!("contains(keys({keys}), '{key}')"))
    }

    /// Gives the element of `selector` to `assert`.
    ///
    /// With `JSONPath`, the query must select exactly one node, and `assert`
    /// gets that node.
    ///
    /// # Errors
    ///
    /// The failure of `assert`, or the exception of the expression.
    pub fn assert_that<T>(
        self,
        selector: &str,
        assert: impl FnOnce(Self) -> Result<T>,
    ) -> Result<Self> {
        let value = if self.json_path {
            let mut nodes = self.find_with_json_path(selector)?;
            let count = i64::try_from(nodes.len()).unwrap_or(i64::MAX);
            assert::that(count)
                .message(
                    "Expected selector \"{selector}\" to select exactly one node, {count} \
                     selected.",
                    context([
                        ("selector", Value::string(selector)),
                        ("count", count.into()),
                    ]),
                )
                .equals(1)?;
            nodes.pop().unwrap_or_default()
        } else {
            self.search(selector)?
        };
        assert(self.encode(&value)?)?;

        Ok(self)
    }

    /// Gives each element of the array of `selector` to `assert`.
    ///
    /// With `JSONPath`, `assert` gets each selected node: `$.foo[*]` selects
    /// each element of `foo`, and `$.foo` the one node with the array.
    ///
    /// # Errors
    ///
    /// The failure of `assert`, or the exception of the expression.
    pub fn assert_that_each<T>(
        self,
        selector: &str,
        mut assert: impl FnMut(Self) -> Result<T>,
    ) -> Result<Self> {
        let value = self.search(selector)?;
        let Value::Array(items) = &value else {
            return Err(assert::fail(
                "Value for selector \"{selector}\" is not an array.",
                &context([("selector", Value::string(selector))]),
            ));
        };
        assert::that(value.clone()).is_not_empty()?;
        for item in items.values() {
            assert(self.encode(item)?)?;
        }

        Ok(self)
    }

    /// The document is valid for `json_schema`.
    ///
    /// # Errors
    ///
    /// The failure with the errors of the document, or an exception for a
    /// schema that cannot be used.
    pub fn assert_matches_schema(self, json_schema: &str) -> Result<Self> {
        let errors = json_schema::validate(&self.source.to_string_lossy(), json_schema)?;
        let is_valid = errors.is_empty();
        let message = encode(&Value::Array(errors), 0, 512)
            .ok()
            .and_then(|encoded| encoded.json)
            .unwrap_or_default();
        assert::that(is_valid)
            .message(message, PhpArray::new())
            .is(true)?;

        Ok(self)
    }

    /// The value that `selector` selects, or with `JSONPath` the list of the
    /// selected nodes.
    ///
    /// # Errors
    ///
    /// The exception of the expression.
    pub fn search(&self, selector: &str) -> Result<Value> {
        if self.json_path {
            return Ok(Value::Array(PhpArray::list(
                self.find_with_json_path(selector)?,
            )));
        }

        jmespath::search(selector, &self.decoded()?)
    }

    /// The document as a PHP value, null for an empty text.
    ///
    /// # Errors
    ///
    /// A `JsonException` for a text that is not JSON.
    pub fn decoded(&self) -> Result<Value> {
        if trim(self.source.as_bytes()).is_empty() {
            return Ok(Value::Null);
        }

        decode_assoc(self.source.as_bytes(), 512, false).map_err(json_exception)
    }

    /// The document, formatted.
    ///
    /// # Errors
    ///
    /// A `JsonException` for a text that is not JSON.
    pub fn pretty(&self) -> Result<String> {
        let flags = JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR;
        encode(&self.decoded()?, flags, 512)
            .map(|encoded| encoded.json.unwrap_or_default())
            .map_err(encode_exception)
    }

    fn encode(&self, data: &Value) -> Result<Self> {
        let encoded = encode(data, JSON_THROW_ON_ERROR, 512).map_err(encode_exception)?;

        Ok(Self {
            source: encoded.json.unwrap_or_default().into(),
            json_path: self.json_path,
        })
    }

    fn find_with_json_path(&self, expression: &str) -> Result<Vec<Value>> {
        if trim(self.source.as_bytes()).is_empty() {
            return Ok(Vec::new());
        }

        JsonCrawler::new(self.source.as_bytes())
            .find(expression)
            .map_err(|error| Thrown::new(error.class().name(), error.message(), 0))
    }
}

impl Expect for Json {
    fn expected_value(&self) -> Result<Value> {
        self.decoded()
    }
}

/// Whether `BROWSER_JSON_ENGINE` selects `JSONPath` for the whole suite.
fn json_path_is_configured(globals: &Globals) -> Result<bool> {
    let key = Key::from(ENGINE_ENV_VAR);
    let get = |array: &PhpArray| array.get(&key).filter(|value| !value.is_null()).cloned();
    let Some(Value::String(engine)) = get(&globals.env).or_else(|| get(&globals.server)) else {
        return Ok(false);
    };
    let engine = engine.to_string_lossy();

    // separators are ignored so "jsonpath", "json-path" and "json_path" all land, while a
    // genuine typo still throws rather than running the suite on the other engine
    match engine
        .trim()
        .to_lowercase()
        .replace(['_', '-'], "")
        .as_str()
    {
        "" | "jmespath" => Ok(false),
        "jsonpath" => Ok(true),
        _ => Err(logic(format!(
            "\"{engine}\" is not a valid {ENGINE_ENV_VAR}: expected \"jmespath\" or \"json_path\"."
        ))),
    }
}
