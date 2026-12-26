//! Upstream: zenstruck/assert src/Assert/Type.php

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::object::is_instance;
use php2rs_compatibility_tools::value::{PhpArray, Value};

/// A type that a value can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// A boolean.
    Bool,
    /// A string.
    String,
    /// An integer.
    Int,
    /// A float.
    Float,
    /// A number, or a string that is one.
    Numeric,
    /// An object.
    Object,
    /// A resource.
    Resource,
    /// An array or an object that `foreach` can read.
    Iterable,
    /// An array or an object that `count()` can read.
    Countable,
    /// An array.
    Array,
    /// An array with the keys 0, 1, 2 and so on.
    ArrayList,
    /// An array with other keys.
    ArrayAssoc,
    /// An array without elements.
    ArrayEmpty,
    /// A string that is a JSON document.
    Json,
}

impl Type {
    /// The name of the type.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::String => "string",
            Self::Int => "int",
            Self::Float => "float",
            Self::Numeric => "numeric",
            Self::Object => "object",
            Self::Resource => "resource",
            Self::Iterable => "iterable",
            Self::Countable => "countable",
            Self::Array => "array",
            Self::ArrayList => "array:list",
            Self::ArrayAssoc => "array:assoc",
            Self::ArrayEmpty => "array:empty",
            Self::Json => "string:json",
        }
    }

    /// Whether `value` has the type.
    pub fn matches(self, value: &Value) -> bool {
        let array = value.as_array();
        let instance = |class: &str| {
            value
                .as_object()
                .is_some_and(|object| is_instance(&**object, class))
        };
        match self {
            Self::Bool => matches!(value, Value::Bool(_)),
            Self::String => matches!(value, Value::String(_)),
            Self::Int => matches!(value, Value::Int(_)),
            Self::Float => matches!(value, Value::Float(_)),
            Self::Numeric => match value {
                Value::Int(_) | Value::Float(_) => true,
                Value::String(text) => is_numeric(text.as_bytes()),
                _ => false,
            },
            Self::Object => matches!(value, Value::Object(_)),
            Self::Resource => matches!(value, Value::Resource(_)),
            Self::Iterable => array.is_some() || instance("Traversable"),
            Self::Countable => array.is_some() || instance("Countable"),
            Self::Array => array.is_some(),
            Self::ArrayList => array.is_some_and(|array| !array.is_empty() && array.is_list()),
            Self::ArrayAssoc => array.is_some_and(|array| !array.is_empty() && !array.is_list()),
            Self::ArrayEmpty => array.is_some_and(PhpArray::is_empty),
            Self::Json => value
                .as_string()
                .is_some_and(|text| decode_assoc(text.as_bytes(), 512, false).is_ok()),
        }
    }
}
