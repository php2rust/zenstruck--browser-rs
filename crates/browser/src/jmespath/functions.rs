//! The functions that an expression can call.
//!
//! Upstream: mtdowling/jmespath.php src/FnDispatcher.php

use std::cmp::Ordering;
use std::slice;

use php2rs_compatibility_tools::value::numeric::{string_to_float, string_to_int};
use php2rs_compatibility_tools::value::object::Closure;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, ops};

use super::parser::json;
use super::runtime;
use super::utils::{is_array, is_equal, is_object, type_of};

const ANY: &[&str] = &["any"];
const ARRAY: &[&str] = &["array"];
const EXPRESSION: &[&str] = &["expression"];
const NUMBER: &[&str] = &["number"];
const NUMBER_STRING: &[&str] = &["number", "string"];
const STRING: &[&str] = &["string"];
const STRING_NUMBER: &[&str] = &["string", "number"];

/// Calls the function `name`; PHP's method names ignore the case.
pub fn call(name: &[u8], args: &[Value]) -> Result<Value, Thrown> {
    let lower = String::from_utf8_lossy(name).to_ascii_lowercase();
    match lower.as_str() {
        "abs" => abs(args),
        "avg" => avg(args),
        "ceil" => round("ceil", args, f64::ceil),
        "contains" => contains(args),
        "ends_with" => affix("ends_with", args, <[u8]>::ends_with),
        "floor" => round("floor", args, f64::floor),
        "not_null" => not_null(args),
        "join" => join(args),
        "keys" => {
            let array = array_argument("keys", args, &["object"])?;
            Ok(list(array.keys().map(Key::to_value)))
        }
        "length" => length(args),
        "max" => extreme("max", args, Ordering::is_ge),
        "max_by" => extreme_by("max_by", args, Ordering::is_ge),
        "min" => extreme("min", args, Ordering::is_le),
        "min_by" => extreme_by("min_by", args, Ordering::is_le),
        "reverse" => reverse(args),
        "sum" => {
            let array = array_argument("sum", args, ARRAY)?;
            Ok(sum("sum:0", &array)?.unwrap_or(Value::Int(0)))
        }
        "sort" => {
            let array = array_argument("sort", args, ARRAY)?;
            sort(
                "sort:0",
                array
                    .values()
                    .map(|value| (value.clone(), value.clone()))
                    .collect(),
            )
        }
        "sort_by" => {
            validate("sort_by", args, &[ARRAY, EXPRESSION])?;
            let items: Result<Vec<_>, Thrown> = array_of(args)
                .values()
                .map(|value| Ok((apply(&args[1], value)?, value.clone())))
                .collect();
            sort("sort_by:0", items?)
        }
        "starts_with" => affix("starts_with", args, <[u8]>::starts_with),
        "type" => {
            validate_arity("type", args.len(), 1)?;
            Ok(Value::string(type_of(&args[0])))
        }
        "to_string" => {
            validate_arity("to_string", args.len(), 1)?;
            Ok(match &args[0] {
                Value::String(_) => args[0].clone(),
                value => Value::string(json(value)),
            })
        }
        "to_number" => {
            validate_arity("to_number", args.len(), 1)?;
            Ok(match &args[0] {
                Value::Int(_) | Value::Float(_) => args[0].clone(),
                Value::String(text) => json_number(text.as_bytes()),
                _ => Value::Null,
            })
        }
        "values" => {
            let array = array_argument("values", args, &["array", "object"])?;
            Ok(list(array.values().cloned()))
        }
        "merge" => merge(args),
        "to_array" => {
            validate("to_array", args, &[ANY])?;
            Ok(if is_array(&args[0]).is_some() {
                args[0].clone()
            } else {
                list([args[0].clone()])
            })
        }
        "map" => {
            validate("map", args, &[EXPRESSION, ARRAY])?;
            let items: Result<Vec<_>, _> = args[1]
                .as_array()
                .into_iter()
                .flat_map(PhpArray::values)
                .map(|value| apply(&args[0], value))
                .collect();
            Ok(list(items?))
        }
        _ => {
            let name = String::from_utf8_lossy(name).replace("fn_", "");
            Err(runtime(format!("Call to undefined function {name}")))
        }
    }
}

fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(PhpArray::list(values))
}

/// The first argument, which [`validate`] found to be an array.
fn array_of(args: &[Value]) -> PhpArray {
    args.first()
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn array_argument(name: &str, args: &[Value], types: &[&str]) -> Result<PhpArray, Thrown> {
    validate(name, args, &[types])?;

    Ok(array_of(args))
}

/// `$expression($value)`.
fn apply(expression: &Value, value: &Value) -> Result<Value, Thrown> {
    let object = expression.as_object();
    let closure = object.and_then(|object| object.downcast_ref::<Closure>());

    closure.map_or(Ok(Value::Null), |closure| {
        closure.call(slice::from_ref(value))
    })
}

fn abs(args: &[Value]) -> Result<Value, Thrown> {
    validate("abs", args, &[NUMBER])?;

    Ok(match args[0] {
        #[expect(
            clippy::cast_precision_loss,
            reason = "PHP's abs(PHP_INT_MIN) is a float"
        )]
        Value::Int(number) => number
            .checked_abs()
            .map_or_else(|| Value::Float(-(number as f64)), Value::Int),
        Value::Float(number) => Value::Float(number.abs()),
        _ => Value::Null,
    })
}

fn round(name: &str, args: &[Value], round: fn(f64) -> f64) -> Result<Value, Thrown> {
    validate(name, args, &[NUMBER])?;

    Ok(Value::Float(round(ops::to_float(&args[0]))))
}

fn avg(args: &[Value]) -> Result<Value, Thrown> {
    let array = array_argument("avg", args, ARRAY)?;
    let count = i64::try_from(array.len()).unwrap_or(i64::MAX);

    sum("avg:0", &array)?.map_or(Ok(Value::Null), |sum| ops::div(&sum, &Value::Int(count)))
}

fn sum(from: &str, array: &PhpArray) -> Result<Option<Value>, Thrown> {
    reduce(from, array, NUMBER, |a, b| ops::add(&a, b))
}

fn contains(args: &[Value]) -> Result<Value, Thrown> {
    validate("contains", args, &[&["string", "array"], ANY])?;

    Ok(Value::Bool(match (&args[0], &args[1]) {
        (Value::Array(array), needle) => array.values().any(|value| is_equal(value, needle)),
        (Value::String(text), Value::String(needle)) => {
            let needle = needle.as_bytes();
            needle.is_empty()
                || text
                    .as_bytes()
                    .windows(needle.len())
                    .any(|window| window == needle)
        }
        _ => false,
    }))
}

fn affix(name: &str, args: &[Value], matches: fn(&[u8], &[u8]) -> bool) -> Result<Value, Thrown> {
    validate(name, args, &[STRING, STRING])?;
    let bytes = |index: usize| args[index].as_string().map(|text| text.as_bytes().to_vec());

    Ok(Value::Bool(
        bytes(0)
            .zip(bytes(1))
            .is_some_and(|(text, affix)| matches(&text, &affix)),
    ))
}

fn not_null(args: &[Value]) -> Result<Value, Thrown> {
    if args.is_empty() {
        return Err(runtime(
            "not_null() expects 1 or more arguments, 0 were provided",
        ));
    }

    Ok(args
        .iter()
        .find(|value| !value.is_null())
        .cloned()
        .unwrap_or_default())
}

fn join(args: &[Value]) -> Result<Value, Thrown> {
    validate("join", args, &[STRING, ARRAY])?;
    let array = args[1].as_array().cloned().unwrap_or_default();
    let joined = reduce("join:0", &array, STRING, |a, b| {
        ops::concat(&ops::concat(&a, &args[0])?, b)
    })?;

    Ok(joined.unwrap_or_else(|| Value::string("")))
}

