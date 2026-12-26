//! The part of justinrainbow/json-schema that checks a document with a
//! schema: the constraints of draft 3 and draft 4, and `$ref`.
//!
//! justinrainbow/json-schema source copyright (c) 2016; distributed under MIT.
//!
//! Upstream: justinrainbow/json-schema src/JsonSchema/Validator.php src/JsonSchema/Constraints/BaseConstraint.php src/JsonSchema/Constraints/Constraint.php src/JsonSchema/Constraints/SchemaConstraint.php src/JsonSchema/Constraints/Factory.php src/JsonSchema/Constraints/TypeCheck/StrictTypeCheck.php

mod collection;
mod format;
mod node;
mod number;
mod object;
mod pointer;
mod storage;
mod r#type;
mod undefined;
mod uri;

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::json::{decode_assoc, decode_object, encode};
use php2rs_compatibility_tools::value::{PhpArray, Value};

use self::node::Node;
use self::pointer::{JsonPointer, Segment};
use self::storage::SchemaStorage;
use crate::Result;
use crate::error::invalid_argument;
use crate::json::json_exception;

/// `Validator::ERROR_DOCUMENT_VALIDATION`: the context of each error.
const DOCUMENT_VALIDATION: i64 = 1;

/// The errors that a constraint found.
type Errors = Vec<PhpArray>;

/// `$validator->validate($document, $schema)`: the errors of `document`,
/// each an array with `property`, `pointer`, `message`, `constraint`,
/// `context` and the values of the constraint.
///
/// # Errors
///
/// The exception for a text that is not JSON, or for a schema that cannot be
/// used.
pub fn validate(document: &str, schema: &str) -> Result<PhpArray> {
    let document =
        Node::from_value(&decode_object(document.as_bytes(), 512, false).map_err(json_exception)?);
    // The browser gives the schema as an array: an empty object is then a list.
    let schema = decode_assoc(schema.as_bytes(), 512, false).map_err(json_exception)?;
    let schema = if let Value::Array(_) = &schema {
        array_to_object(&schema)?
    } else {
        Node::from_value(&schema)
    };

    let uri = schema
        .get("id")
        .map_or_else(|| storage::PROVIDED_SCHEMA_URI.to_owned(), Node::text);
    let checker = Checker {
        storage: SchemaStorage::default(),
    };
    checker.storage.add_schema(&uri, schema)?;
    let schema = checker.storage.schema(&uri)?;
    let errors = checker.undefined(&document, &schema, &JsonPointer::default(), &Segment::None)?;

    let mut unique: Errors = Vec::new();
    for error in errors {
        let value = Value::Array(error);
        if !unique
            .iter()
            .any(|known| loose_equals(&Value::Array(known.clone()), &value))
            && let Value::Array(error) = value
        {
            unique.push(error);
        }
    }

    Ok(PhpArray::list(unique.into_iter().map(Value::Array)))
}

/// `arrayToObjectRecursive($array)`.
fn array_to_object(array: &Value) -> Result<Node> {
    let json = encode(array, 0, 512)
        .ok()
        .and_then(|encoded| encoded.json)
        .unwrap_or_default();
    let node = Node::from_value(
        &decode_object(json.as_bytes(), 512, false)
            .map_err(|_| invalid_argument("Unable to encode schema array as JSON"))?,
    );

    Ok(match node {
        // `(object) $list`
        Node::List(items) => Node::Object(
            items
                .into_iter()
                .enumerate()
                .map(|(i, item)| (i.to_string(), item))
                .collect(),
        ),
        node => node,
    })
}

/// The constraints, over one storage of schemas.
struct Checker {
    storage: SchemaStorage,
}

/// `addError($path, $message, $constraint, $more)`.
fn error(path: &JsonPointer, message: String, constraint: &str, more: Option<&Node>) -> PhpArray {
    let mut error = PhpArray::new();
    error.insert("property", Value::string(path.property_path()));
    error.insert("pointer", Value::string(path.fragment()));
    error.insert("message", Value::string(message));
    error.insert("constraint", Value::string(constraint));
    error.insert("context", Value::Int(DOCUMENT_VALIDATION));
    if let Some(more) = more {
        // The name of the value is the name of its constraint, but for these.
        let name = match constraint {
            "exclusiveMinimum" => "minimum",
            "exclusiveMaximum" => "maximum",
            name => name,
        };
        error.insert(name, more.to_value());
    }

    error
}
