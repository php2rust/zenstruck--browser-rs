//! Upstream: justinrainbow/json-schema src/JsonSchema/Constraints/CollectionConstraint.php

use std::collections::HashSet;

use php2rs_compatibility_tools::value::Thrown;

use super::node::Node;
use super::pointer::{JsonPointer, Segment};
use super::{Checker, Errors, error};
use crate::Result;

impl Checker {
    pub fn collection(
        &self,
        items: &[Node],
        schema: &Node,
        path: &JsonPointer,
        i: &Segment,
    ) -> Result<Errors> {
        let mut errors = Errors::new();
        let count = Node::Int(i64::try_from(items.len()).unwrap_or(i64::MAX));

        // Verify minItems
        if let Some(min) = schema.set("minItems").filter(|min| count.less(min)) {
            let message = format!(
                "There must be a minimum of {} items in the array",
                min.text()
            );
            errors.push(error(path, message, "minItems", Some(min)));
        }
        // Verify maxItems
        if let Some(max) = schema.set("maxItems").filter(|max| max.less(&count)) {
            let message = format!(
                "There must be a maximum of {} items in the array",
                max.text()
            );
            errors.push(error(path, message, "maxItems", Some(max)));
        }
        // Verify uniqueItems
        if schema.set("uniqueItems").is_some_and(Node::is_truthy) {
            let unique: HashSet<_> = items.iter().map(|item| format!("{item:?}")).collect();
            if unique.len() != items.len() {
                let message = "There are no duplicates allowed in the array".to_owned();
                errors.push(error(path, message, "uniqueItems", None));
            }
        }
        // Verify items
        match schema.set("items") {
            None => Ok(errors),
            Some(definition @ Node::Object(_)) => {
                self.same_items(items, definition, schema, path, errors)
            }
            Some(definitions) => self.each_item(items, definitions, schema, (path, i), errors),
        }
    }

    /// One type definition for the whole array.
    fn same_items(
        &self,
        items: &[Node],
        definition: &Node,
        schema: &Node,
        path: &JsonPointer,
        mut errors: Errors,
    ) -> Result<Errors> {
        // PHP keeps this one from an item to the next.
        let mut second: Option<Errors> = None;
        for (k, item) in items.iter().enumerate() {
            let k = Segment::Index(k);
            let init = errors.clone();
            // First check if its defined in "items"
            errors.extend(self.undefined(item, definition, path, &k)?);

            // Recheck with "additionalItems" if the first test fails
            if init.len() < errors.len()
                && let Some(additional) = schema
                    .set("additionalItems")
                    .filter(|node| **node != Node::Bool(false))
            {
                second = Some(errors.clone());
                errors.extend(self.undefined(item, additional, path, &k)?);
            }

            // Reset errors if needed
            if let Some(second) = &second {
                if second.len() < errors.len() {
                    errors.clone_from(second);
                } else if second.len() == errors.len() {
                    errors = init;
                }
            }
        }

        Ok(errors)
    }

    /// Defined item type definitions.
    fn each_item(
        &self,
        items: &[Node],
        definitions: &Node,
        schema: &Node,
        (path, i): (&JsonPointer, &Segment),
        mut errors: Errors,
    ) -> Result<Errors> {
        let Node::List(definitions) = definitions else {
            if items.is_empty() {
                return Ok(errors);
            }
            return Err(Thrown::new(
                "TypeError",
                format!(
                    "array_key_exists(): Argument #2 ($array) must be of type array, {} given",
                    definitions.to_value().debug_type()
                ),
                0,
            ));
        };
        for (k, item) in items.iter().enumerate() {
            let segment = Segment::Index(k);
            if let Some(definition) = definitions.get(k) {
                errors.extend(self.undefined(item, definition, path, &segment)?);
                continue;
            }
            // Additional items
            match schema.get("additionalItems") {
                Some(additional @ Node::Bool(false)) => {
                    let message = format!(
                        "The item {}[{k}] is not defined and the definition does not allow \
                         additional items",
                        i.text()
                    );
                    errors.push(error(path, message, "additionalItems", Some(additional)));
                }
                Some(additional) => {
                    errors.extend(self.undefined(item, additional, path, &segment)?);
                }
                // Should be valid against an empty schema
                None => {}
            }
        }

        // Treat when we have more schema definitions than values, not for empty arrays
        if !items.is_empty() {
            for (k, definition) in definitions.iter().enumerate().skip(items.len()) {
                let k = Segment::Index(k);
                errors.extend(self.undefined(&Node::Undefined, definition, path, &k)?);
            }
        }

        Ok(errors)
    }
}
