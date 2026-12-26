//! Upstream: justinrainbow/json-schema src/JsonSchema/Constraints/TypeConstraint.php

use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::string::ucfirst;
use symfony_var_exporter::VarExporter;

use super::node::Node;
use super::pointer::{JsonPointer, Segment};
use super::{Checker, Errors, error};
use crate::Result;

/// The types with their names in a message. Every value is of the type `any`.
const WORDING: &[(&str, &str)] = &[
    ("integer", "an integer"),
    ("number", "a number"),
    ("boolean", "a boolean"),
    ("object", "an object"),
    ("array", "an array"),
    ("string", "a string"),
    ("null", "a null"),
    ("any", ""),
    ("0", ""),
];

impl Checker {
    /// `checkType($value, $schema, $path)`, with the `type` of the schema.
    pub fn type_of(
        &self,
        value: &Node,
        expected: Option<&Node>,
        path: &JsonPointer,
    ) -> Result<Errors> {
        let mut words = Vec::new();
        let is_valid = match expected {
            None => true,
            Some(Node::List(types)) => self.any_type(value, types, &mut words, path)?,
            Some(schema @ Node::Object(_)) => {
                return self.undefined(value, schema, path, &Segment::None);
            }
            Some(name) => {
                let is_valid = is_type(value, name)?;
                if !is_valid {
                    words.push(wording(name)?);
                }
                is_valid
            }
        };
        if is_valid {
            return Ok(Errors::new());
        }

        let found = ucfirst(value.type_name().as_bytes());
        let words = match words.split_last() {
            Some((last, first)) if !first.is_empty() => format!("{} or {last}", first.join(", ")),
            _ => words.join(", "),
        };
        let message = format!(
            "{} value found, but {words} is required",
            String::from_utf8_lossy(&found)
        );

        Ok(vec![error(path, message, "type", None)])
    }

    fn any_type(
        &self,
        value: &Node,
        types: &[Node],
        words: &mut Vec<&'static str>,
        path: &JsonPointer,
    ) -> Result<bool> {
        let mut is_valid = false;
        for name in types {
            if matches!(name, Node::Object(_)) {
                if !is_valid {
                    is_valid = self.type_of(value, Some(name), path)?.is_empty();
                    words.push("an object");
                }
            } else {
                words.push(wording(name)?);
                is_valid = is_valid || is_type(value, name)?;
            }
        }

        Ok(is_valid)
    }
}

/// `validateTypeNameWording($type)`, and the words.
fn wording(name: &Node) -> Result<&'static str> {
    if matches!(name, Node::List(_)) {
        let message = "array_key_exists(): Argument #1 ($key) must be a valid array offset type";
        return Err(Thrown::new("TypeError", message, 0));
    }
    let text = name.text();
    let words = WORDING
        .iter()
        .find_map(|(known, words)| (*known == text).then_some(*words));

    words.ok_or_else(|| {
        let expected: Vec<_> = WORDING
            .iter()
            .map(|(_, words)| *words)
            .filter(|words| !words.is_empty())
            .collect();
        Thrown::new(
            "UnexpectedValueException",
            format!(
                "No wording for {} available, expected wordings are: [{}]",
                VarExporter::export(&name.to_value()).unwrap_or_default(),
                expected.join(", ")
            ),
            0,
        )
    })
}

fn is_type(value: &Node, name: &Node) -> Result<bool> {
    // mostly the case for inline schema
    if !name.is_truthy() {
        return Ok(true);
    }
    let name = name.text();

    Ok(match name.as_str() {
        "any" => true,
        "object" => value.is_object(),
        "array" => matches!(value, Node::List(_)),
        "integer" => matches!(value, Node::Int(_)),
        "number" => matches!(value, Node::Int(_) | Node::Float(_)),
        "boolean" => matches!(value, Node::Bool(_)),
        "string" | "email" => matches!(value, Node::Text(_)),
        "null" => *value == Node::Null,
        _ => {
            let value = if value.is_object() {
                "object".to_owned()
            } else {
                value.text()
            };
            return Err(invalid(format!("{value} is an invalid type for {name}")));
        }
    })
}

fn invalid(message: String) -> Thrown {
    Thrown::new(
        "JsonSchema\\Exception\\InvalidArgumentException",
        message,
        0,
    )
}
