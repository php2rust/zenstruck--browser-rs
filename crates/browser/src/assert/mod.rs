//! The assertions of zenstruck/assert that the browser makes and gives.
//!
//! An assertion that fails is a [`Thrown`] of the class [`AssertionFailed::CLASS`].
//! PHP gives it to PHPUnit; a Rust test returns it, or unwraps it.
//!
//! zenstruck/assert source copyright (c) Kevin Bond; distributed under MIT.
//!
//! Upstream: zenstruck/assert src/Assert.php src/Assert/Handler.php src/Assert/Handler/DefaultHandler.php src/Assert/Not.php src/Assert/Assertion/Negatable.php

mod assertion_failed;
mod assertions;
mod expectation;
mod throws;
mod r#type;

pub use assertion_failed::AssertionFailed;
pub(crate) use assertion_failed::translate;
pub use expectation::{Expect, Expectation};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
pub use throws::{ExpectedException, throws};
pub use r#type::Type;

use crate::Result;
use crate::error::thrown_value;

/// The values that a message can name, by their names.
pub fn context<const N: usize>(values: [(&str, Value); N]) -> PhpArray {
    let mut context = PhpArray::new();
    for (name, value) in values {
        context.insert(name, value);
    }

    context
}

/// `Assert::that($value)`: the start of assertions about a value.
pub fn that(value: impl Into<Value>) -> Expectation {
    Expectation::new(value.into())
}

/// `Assert::true($expression, $message, $context)`.
///
/// # Errors
///
/// The failure, when `expression` is false.
pub fn is_true(expression: bool, message: &str, context: &PhpArray) -> Result<()> {
    if expression {
        Ok(())
    } else {
        Err(fail(message, context))
    }
}

/// `Assert::false($expression, $message, $context)`.
///
/// # Errors
///
/// The failure, when `expression` is true.
pub fn is_false(expression: bool, message: &str, context: &PhpArray) -> Result<()> {
    is_true(!expression, message, context)
}

/// `Assert::fail($message, $context)`: the failure, to return.
#[must_use]
pub fn fail(message: &str, context: &PhpArray) -> Thrown {
    AssertionFailed::thrown(message, context)
}

/// `Assert::try($callback, $message, $context)`: what `callback` gives.
///
/// # Errors
///
/// A failure in place of the exception of `callback`, with `message` or the
/// message of the exception.
pub fn attempt<T>(
    callback: impl FnOnce() -> Result<T>,
    message: Option<&str>,
    context: &PhpArray,
) -> Result<T> {
    callback().map_err(|exception| {
        let text = exception.message.to_string_lossy().into_owned();
        let mut all = PhpArray::new();
        all.insert("exception", thrown_value(&exception));
        all.insert("message", Value::string(text.as_str()));
        for (name, value) in context.iter() {
            all.insert(name.clone(), value.clone());
        }
        let mut failure = fail(message.unwrap_or(&text), &all);
        failure.previous = Some(Box::new(exception));
        failure
    })
}
