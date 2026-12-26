//! The assertions about a value.
//!
//! Upstream: zenstruck/assert src/Assert/Assertion/EvaluableAssertion.php src/Assert/Assertion/ArraySubsetAssertion.php src/Assert/Assertion/ComparisonAssertion.php src/Assert/Assertion/ContainsAssertion.php src/Assert/Assertion/CountAssertion.php src/Assert/Assertion/EmptyAssertion.php src/Assert/Assertion/TypeAssertion.php

#![expect(
    clippy::literal_string_with_formatting_args,
    reason = "the messages have placeholders"
)]

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::iteration::{Keys, foreach};
use php2rs_compatibility_tools::value::json::{JSON_PRETTY_PRINT, decode_assoc, encode};
use php2rs_compatibility_tools::value::object::is_instance;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, ops};
use symfony_var_exporter::VarExporter;

use super::{Type, context};
use crate::Result;
use crate::error::invalid_argument;

/// An assertion that was evaluated, with its texts for both failures.
pub struct Assertion {
    pub passed: bool,
    pub failure: String,
    pub not_failure: String,
    pub context: PhpArray,
}

/// How two values are compared.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Same,
    Equal,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
}

pub fn comparison(actual: &Value, expected: &Value, comparison: Comparison) -> Assertion {
    let (passed, name) = match comparison {
        Comparison::Same => (expected.identical(actual), "the same as"),
        Comparison::Equal => (loose_equals(expected, actual), "equal to"),
        Comparison::GreaterThan => (ops::less(expected, actual), "greater than"),
        Comparison::GreaterThanOrEqual => (
            ops::compare(expected, actual).is_le(),
            "greater than or equal to",
        ),
        Comparison::LessThan => (ops::less(actual, expected), "less than"),
        Comparison::LessThanOrEqual => (
            ops::compare(actual, expected).is_le(),
            "less than or equal to",
        ),
    };
    let failure = if comparison == Comparison::Same
        && actual.is_scalar()
        && expected.is_scalar()
        && actual.gettype() != expected.gettype()
    {
        // show the type difference
        format!(
            "Expected \"({}) {{actual}}\" to be {name} \"({}) {{expected}}\".",
            actual.debug_type(),
            expected.debug_type(),
        )
    } else {
        format!("Expected \"{{actual}}\" to be {name} \"{{expected}}\".")
    };
    let mut values = context([("actual", actual.clone()), ("expected", expected.clone())]);
    let objects = matches!(actual, Value::Object(_)) || matches!(expected, Value::Object(_));
    if comparison == Comparison::Equal || (comparison == Comparison::Same && !objects) {
        values.insert("compare_expected", expected.clone());
        values.insert("compare_actual", actual.clone());
    }

    Assertion {
        passed,
        failure,
        not_failure: format!("Expected \"{{actual}}\" to not be {name} \"{{expected}}\"."),
        context: values,
    }
}

pub fn of_type(value: &Value, expected: Type) -> Assertion {
    Assertion {
        passed: expected.matches(value),
        failure: "Expected \"{value}\" to be of type {expected} but is {actual}.".to_owned(),
        not_failure: "Expected \"{value}\" to NOT be of type {expected}.".to_owned(),
        context: context([
            ("value", value.clone()),
            ("expected", Value::string(expected.name())),
            ("actual", Value::string(value.debug_type())),
        ]),
    }
}

/// The number of elements of an array, or of an object that can be counted
/// or iterated.
fn count(value: &Value) -> Result<Option<usize>> {
    match value {
        Value::Array(array) => Ok(Some(array.len())),
        Value::Object(object) if is_instance(&**object, "Countable") => {
            let count = object.call_method("count", &[]).transpose()?;
            Ok(count.map(|count| usize::try_from(ops::to_int(&count)).unwrap_or_default()))
        }
        Value::Object(object) if is_instance(&**object, "Traversable") => {
            Ok(Some(iterator_to_array(value, false)?.len()))
        }
        _ => Ok(None),
    }
}

/// `iterator_to_array($value, $keys)`.
fn iterator_to_array(value: &Value, keys: bool) -> Result<PhpArray> {
    let object = value.as_object().map(|object| &**object);
    let pairs = object.and_then(|object| foreach(object, Keys::With)).ok_or_else(|| {
        Thrown::new(
            "TypeError",
            format!(
                "iterator_to_array(): Argument #1 ($iterator) must be of type Traversable|array, \
                 {} given",
                value.value_name()
            ),
            0,
        )
    })?;
    let mut array = PhpArray::new();
    for pair in pairs? {
        let (key, value) = pair?;
        match Key::from_value(&key).filter(|_| keys) {
            Some(key) => array.insert(key, value),
            None => drop(array.push(value)),
        }
    }

    Ok(array)
}

fn int(count: usize) -> Value {
    Value::Int(i64::try_from(count).unwrap_or(i64::MAX))
}

pub fn empty(actual: &Value) -> Result<Assertion> {
    let count = count(actual)?;

    Ok(Assertion {
        passed: count.map_or_else(|| !actual.is_truthy(), |count| count == 0),
        failure: if count.is_some() {
            "Expected \"{actual}\" to be empty but its count is {count}."
        } else {
            "Expected \"{actual}\" to be empty."
        }
        .to_owned(),
        not_failure: "Expected \"{actual}\" to not be empty.".to_owned(),
        context: context([
            ("actual", actual.clone()),
            ("count", count.map_or(Value::Null, int)),
        ]),
    })
}

