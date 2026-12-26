//! Upstream: justinrainbow/json-schema src/JsonSchema/Constraints/ObjectConstraint.php

use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::compare::loose_equals;

use super::node::Node;
use super::pointer::{JsonPointer, Segment};
use super::{Checker, Errors, error};
use crate::Result;

/// `in_array($name, $names)`: two numbers in texts can be equal.
fn contains(names: &[String], name: &str) -> bool {
    let name = Value::string(name);
    names
        .iter()
        .any(|known| loose_equals(&Value::string(known.as_str()), &name))
}

impl Checker {
    pub fn object(&self, element: &Node, schema: &Node, path: &JsonPointer) -> Result<Errors> {
        let mut errors = Errors::new();

        // validate the element pattern properties
        let matches = match schema.set("patternProperties") {
            Some(patterns) => self.pattern_properties(element, patterns, path, &mut errors)?,
            None => Vec::new(),
        };

        // validate the element properties
        let properties = schema.set("properties");
        for (name, definition) in properties.map_or_default(Node::entries) {
            if matches!(definition, Node::Object(_)) {
                let property = element.get(&name).unwrap_or(&Node::Undefined);
                errors.extend(self.undefined(property, definition, path, &Segment::Name(name))?);
            }
        }

        // validate additional element properties & constraints
        self.element(element, &matches, schema, path, &mut errors)?;

        Ok(errors)
    }

    fn pattern_properties(
        &self,
        element: &Node,
        patterns: &Node,
        path: &JsonPointer,
        errors: &mut Errors,
    ) -> Result<Vec<String>> {
        let mut matches = Vec::new();
        for (pattern, schema) in patterns.entries() {
            // Choose delimiter. Necessary for patterns like ^/ , otherwise you get error
            let delimiter = ['/', '#', '+', '~']
                .into_iter()
                .find(|d| !pattern.contains(*d))
                .unwrap_or('%');

            // Validate the pattern before using it to test for matches
            let Ok(regex) = Pcre::new(format!("{delimiter}{pattern}{delimiter}u").as_bytes())
            else {
                let message = format!("The pattern \"{pattern}\" is invalid");
                errors.push(error(path, message, "pregex", Some(&Node::Text(pattern))));
                continue;
            };
            for (name, value) in element.entries() {
                if regex.is_match(name.as_bytes()).unwrap_or(false) {
                    matches.push(name.clone());
                    if schema.is_truthy() {
                        errors.extend(self.undefined(value, schema, path, &Segment::Name(name))?);
                    }
                }
            }
        }

        Ok(matches)
    }

    fn element(
        &self,
        element: &Node,
        matches: &[String],
        schema: &Node,
        path: &JsonPointer,
        errors: &mut Errors,
    ) -> Result<()> {
        errors.extend(min_max(element, schema, path));

        let properties = schema.set("properties");
        let additional = schema.set("additionalProperties");
        for (name, value) in element.entries() {
            let definition = properties.and_then(|properties| properties.element(&name));
            let is_defined = definition.is_some_and(Node::is_truthy) || contains(matches, &name);

            // no additional properties allowed
            if !is_defined && additional == Some(&Node::Bool(false)) && name != "$schema" {
                let message = format!(
                    "The property {name} is not defined and the definition does not allow \
                     additional properties"
                );
                errors.push(error(path, message, "additionalProp", None));
            }

            // additional properties defined
            if !is_defined && let Some(additional) = additional.filter(|node| node.is_truthy()) {
                let segment = Segment::Name(name.clone());
                errors.extend(self.undefined(value, additional, path, &segment)?);
            }

            // property requires presence of another
            let required = definition.and_then(|definition| definition.element("requires"));
            if let Some(required) = required
                .filter(|required| required.is_truthy())
                .map(Node::text)
                && !element.get(&required).is_some_and(Node::is_truthy)
            {
                let message = format!(
                    "The presence of the property {name} requires that {required} also be present"
                );
                errors.push(error(path, message, "requires", None));
            }

            if let (Node::Object(_), Some(definition)) = (value, definition) {
                errors.extend(min_max(value, definition, path));
            }
        }

        Ok(())
    }
}

/// `validateMinMaxConstraint($element, $objectDefinition, $path)`.
fn min_max(element: &Node, definition: &Node, path: &JsonPointer) -> Errors {
    let mut errors = Errors::new();
    let count = Node::Int(i64::try_from(element.entries().len()).unwrap_or(i64::MAX));
    let limit = |name| definition.set(name).filter(|limit| !limit.is_object());

    // Verify minimum number of properties
    if let Some(min) = limit("minProperties").filter(|min| count.less(min)) {
        let message = format!("Must contain a minimum of {} properties", min.text());
        errors.push(error(path, message, "minProperties", Some(min)));
    }
    // Verify maximum number of properties
    if let Some(max) = limit("maxProperties").filter(|max| max.less(&count)) {
        let message = format!("Must contain no more than {} properties", max.text());
        errors.push(error(path, message, "maxProperties", Some(max)));
    }

    errors
}
