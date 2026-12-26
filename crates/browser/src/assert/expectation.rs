//! Upstream: zenstruck/assert src/Assert/Expectation.php

#![expect(
    clippy::literal_string_with_formatting_args,
    reason = "the messages have placeholders"
)]

use php2rs_compatibility_tools::value::object::is_instance;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

use super::assertions::{self, Assertion, Comparison, Subset};
use super::{AssertionFailed, Type, context, is_true};
use crate::Result;

/// Assertions about one value. Each one gives the value back, for the next.
///
/// PHP's methods take a message as their last arguments. Here the message is
/// set first: [`Expectation::message`].
///
/// Each method gives an error with the failure when the value is not as
/// expected.
#[expect(
    clippy::wrong_self_convention,
    reason = "a chain of assertions, as in PHP"
)]
pub trait Expect: Sized {
    /// The value that the assertions are about.
    ///
    /// # Errors
    ///
    /// The exception, when the value cannot be read.
    fn expected_value(&self) -> Result<Value>;

    /// The message for a failure and the values that it can name, in place of
    /// the message of the assertion.
    fn failure_message(&self) -> Option<(&str, &PhpArray)> {
        None
    }

    /// The value is empty: a count of 0, or a value that is false for PHP.
    fn is_empty(self) -> Result<Self> {
        let assertion = assertions::empty(&self.expected_value()?)?;
        run(self, assertion)
    }

    /// The value is not empty.
    fn is_not_empty(self) -> Result<Self> {
        let assertion = assertions::empty(&self.expected_value()?)?;
        not(self, assertion)
    }

    /// The value is null.
    fn is_null(self) -> Result<Self> {
        let actual = self.expected_value()?;
        let null = actual.is_null();
        simple(
            self,
            null,
            "Expected \"{actual}\" to be null.",
            context([("actual", actual)]),
        )
    }

    /// The value is not null.
    fn is_not_null(self) -> Result<Self> {
        let null = self.expected_value()?.is_null();
        simple(
            self,
            !null,
            "Expected the value to not be null.",
            PhpArray::new(),
        )
    }

    /// The value is an object of the class `expected`.
    fn is_instance_of(self, expected: &str) -> Result<Self> {
        let actual = self.expected_value()?;
        let instance = actual
            .as_object()
            .is_some_and(|object| is_instance(&**object, expected));
        let values = context([("expected", Value::string(expected)), ("actual", actual)]);
        let message = "Expected \"{actual}\" to be an instance of \"{expected}\".";
        simple(self, instance, message, values)
    }

    /// The value is not an object of the class `expected`.
    fn is_not_instance_of(self, expected: &str) -> Result<Self> {
        let actual = self.expected_value()?;
        let instance = actual
            .as_object()
            .is_some_and(|object| is_instance(&**object, expected));
        let values = context([("expected", Value::string(expected)), ("actual", actual)]);
        let message = "Expected \"{actual}\" to not be an instance of \"{expected}\".";
        simple(self, !instance, message, values)
    }

    /// The value has `count` elements.
    fn has_count(self, count: usize) -> Result<Self> {
        let assertion = assertions::has_count(&self.expected_value()?, count)?;
        run(self, assertion)
    }

    /// The value does not have `count` elements.
    fn does_not_have_count(self, count: usize) -> Result<Self> {
        let assertion = assertions::has_count(&self.expected_value()?, count)?;
        not(self, assertion)
    }

    /// The value has the element or the text `needle`.
    fn contains(self, needle: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::contains(&self.expected_value()?, &needle.into(), true)?;
        run(self, assertion)
    }

    /// As [`Self::contains`], with `==`, or without the case of a text.
    fn contains_loosely(self, needle: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::contains(&self.expected_value()?, &needle.into(), false)?;
        run(self, assertion)
    }

    /// The value does not have the element or the text `needle`.
    fn does_not_contain(self, needle: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::contains(&self.expected_value()?, &needle.into(), true)?;
        not(self, assertion)
    }

    /// As [`Self::does_not_contain`], with `==`, or without the case of a text.
    fn does_not_contain_loosely(self, needle: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::contains(&self.expected_value()?, &needle.into(), false)?;
        not(self, assertion)
    }

    /// `==`.
    fn equals(self, expected: impl Into<Value>) -> Result<Self> {
        compare(self, &expected.into(), Comparison::Equal)
    }

    /// `!=`.
    fn is_not_equal_to(self, expected: impl Into<Value>) -> Result<Self> {
        let assertion =
            assertions::comparison(&self.expected_value()?, &expected.into(), Comparison::Equal);
        not(self, assertion)
    }

    /// The value is `true`.
    fn is_true(self) -> Result<Self> {
        let is_true = boolean(&self.expected_value()?, "true")?;
        simple(
            self,
            is_true,
            "Expected (false) to be (true).",
            PhpArray::new(),
        )
    }

    /// The value is `false`.
    fn is_false(self) -> Result<Self> {
        let is_true = boolean(&self.expected_value()?, "false")?;
        simple(
            self,
            !is_true,
            "Expected (true) to be (false).",
            PhpArray::new(),
        )
    }

    /// `== true`.
    fn is_truthy(self) -> Result<Self> {
        let mut assertion =
            assertions::comparison(&self.expected_value()?, &true.into(), Comparison::Equal);
        "Expected \"{actual}\" to be \"truthy\".".clone_into(&mut assertion.failure);
        run(self, assertion)
    }

    /// `== false`.
    fn is_falsy(self) -> Result<Self> {
        let mut assertion =
            assertions::comparison(&self.expected_value()?, &false.into(), Comparison::Equal);
        "Expected \"{actual}\" to be \"falsy\".".clone_into(&mut assertion.failure);
        run(self, assertion)
    }

