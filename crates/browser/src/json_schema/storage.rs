//! Upstream: justinrainbow/json-schema src/JsonSchema/SchemaStorage.php

use std::borrow::Cow;
use std::cell::RefCell;

use php2rs_compatibility_tools::value::Thrown;

use super::node::Node;
use super::pointer::JsonPointer;
use super::uri::{resolve, retrieve};
use crate::Result;

/// The URI of the schema that the caller gave.
pub const PROVIDED_SCHEMA_URI: &str = "internal://provided-schema/";

/// The number of `$ref` that can name each other. PHP has no limit: it goes
/// on until its memory is used.
const MAX_REFERENCES: usize = 100;

/// The schemas by their URI, with the full URI in each `$ref`.
#[derive(Default)]
pub struct SchemaStorage {
    schemas: RefCell<Vec<(String, Node)>>,
}

impl SchemaStorage {
    pub fn add_schema(&self, id: &str, mut schema: Node) -> Result<()> {
        expand_refs(&mut schema, id)?;
        self.schemas.borrow_mut().push((id.to_owned(), schema));

        Ok(())
    }

    pub fn schema(&self, id: &str) -> Result<Node> {
        if let Some(schema) = self.known(id) {
            return Ok(schema);
        }
        self.add_schema(id, retrieve(id, None)?)?;

        Ok(self.known(id).unwrap_or(Node::Null))
    }

    fn known(&self, id: &str) -> Option<Node> {
        let schemas = self.schemas.borrow();
        schemas
            .iter()
            .find_map(|(known, schema)| (known == id).then(|| schema.clone()))
    }

    /// `resolveRefSchema($refSchema)`: the schema, with that of its `$ref`.
    pub fn resolve<'a>(&self, schema: &'a Node) -> Result<Cow<'a, Node>> {
        self.resolve_schema(schema, 0)
    }

    fn resolve_schema<'a>(&self, schema: &'a Node, depth: usize) -> Result<Cow<'a, Node>> {
        let (Node::Object(members), Some(Node::Text(reference))) = (schema, schema.get("$ref"))
        else {
            return Ok(Cow::Borrowed(schema));
        };
        if depth > MAX_REFERENCES {
            return Err(unresolvable(format!(
                "The reference {reference} names itself"
            )));
        }
        let target = self.resolve_ref(reference, depth + 1)?;
        let Node::Object(others) = target else {
            return Err(Thrown::new(
                "TypeError",
                format!(
                    "get_object_vars(): Argument #1 ($object) must be of type object, {} given",
                    target.to_value().debug_type()
                ),
                0,
            ));
        };
        let mut members: Vec<_> = members
            .iter()
            .filter(|(name, _)| name != "$ref")
            .cloned()
            .collect();
        for (name, member) in others {
            if name != "$ref" && !members.iter().any(|(known, _)| *known == name) {
                members.push((name, member));
            }
        }

        Ok(Cow::Owned(Node::Object(members)))
    }

    fn resolve_ref(&self, reference: &str, depth: usize) -> Result<Node> {
        let pointer = JsonPointer::new(reference);
        if pointer.file.is_empty() {
            return Err(unresolvable(format!(
                "Could not resolve fragment '{}': no file is defined",
                pointer.path_text()
            )));
        }

        let mut schema = self.schema(&pointer.file)?;
        for name in &pointer.path {
            let Some(member) = schema.element(name) else {
                return Err(unresolvable(format!(
                    "File: {} is found, but could not resolve fragment: {}",
                    pointer.file,
                    pointer.path_text()
                )));
            };
            let member = self.resolve_schema(member, depth)?.into_owned();
            schema = member;
        }

        Ok(schema)
    }
}

fn unresolvable(message: String) -> Thrown {
    Thrown::new(
        "JsonSchema\\Exception\\UnresolvableJsonPointerException",
        message,
        0,
    )
}

fn expand_refs(schema: &mut Node, base: &str) -> Result<()> {
    let base = match schema.get("id") {
        Some(Node::Text(id)) if id != base => resolve(id, Some(base))?,
        _ => base.to_owned(),
    };
    match schema {
        Node::List(items) => items
            .iter_mut()
            .try_for_each(|item| expand_refs(item, &base)),
        Node::Object(members) => {
            for (name, member) in members {
                if let (true, Node::Text(reference)) = (name == "$ref", &*member) {
                    let pointer = JsonPointer::new(&resolve(reference, Some(&base))?);
                    *member = Node::Text(pointer.text());
                } else {
                    expand_refs(member, &base)?;
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