fn length(args: &[Value]) -> Result<Value, Thrown> {
    validate_arity("length", args.len(), 1)?;
    validate_type("length:0", &args[0], &["string", "array", "object"])?;
    let length = match &args[0] {
        Value::String(text) => text.to_string_lossy().chars().count(),
        value => value.as_array().map_or(0, PhpArray::len),
    };

    Ok(Value::Int(i64::try_from(length).unwrap_or(i64::MAX)))
}

fn extreme(name: &str, args: &[Value], keep: fn(Ordering) -> bool) -> Result<Value, Thrown> {
    let array = array_argument(name, args, ARRAY)?;
    let result = reduce(&format!("{name}:0"), &array, NUMBER_STRING, |a, b| {
        Ok(if keep(compare_values(&a, b)) {
            a
        } else {
            b.clone()
        })
    })?;

    Ok(result.unwrap_or_default())
}

fn extreme_by(name: &str, args: &[Value], keep: fn(Ordering) -> bool) -> Result<Value, Thrown> {
    validate(name, args, &[ARRAY, EXPRESSION])?;
    let from = format!("The expression return value of argument 1 of {name}");
    let key = |item: &Value| {
        let value = apply(&args[1], item)?;
        validate_type(&from, &value, NUMBER_STRING)?;
        Ok::<_, Thrown>(value)
    };
    let array = array_of(args);
    let mut carry: Option<(Value, Value)> = None;
    for item in array.values() {
        let previous = carry.as_ref().map_or(item, |(_, item)| item);
        validate_seq(&format!("{name}:1"), ANY, previous, item)?;
        let item_key = key(item)?;
        if let Some((carry_key, _)) = &carry {
            validate_seq(&format!("{name}:0"), NUMBER_STRING, carry_key, &item_key)?;
            if keep(compare_values(carry_key, &item_key)) {
                continue;
            }
        }
        carry = Some((item_key, item.clone()));
    }

    Ok(carry.map_or(Value::Null, |(_, item)| item))
}

fn reverse(args: &[Value]) -> Result<Value, Thrown> {
    validate("reverse", args, &[&["array", "string"]])?;

    Ok(match &args[0] {
        Value::String(text) => {
            Value::string(text.to_string_lossy().chars().rev().collect::<String>())
        }
        value => {
            // `array_reverse()` keeps the string keys.
            let array = value.as_array().cloned().unwrap_or_default();
            let mut reversed = PhpArray::new();
            let mut index = 0;
            for (key, value) in array.iter().collect::<Vec<_>>().into_iter().rev() {
                if let Key::Str(_) = key {
                    reversed.insert(key.clone(), value.clone());
                } else {
                    reversed.insert(Key::Int(index), value.clone());
                    index += 1;
                }
            }
            Value::Array(reversed)
        }
    })
}

/// Sorts the items by their keys; the sort is stable.
fn sort(from: &str, mut items: Vec<(Value, Value)>) -> Result<Value, Thrown> {
    if let [(key, _)] = items.as_slice() {
        validate_seq(from, STRING_NUMBER, key, key)?;
    }
    for pair in items.windows(2) {
        validate_seq(from, STRING_NUMBER, &pair[0].0, &pair[1].0)?;
    }
    items.sort_by(|(a, _), (b, _)| compare_values(a, b));

    Ok(list(items.into_iter().map(|(_, item)| item)))
}

