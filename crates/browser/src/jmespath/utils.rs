//! Upstream: mtdowling/jmespath.php src/Utils.php

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::object::Closure;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

use super::runtime;

pub fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Int(_) | Value::Float(_) => true,
        Value::String(text) => !text.is_empty(),
        _ => value.is_truthy(),
    }
}

/// The `JMESPath` type of a value.
pub fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Bool(_) => "boolean",
        Value::String(_) => "string",
        Value::Null => "null",
        Value::Int(_) | Value::Float(_) => "number",
        Value::Array(_) if is_array(value).is_some() => "array",
        Value::Object(object) if object.class() == Closure::CLASS => "expression",
        _ => "object",
    }
}

fn starts_at_zero(array: &PhpArray) -> bool {
    array.first().is_some_and(|(key, _)| *key == Key::Int(0))
}

/// The array when it is empty or its first key is not 0.
pub fn is_object(value: &Value) -> Option<&PhpArray> {
    value
        .as_array()
        .filter(|array| array.is_empty() || !starts_at_zero(array))
}

/// The array when it is empty or its first key is 0.
pub fn is_array(value: &Value) -> Option<&PhpArray> {
    value
        .as_array()
        .filter(|array| array.is_empty() || starts_at_zero(array))
}

pub fn is_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => {
            (a.is_empty() && b.is_empty())
                || (starts_at_zero(a) == starts_at_zero(b)
                    && a.len() == b.len()
                    && a.iter()
                        .all(|(key, value)| b.get(key).is_some_and(|other| is_equal(value, other))))
        }
        (Value::Int(_) | Value::Float(_), Value::Int(_) | Value::Float(_)) => loose_equals(a, b),
        _ => type_of(a) == type_of(b) && a.identical(b),
    }
}

const fn adjust_endpoint(length: i64, endpoint: i64, step: i64) -> i64 {
    if endpoint < 0 {
        let endpoint = endpoint + length;
        if endpoint >= 0 {
            endpoint
        } else if step < 0 {
            -1
        } else {
            0
        }
    } else if endpoint >= length {
        if step < 0 { length - 1 } else { length }
    } else {
        endpoint
    }
}

/// The part of a string or of an array; `null` for another value.
#[expect(clippy::similar_names, reason = "the names of the parts of a slice")]
pub fn slice(
    value: &Value,
    start: Option<i64>,
    stop: Option<i64>,
    step: Option<i64>,
) -> Result<Value, Thrown> {
    let (subject, text) = match value {
        Value::String(text) => {
            let characters = text.to_string_lossy();
            (
                PhpArray::list(characters.chars().map(|c| Value::string(c.to_string()))),
                true,
            )
        }
        _ => match is_array(value) {
            Some(array) => (array.clone(), false),
            None => return Ok(Value::Null),
        },
    };
    let subject: PhpArray = subject;
    let length = i64::try_from(subject.len()).unwrap_or(i64::MAX);
    let step = step.unwrap_or(1);
    if step == 0 {
        return Err(runtime("step cannot be 0"));
    }
    let start = start.map_or(if step < 0 { length - 1 } else { 0 }, |start| {
        adjust_endpoint(length, start, step)
    });
    let stop = stop.map_or(if step < 0 { -1 } else { length }, |stop| {
        adjust_endpoint(length, stop, step)
    });
    let mut result = Vec::new();
    let mut index = Some(start);
    while let Some(at) = index.filter(|at| if step > 0 { *at < stop } else { *at > stop }) {
        result.push(subject.get(&Key::Int(at)).cloned().unwrap_or_default());
        index = at.checked_add(step);
    }
    if text {
        let bytes: Vec<_> = result
            .iter()
            .filter_map(Value::as_string)
            .flat_map(|text| text.as_bytes().to_vec())
            .collect();
        return Ok(Value::string(bytes));
    }

    Ok(Value::Array(PhpArray::list(result)))
}