pub fn has_count(haystack: &Value, expected: usize) -> Result<Assertion> {
    let actual = count(haystack)?.ok_or_else(|| {
        invalid_argument(format!(
            "$haystack must be countable or iterable, \"{}\" given.",
            haystack.debug_type()
        ))
    })?;

    Ok(Assertion {
        passed: expected == actual,
        failure: "Expected the count of {haystack} to be {expected} but got {actual}.".to_owned(),
        not_failure: "Expected the count of {haystack} to not be {expected}.".to_owned(),
        context: context([
            ("expected", int(expected)),
            ("actual", int(actual)),
            ("haystack", haystack.clone()),
        ]),
    })
}

/// `strict`: compare the elements with `===`, or the texts with their case.
pub fn contains(haystack: &Value, needle: &Value, strict: bool) -> Result<Assertion> {
    let elements = match haystack {
        Value::Array(array) => Some(array.clone()),
        Value::Object(object) if is_instance(&**object, "Traversable") => {
            Some(iterator_to_array(haystack, true)?)
        }
        Value::Null => None,
        value if value.is_scalar() => None,
        value => {
            return Err(invalid_argument(format!(
                "$haystack must be iterable or scalar, \"{}\" given.",
                value.debug_type()
            )));
        }
    };
    if elements.is_none() && !needle.is_scalar() {
        return Err(invalid_argument(format!(
            "When $haystack is scalar, $needle must also be scalar, \"{}\" given.",
            needle.debug_type()
        )));
    }
    let is_in_text = || {
        let text = |value: &Value| {
            let text = value.to_php_string().unwrap_or_default();
            let text = text.to_string_lossy();
            if strict {
                text.into_owned()
            } else {
                text.to_lowercase()
            }
        };
        text(haystack).contains(&text(needle))
    };
    let passed = elements.map_or_else(is_in_text, |array| {
        array.values().any(|value| {
            if strict {
                value.identical(needle)
            } else {
                loose_equals(value, needle)
            }
        })
    });
    let haystack = if haystack.is_null() {
        Value::string("")
    } else {
        haystack.clone()
    };

    Ok(Assertion {
        passed,
        failure: "Expected \"{haystack}\" to contain \"{needle}\".".to_owned(),
        not_failure: "Expected \"{haystack}\" to not contain \"{needle}\".".to_owned(),
        context: context([("needle", needle.clone()), ("haystack", haystack)]),
    })
}

/// Which of the two arrays the assertion is about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Subset {
    Is,
    Has,
}

pub fn subset(needle: &Value, haystack: &Value, mode: Subset) -> Result<Assertion> {
    let json = matches!(needle, Value::String(_));
    let needle = subset_array(needle, "needle")?;
    let haystack = subset_array(haystack, "haystack")?;
    let (expected, actual, message, not_failure, name) = match mode {
        Subset::Is => (
            &needle,
            &haystack,
            "Expected needle to be a subset of haystack.",
            "Expected needle not to be a subset of haystack.",
            "IS_SUBSET",
        ),
        Subset::Has => (
            &haystack,
            &needle,
            "Expected haystack to have needle as subset.",
            "Expected haystack not to have needle as subset.",
            "HAS_SUBSET",
        ),
    };
    let export = |array: &PhpArray| {
        let value = Value::Array(array.clone());
        if json {
            encode(&value, JSON_PRETTY_PRINT, 512)
                .ok()
                .and_then(|encoded| encoded.json)
                .unwrap_or_default()
        } else {
            VarExporter::export(&value).unwrap_or_default()
        }
    };

    Ok(Assertion {
        passed: is_subset(&needle, &haystack),
        failure: format!(
            "{message}\nExpected:\n{}\n\nActual:\n{}",
            export(expected),
            export(actual)
        ),
        not_failure: not_failure.to_owned(),
        context: context([
            ("needle", Value::Array(needle)),
            ("haystack", Value::Array(haystack)),
            ("mode", Value::string(name)),
        ]),
    })
}

fn is_subset(needle: &PhpArray, haystack: &PhpArray) -> bool {
    // empty needle is always a subset of any haystack
    if needle.is_empty() {
        return true;
    }
    // empty haystack cannot have any subset except empty array
    if haystack.is_empty() {
        return false;
    }
    if needle.is_list() {
        return haystack.is_list()
            && needle.values().all(|value| match value {
                Value::Array(value) => haystack
                    .values()
                    .filter_map(Value::as_array)
                    .any(|candidate| is_subset(value, candidate)),
                value => haystack
                    .values()
                    .any(|candidate| candidate.identical(value)),
            });
    }

    needle
        .iter()
        .all(|(key, value)| match (value, haystack.get(key)) {
            (Value::Array(value), Some(Value::Array(candidate))) => is_subset(value, candidate),
            (value, Some(candidate)) => value.identical(candidate),
            (_, None) => false,
        })
}

fn subset_array(value: &Value, role: &str) -> Result<PhpArray> {
    match value {
        Value::String(text) => match decode_assoc(text.as_bytes(), 512, false) {
            Ok(Value::Array(array)) => Ok(array),
            _ => Err(invalid_argument(format!(
                "Given string as {role} is not a valid json list/object."
            ))),
        },
        Value::Array(array) => Ok(array.clone()),
        value => iterator_to_array(value, true),
    }
}