/// The number that a JSON number literal is; `null` for another text.
fn json_number(text: &[u8]) -> Value {
    let digits = |text: &[u8]| text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let unsigned = text.strip_prefix(b"-").unwrap_or(text);
    let integer = digits(unsigned);
    if integer == 0 || (integer > 1 && unsigned[0] == b'0') {
        return Value::Null;
    }
    let mut rest = &unsigned[integer..];
    if rest.is_empty() {
        let number = string_to_int(text);
        if number.to_string().as_bytes() == text || text == b"-0" {
            return Value::Int(number);
        }
    }
    if let Some(fraction) = rest.strip_prefix(b".") {
        let length = digits(fraction);
        if length == 0 {
            return Value::Null;
        }
        rest = &fraction[length..];
    }
    if let [b'e' | b'E', exponent @ ..] = rest {
        let exponent = exponent
            .strip_prefix(b"+")
            .or_else(|| exponent.strip_prefix(b"-"))
            .unwrap_or(exponent);
        let length = digits(exponent);
        if length == 0 {
            return Value::Null;
        }
        rest = &exponent[length..];
    }
    let number = string_to_float(text);
    if rest.is_empty() && number.is_finite() {
        Value::Float(number)
    } else {
        Value::Null
    }
}

fn merge(args: &[Value]) -> Result<Value, Thrown> {
    if args.is_empty() {
        return Err(runtime(
            "merge() expects 1 or more arguments, 0 were provided",
        ));
    }
    for (index, arg) in args.iter().enumerate() {
        validate_type(&format!("merge:{index}"), arg, &["array", "object"])?;
    }
    let mut merged = PhpArray::new();
    for (key, value) in args
        .iter()
        .filter_map(Value::as_array)
        .flat_map(PhpArray::iter)
    {
        merged.insert(key.clone(), value.clone());
    }

    Ok(Value::Array(merged))
}

fn type_error(from: &str, message: &str) -> Thrown {
    match from.split_once(':') {
        Some((name, position)) => runtime(format!("Argument {position} of {name} {message}")),
        None => runtime(format!("Type error: {from} {message}")),
    }
}

fn validate_arity(from: &str, given: usize, expected: usize) -> Result<(), Thrown> {
    if given == expected {
        return Ok(());
    }

    Err(runtime(format!(
        "{from}() expects {expected} arguments, {given} were provided"
    )))
}

fn validate(from: &str, args: &[Value], types: &[&[&str]]) -> Result<(), Thrown> {
    validate_arity(from, args.len(), types.len())?;
    for (index, (value, types)) in args.iter().zip(types).enumerate() {
        validate_type(&format!("{from}:{index}"), value, types)?;
    }

    Ok(())
}

fn validate_type(from: &str, value: &Value, types: &[&str]) -> Result<(), Thrown> {
    if types == ANY
        || types.contains(&type_of(value))
        || (types.contains(&"object") && is_object(value).is_some())
    {
        return Ok(());
    }

    Err(type_error(
        from,
        &format!(
            "must be one of the following types: {}. {} found",
            types.join(", "),
            type_of(value)
        ),
    ))
}

fn validate_seq(from: &str, types: &[&str], a: &Value, b: &Value) -> Result<(), Thrown> {
    let (a, b) = (type_of(a), type_of(b));
    if a != b {
        return Err(type_error(
            from,
            &format!("encountered a type mismatch in sequence: {a}, {b}"),
        ));
    }
    if types == ANY || types.contains(&a) {
        return Ok(());
    }

    Err(type_error(
        from,
        &format!(
            "encountered a type error in sequence. The argument must be an array of {} types. \
             Found {a}, {b}.",
            types.join("|")
        ),
    ))
}

fn compare_values(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::String(a), Value::String(b)) => a.as_bytes().cmp(b.as_bytes()),
        _ => ops::compare(a, b),
    }
}

/// `array_reduce()` of values that all have one of `types`; none for no value.
fn reduce(
    from: &str,
    values: &PhpArray,
    types: &[&str],
    mut reduce: impl FnMut(Value, &Value) -> Result<Value, Thrown>,
) -> Result<Option<Value>, Thrown> {
    let mut carry = None;
    for item in values.values() {
        validate_seq(from, types, carry.as_ref().unwrap_or(item), item)?;
        carry = Some(match carry {
            Some(value) => reduce(value, item)?,
            None => item.clone(),
        });
    }

    Ok(carry)
}
