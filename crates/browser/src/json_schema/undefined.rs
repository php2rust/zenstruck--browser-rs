//! Upstream: justinrainbow/json-schema src/JsonSchema/Constraints/UndefinedConstraint.php src/JsonSchema/Constraints/EnumConstraint.php src/JsonSchema/Constraints/StringConstraint.php

use std::mem;

use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::numeric::is_numeric;

use super::node::Node;
use super::pointer::{JsonPointer, Segment};
use super::uri::retrieve;
use super::{Checker, Errors, error};
use crate::Result;

impl Checker {
    /// `checkUndefined($value, $schema, $path, $i)`: all constraints of
    /// `schema`.
    pub fn undefined(
        &self,
        value: &Node,
        schema: &Node,
        path: &JsonPointer,
        i: &Segment,
    ) -> Result<Errors> {
        let schema = self.storage.resolve(schema)?;
        if !matches!(&*schema, Node::Object(_)) {
            return Ok(Errors::new());
        }
        let path = path.with(i);
        let mut errors = Errors::new();

        // check special properties
        self.common_properties(value, &schema, &path, i, &mut errors)?;
        // check allOf, anyOf, and oneOf properties
        self.of_properties(value, &schema, &path, &mut errors)?;
        // check known types
        self.types(value, &schema, &path, i, &mut errors)?;

        Ok(errors)
    }

    fn types(
        &self,
        value: &Node,
        schema: &Node,
        path: &JsonPointer,
        i: &Segment,
        errors: &mut Errors,
    ) -> Result<()> {
        match value {
            Node::List(items) => {
                errors.extend(self.collection(items, schema, path, i)?);
                // an empty array can be an object
                if items.is_empty() {
                    errors.extend(self.object(value, schema, path)?);
                }
            }
            Node::Object(_) => errors.extend(self.object(value, schema, path)?),
            Node::Text(text) => {
                errors.extend(string(text, value, schema, path));
                if is_numeric(text.as_bytes()) {
                    errors.extend(super::number::check(value, schema, path)?);
                }
            }
            Node::Int(_) | Node::Float(_) => {
                errors.extend(super::number::check(value, schema, path)?);
            }
            Node::Null | Node::Bool(_) | Node::Undefined => {}
        }
        // check enum
        if let Some(values) = schema.set("enum") {
            errors.extend(enumeration(value, schema, values, path));
        }

        Ok(())
    }

    fn common_properties(
        &self,
        value: &Node,
        schema: &Node,
        path: &JsonPointer,
        i: &Segment,
        errors: &mut Errors,
    ) -> Result<()> {
        // if it extends another schema, it must pass that schema as well
        match schema.set("extends") {
            Some(Node::Text(uri)) => {
                let id = schema.set("id").map_or_default(Node::text);
                errors.extend(self.undefined(value, &retrieve(&id, Some(uri))?, path, i)?);
            }
            Some(Node::List(schemas)) => {
                for extends in schemas {
                    errors.extend(self.undefined(value, extends, path, i)?);
                }
            }
            Some(extends) => errors.extend(self.undefined(value, extends, path, i)?),
            None => {}
        }

        // Verify required values
        let is_undefined = *value == Node::Undefined;
        if value.is_object() {
            match schema.set("required") {
                // Draft 4 - Required is an array of strings - e.g. "required": ["foo", ...]
                Some(Node::List(names)) if !is_undefined => {
                    for name in names.iter().map(Node::text) {
                        if value.get(&name).is_none() {
                            let message = format!("The property {name} is required");
                            let path = path.with(&Segment::Name(name));
                            errors.push(error(&path, message, "required", None));
                        }
                    }
                }
                // Draft 3 - Required attribute - e.g. "foo": {"type": "string", "required": true}
                Some(required) if !matches!(required, Node::List(_)) => {
                    if required.is_truthy() && is_undefined {
                        let name = path.path.last().map_or_default(String::as_str);
                        let message = format!("The property {name} is required");
                        errors.push(error(path, message, "required", None));
                    }
                }
                // if the value is both undefined and not required, skip remaining checks
                // in this method which assume an actual, defined instance when validating.
                _ if is_undefined => return Ok(()),
                _ => {}
            }
        }

        // Verify type
        if !is_undefined {
            errors.extend(self.type_of(value, schema.set("type"), path)?);
        }

        // Verify disallowed items
        if let Some(disallow) = schema.set("disallow")
            && self.type_of(value, Some(disallow), path)?.is_empty()
        {
            // if no new errors were raised it must be a disallowed value
            errors.push(error(
                path,
                "Disallowed value was matched".to_owned(),
                "disallow",
                None,
            ));
        }

        if let Some(not) = schema.set("not")
            && self.undefined(value, not, path, i)?.is_empty()
        {
            // if no new errors were raised then the instance validated against the "not" schema
            let message = "Matched a schema which it should not".to_owned();
            errors.push(error(path, message, "not", None));
        }

        // Verify that dependencies are met
        if let Some(dependencies) = schema.set("dependencies")
            && value.is_object()
        {
            self.dependencies(value, dependencies, path, errors)?;
        }

        Ok(())
    }

