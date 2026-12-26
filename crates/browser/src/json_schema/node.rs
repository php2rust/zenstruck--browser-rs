//! A decoded JSON value: what the constraints read.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::object::{StdClass, to_array};
use php2rs_compatibility_tools::value::{PhpArray, Value, ops};

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<Self>),
    Object(Vec<(String, Self)>),
    /// The `UndefinedConstraint` that PHP uses for a value that is not there.
    Undefined,
}

impl Node {
    pub fn from_value(value: &Value) -> Self {
        match value {
            Value::Null | Value::Resource(_) => Self::Null,
            Value::Bool(value) => Self::Bool(*value),
            Value::Int(value) => Self::Int(*value),
            Value::Float(value) => Self::Float(*value),
            Value::String(text) => Self::Text(text.to_string_lossy().into_owned()),
            Value::Array(array) => Self::List(array.values().map(Self::from_value).collect()),
            Value::Object(_) => Self::Object(
                to_array(value)
                    .iter()
                    .map(|(key, value)| {
                        (
                            String::from_utf8_lossy(&key.bytes()).into_owned(),
                            Self::from_value(value),
                        )
                    })
                    .collect(),
            ),
        }
    }

    pub fn to_value(&self) -> Value {
        match self {
            Self::Null | Self::Undefined => Value::Null,
            Self::Bool(value) => Value::Bool(*value),
            Self::Int(value) => Value::Int(*value),
            Self::Float(value) => Value::Float(*value),
            Self::Text(text) => Value::string(text.as_str()),
            Self::List(items) => Value::Array(PhpArray::list(items.iter().map(Self::to_value))),
            Self::Object(members) => {
                let mut properties = PhpArray::new();
                for (name, member) in members {
                    properties.insert(name.as_str(), member.to_value());
                }
                StdClass::object(properties)
            }
        }
    }

    /// The property or the element `name`, which can be null.
    pub fn get(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(members) => members
                .iter()
                .find_map(|(key, member)| (key == name).then_some(member)),
            _ => None,
        }
    }

    /// As [`Self::get`], also for the index of a list.
    pub fn element(&self, name: &str) -> Option<&Self> {
        let Self::List(items) = self else {
            return self.get(name);
        };
        let index: usize = name.parse().ok()?;
        if index.to_string() == name {
            items.get(index)
        } else {
            None
        }
    }

    /// `isset($node->name) ? $node->name : null`.
    pub fn set(&self, name: &str) -> Option<&Self> {
        self.get(name)
            .filter(|member| !matches!(member, Self::Null))
    }

    /// `foreach ($node as $key => $value)`.
    pub fn entries(&self) -> Vec<(String, &Self)> {
        match self {
            Self::List(items) => items
                .iter()
                .enumerate()
                .map(|(i, item)| (i.to_string(), item))
                .collect(),
            Self::Object(members) => members
                .iter()
                .map(|(name, member)| (name.clone(), member))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub const fn is_object(&self) -> bool {
        matches!(self, Self::Object(_) | Self::Undefined)
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Self::List(items) => !items.is_empty(),
            Self::Object(_) | Self::Undefined => true,
            node => node.to_value().is_truthy(),
        }
    }

    /// The node in a PHP text.
    pub fn text(&self) -> String {
        self.to_value().to_php_string().map_or_else(
            || "Array".to_owned(),
            |text| text.to_string_lossy().into_owned(),
        )
    }

    pub fn json(&self) -> String {
        encode(&self.to_value(), 0, 512)
            .ok()
            .and_then(|encoded| encoded.json)
            .unwrap_or_default()
    }

    /// `$this < $other`.
    pub fn less(&self, other: &Self) -> bool {
        ops::less(&self.to_value(), &other.to_value())
    }

    /// `===`: an object is identical only to itself.
    pub fn identical(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Object(_), _) | (_, Self::Object(_)) => false,
            (Self::List(items), Self::List(others)) => {
                items.len() == others.len()
                    && items
                        .iter()
                        .zip(others)
                        .all(|(item, other)| item.identical(other))
            }
            (one, other) => one == other,
        }
    }

    /// `==`.
    pub fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Object(members), Self::Object(others)) => {
                members.len() == others.len()
                    && members.iter().all(|(name, member)| {
                        other.get(name).is_some_and(|other| member.equals(other))
                    })
            }
            (Self::List(items), Self::List(others)) => {
                items.len() == others.len()
                    && items
                        .iter()
                        .zip(others)
                        .all(|(item, other)| item.equals(other))
            }
            (one, other) => loose_equals(&one.to_value(), &other.to_value()),
        }
    }

    /// `gettype()`.
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "NULL",
            Self::Bool(_) => "boolean",
            Self::Int(_) => "integer",
            Self::Float(_) => "double",
            Self::Text(_) => "string",
            Self::List(_) => "array",
            Self::Object(_) | Self::Undefined => "object",
        }
    }
}
