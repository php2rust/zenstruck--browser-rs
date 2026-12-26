//! Upstream: zenstruck/assert src/Assert/Assertion/ThrowsAssertion.php

use php2rs_compatibility_tools::value::{Thrown, Value};

use super::{context, fail};
use crate::Result;
use crate::error::{is_a, thrown_value};

type OnCatch = Box<dyn FnOnce(&Thrown) -> Result<()> + Send>;

/// The exception that a callback must throw: a class name, or a class name
/// with a function that gets the exception.
///
/// PHP takes the class from the type of the parameter of a callable. A Rust
/// closure gets a [`Thrown`], so its class is given: [`Self::with`].
pub struct ExpectedException {
    class: String,
    on_catch: Option<OnCatch>,
}

impl ExpectedException {
    /// An exception of `class`, which `on_catch` then gets.
    pub fn with(
        class: impl Into<String>,
        on_catch: impl FnOnce(&Thrown) -> Result<()> + Send + 'static,
    ) -> Self {
        Self {
            class: class.into(),
            on_catch: Some(Box::new(on_catch)),
        }
    }
}

impl From<&str> for ExpectedException {
    fn from(class: &str) -> Self {
        Self {
            class: class.to_owned(),
            on_catch: None,
        }
    }
}

/// `Assert::that($during)->throws($expected, $message)`: `during` must throw
/// the expected exception, with `message` in its message.
///
/// # Errors
///
/// The failure, when `during` throws nothing or another exception.
pub fn throws<T>(
    during: impl FnOnce() -> Result<T>,
    expected: impl Into<ExpectedException>,
    message: Option<&str>,
) -> Result<()> {
    let expected = expected.into();
    let class = Value::string(expected.class.as_str());
    let Err(actual) = during() else {
        return Err(fail(
            "No exception thrown. Expected \"{expected_exception}\".",
            &context([("expected_exception", class)]),
        ));
    };
    if !is_a(&actual, &expected.class) {
        let mut failure = fail(
            "Expected \"{expected_exception}\" to be thrown but got \"{actual_exception}\".",
            &context([
                ("expected_exception", class),
                ("actual_exception", thrown_value(&actual)),
            ]),
        );
        failure.previous = Some(Box::new(actual));
        return Err(failure);
    }
    let text = actual.message.to_string_lossy();
    if let Some(message) = message.filter(|message| !text.contains(message)) {
        return Err(fail(
            "Expected \"{actual_exception}\" message \"{actual_message}\" to contain \
             \"{expected_message}\".",
            &context([
                ("actual_exception", class),
                ("actual_message", Value::string(&*text)),
                ("expected_message", Value::string(message)),
            ]),
        ));
    }

    expected
        .on_catch
        .map_or(Ok(()), |on_catch| on_catch(&actual))
}