    /// `===`.
    fn is(self, expected: impl Into<Value>) -> Result<Self> {
        compare(self, &expected.into(), Comparison::Same)
    }

    /// `!==`.
    fn is_not(self, expected: impl Into<Value>) -> Result<Self> {
        let assertion =
            assertions::comparison(&self.expected_value()?, &expected.into(), Comparison::Same);
        not(self, assertion)
    }

    /// `is(Type::...())`.
    fn is_type(self, expected: Type) -> Result<Self> {
        let assertion = assertions::of_type(&self.expected_value()?, expected);
        run(self, assertion)
    }

    /// `isNot(Type::...())`.
    fn is_not_type(self, expected: Type) -> Result<Self> {
        let assertion = assertions::of_type(&self.expected_value()?, expected);
        not(self, assertion)
    }

    /// `>`.
    fn is_greater_than(self, expected: impl Into<Value>) -> Result<Self> {
        compare(self, &expected.into(), Comparison::GreaterThan)
    }

    /// `>=`.
    fn is_greater_than_or_equal_to(self, expected: impl Into<Value>) -> Result<Self> {
        compare(self, &expected.into(), Comparison::GreaterThanOrEqual)
    }

    /// `<`.
    fn is_less_than(self, expected: impl Into<Value>) -> Result<Self> {
        compare(self, &expected.into(), Comparison::LessThan)
    }

    /// `<=`.
    fn is_less_than_or_equal_to(self, expected: impl Into<Value>) -> Result<Self> {
        compare(self, &expected.into(), Comparison::LessThanOrEqual)
    }

    /// `haystack` is an array, or a JSON document.
    fn is_subset_of(self, haystack: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::subset(&self.expected_value()?, &haystack.into(), Subset::Is)?;
        run(self, assertion)
    }

    /// `needle` is an array, or a JSON document.
    fn has_subset(self, needle: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::subset(&needle.into(), &self.expected_value()?, Subset::Has)?;
        run(self, assertion)
    }

    /// The opposite of [`Self::is_subset_of`].
    fn is_not_subset_of(self, haystack: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::subset(&self.expected_value()?, &haystack.into(), Subset::Is)?;
        not(self, assertion)
    }

    /// The opposite of [`Self::has_subset`].
    fn not_has_subset(self, needle: impl Into<Value>) -> Result<Self> {
        let assertion = assertions::subset(&needle.into(), &self.expected_value()?, Subset::Has)?;
        not(self, assertion)
    }
}

/// `Expectation`: a value, with the message for its next assertions.
#[derive(Clone, Debug)]
pub struct Expectation {
    value: Value,
    message: Option<(String, PhpArray)>,
}

impl Expectation {
    pub(super) const fn new(value: Value) -> Self {
        Self {
            value,
            message: None,
        }
    }

    /// `and($value)`: assertions about another value.
    #[must_use]
    #[expect(clippy::unused_self, reason = "the next part of a chain, as in PHP")]
    pub fn and(self, value: impl Into<Value>) -> Self {
        Self::new(value.into())
    }

    /// The message for a failure of the next assertions. It can name the
    /// values of `context` and those of the assertion, such as `{actual}`.
    #[must_use]
    pub fn message(mut self, message: impl Into<String>, context: PhpArray) -> Self {
        self.message = Some((message.into(), context));
        self
    }
}

impl Expect for Expectation {
    fn expected_value(&self) -> Result<Value> {
        Ok(self.value.clone())
    }

    fn failure_message(&self) -> Option<(&str, &PhpArray)> {
        self.message
            .as_ref()
            .map(|(message, context)| (message.as_str(), context))
    }
}

/// The message and the values of a failure, with those of the caller.
fn texts<E: Expect>(subject: &E, message: &str, mut values: PhpArray) -> (String, PhpArray) {
    let Some((own, context)) = subject.failure_message() else {
        return (message.to_owned(), values);
    };
    for (name, value) in context.iter() {
        // The caller's name can have braces.
        let bytes = name.bytes();
        let bare = bytes
            .strip_prefix(b"{")
            .and_then(|bare| bare.strip_suffix(b"}"));
        values.insert(
            bare.map_or_else(|| name.clone(), Key::from_bytes),
            value.clone(),
        );
    }

    (own.to_owned(), values)
}

fn run<E: Expect>(subject: E, assertion: Assertion) -> Result<E> {
    if assertion.passed {
        return Ok(subject);
    }
    let (message, values) = texts(&subject, &assertion.failure, assertion.context);

    Err(AssertionFailed::thrown(&message, &values))
}

fn not<E: Expect>(subject: E, assertion: Assertion) -> Result<E> {
    if !assertion.passed {
        return Ok(subject);
    }
    let (message, values) = texts(&subject, &assertion.not_failure, assertion.context);

    Err(AssertionFailed::thrown(&message, &values))
}

fn simple<E: Expect>(subject: E, passed: bool, message: &str, values: PhpArray) -> Result<E> {
    let (message, values) = texts(&subject, message, values);
    is_true(passed, &message, &values)?;

    Ok(subject)
}

fn compare<E: Expect>(subject: E, expected: &Value, comparison: Comparison) -> Result<E> {
    let assertion = assertions::comparison(&subject.expected_value()?, expected, comparison);
    run(subject, assertion)
}

/// The value for a parameter of the type `bool` of `Assert::$method()`.
fn boolean(value: &Value, method: &str) -> Result<bool> {
    match value {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_) => {
            Ok(value.is_truthy())
        }
        value => Err(Thrown::new(
            "TypeError",
            format!(
                "Zenstruck\\Assert::{method}(): Argument #1 ($expression) must be of type bool, {} \
                 given",
                value.value_name()
            ),
            0,
        )),
    }
}
