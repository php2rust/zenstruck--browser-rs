//! Upstream: zenstruck/browser src/Browser/Assertion/SameUrlAssertion.php

#![expect(
    clippy::literal_string_with_formatting_args,
    reason = "the messages have placeholders"
)]

use php2rs_compatibility_tools::value::url::{parse_url, urldecode};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};

use crate::Result;
use crate::assert::{context, fail};

/// Compares the current URL with another, or some parts of the two.
#[derive(Clone, Copy, Debug)]
pub struct SameUrlAssertion<'a> {
    current: &'a str,
    expected: &'a str,
    parts_to_match: &'a [&'a str],
}

impl<'a> SameUrlAssertion<'a> {
    pub const fn new(current: &'a str, expected: &'a str, parts_to_match: &'a [&'a str]) -> Self {
        Self {
            current,
            expected,
            parts_to_match,
        }
    }

    /// `Assert::run($assertion)`.
    pub fn run(self) -> Result<()> {
        let current = self.parse_url(self.current);
        let expected = self.parse_url(self.expected);
        if current == expected {
            return Ok(());
        }
        let mut context = self.context();
        context.insert("compare_actual", current);
        context.insert("compare_expected", expected);

        Err(fail(
            "Expected current URL ({current}) to be \"{expected}\" (comparing parts: \"{parts}\").",
            &context,
        ))
    }

    /// `Assert::not($assertion)`.
    pub fn not(self) -> Result<()> {
        if self.run().is_err() {
            return Ok(());
        }

        Err(self.not_failure())
    }

    fn not_failure(self) -> Thrown {
        fail(
            "Expected current URL ({current}) to not be \"{expected}\" (comparing parts: \
             \"{parts}\").",
            &self.context(),
        )
    }

    fn context(self) -> PhpArray {
        context([
            ("current", Value::string(self.current)),
            ("expected", Value::string(self.expected)),
            ("parts", Value::string(self.parts_to_match.join(", "))),
        ])
    }

    fn parse_url(self, url: &str) -> Value {
        let Some(url) = parse_url(&urldecode(url.as_bytes())) else {
            return Value::Bool(false);
        };
        let mut parts = PhpArray::new();
        let mut add = |name: &str, value: Option<Value>| {
            if let Some(value) = value
                && (self.parts_to_match.is_empty() || self.parts_to_match.contains(&name))
            {
                parts.insert(name, value);
            }
        };
        let string = |value: Option<Vec<u8>>| value.map(|value| Value::String(value.into()));
        add("scheme", string(url.scheme));
        add("host", string(url.host));
        add("port", url.port.map(Value::Int));
        add("user", string(url.user));
        add("pass", string(url.pass));
        add("path", string(url.path));
        add("query", string(url.query));
        add("fragment", string(url.fragment));

        parts.into()
    }
}