    fn of_properties(
        &self,
        value: &Node,
        schema: &Node,
        path: &JsonPointer,
        errors: &mut Errors,
    ) -> Result<()> {
        if *value == Node::Undefined {
            return Ok(());
        }

        if let Some(schemas) = schema.set("allOf") {
            let before = errors.len();
            for (_, all_of) in schemas.entries() {
                errors.extend(self.undefined(value, all_of, path, &Segment::None)?);
            }
            if errors.len() > before {
                errors.push(error(
                    path,
                    "Failed to match all schemas".to_owned(),
                    "allOf",
                    None,
                ));
            }
        }

        if let Some(schemas) = schema.set("anyOf") {
            let mut found = Errors::new();
            let mut is_valid = false;
            for (_, any_of) in schemas.entries() {
                let new = self.undefined(value, any_of, path, &Segment::None)?;
                if new.is_empty() {
                    is_valid = true;
                    break;
                }
                found.extend(new);
            }
            if !is_valid {
                errors.extend(found);
                let message = "Failed to match at least one schema".to_owned();
                errors.push(error(path, message, "anyOf", None));
            }
        }

        if let Some(schemas) = schema.set("oneOf") {
            let mut found = Errors::new();
            let mut matched = 0;
            let mut last = Errors::new();
            for (_, one_of) in schemas.entries() {
                last = self.undefined(value, one_of, path, &Segment::None)?;
                if last.is_empty() {
                    matched += 1;
                }
                found.extend(last.iter().cloned());
            }
            if matched != 1 {
                // The errors of the last schema stay, before those of all schemas.
                if !schemas.entries().is_empty() {
                    let start = mem::replace(errors, last);
                    errors.extend(found);
                    errors.extend(start);
                }
                let message = "Failed to match exactly one schema".to_owned();
                errors.push(error(path, message, "oneOf", None));
            }
        }

        Ok(())
    }

    fn dependencies(
        &self,
        value: &Node,
        dependencies: &Node,
        path: &JsonPointer,
        errors: &mut Errors,
    ) -> Result<()> {
        let missing = |key: &str, name: &Node| {
            let name = name.text();
            value.get(&name).is_none().then(|| {
                let message = format!("{key} depends on {name} and {name} is missing");
                error(path, message, "dependencies", None)
            })
        };
        for (key, dependency) in dependencies.entries() {
            if value.get(&key).is_none() {
                continue;
            }
            match dependency {
                // Draft 3 string is allowed - e.g. "dependencies": {"bar": "foo"}
                Node::Text(_) => errors.extend(missing(&key, dependency)),
                // Draft 4 must be an array - e.g. "dependencies": {"bar": ["foo"]}
                Node::List(names) => {
                    errors.extend(names.iter().filter_map(|name| missing(&key, name)));
                }
                // Schema - e.g. "dependencies": {"bar": {"properties": {"foo": {...}}}}
                Node::Object(_) => {
                    errors.extend(self.undefined(value, dependency, path, &Segment::None)?);
                }
                _ => {}
            }
        }

        Ok(())
    }
}

/// `EnumConstraint::check()`.
fn enumeration(
    value: &Node,
    schema: &Node,
    values: &Node,
    path: &JsonPointer,
) -> Option<super::PhpArray> {
    // Only validate enum if the attribute exists
    if *value == Node::Undefined && !schema.set("required").is_some_and(Node::is_truthy) {
        return None;
    }
    let found = values.entries().into_iter().any(|(_, candidate)| {
        if matches!((value, candidate), (Node::Object(_), Node::Object(_))) {
            value.equals(candidate)
        } else {
            value.type_name() == candidate.type_name() && value.identical(candidate)
        }
    });
    if found {
        return None;
    }
    let message = format!("Does not have a value in the enumeration {}", values.json());

    Some(error(path, message, "enum", Some(values)))
}

/// `StringConstraint::check()`.
fn string(text: &str, value: &Node, schema: &Node, path: &JsonPointer) -> Errors {
    let mut errors = Errors::new();
    let length = Node::Int(i64::try_from(text.chars().count()).unwrap_or(i64::MAX));

    // Verify maxLength
    if let Some(max) = schema.set("maxLength").filter(|max| max.less(&length)) {
        let message = format!("Must be at most {} characters long", max.text());
        errors.push(error(path, message, "maxLength", Some(max)));
    }
    // verify minLength
    if let Some(min) = schema.set("minLength").filter(|min| length.less(min)) {
        let message = format!("Must be at least {} characters long", min.text());
        errors.push(error(path, message, "minLength", Some(min)));
    }
    // Verify a regex pattern
    if let Some(pattern) = schema.set("pattern") {
        let regex = format!("#{}#u", pattern.text().replace('#', "\\#"));
        let matches = Pcre::new(regex.as_bytes())
            .is_ok_and(|regex| regex.is_match(text.as_bytes()).unwrap_or(false));
        if !matches {
            let message = format!("Does not match the regex pattern {}", pattern.text());
            errors.push(error(path, message, "pattern", Some(pattern)));
        }
    }
    errors.extend(super::format::check(value, schema, path));

    errors
}
