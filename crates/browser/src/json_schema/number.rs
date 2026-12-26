//! Upstream: justinrainbow/json-schema src/JsonSchema/Constraints/NumberConstraint.php

use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{Thrown, ops};

use super::node::Node;
use super::pointer::JsonPointer;
use super::{Errors, error};
use crate::Result;

pub fn check(element: &Node, schema: &Node, path: &JsonPointer) -> Result<Errors> {
    let mut errors = Errors::new();

    // Verify minimum
    let minimum = schema.set("minimum");
    let below = |minimum: &Node| {
        let message = format!("Must have a minimum value of {}", minimum.text());
        error(path, message, "minimum", Some(minimum))
    };
    match (schema.set("exclusiveMinimum"), minimum) {
        (Some(exclusive), Some(minimum)) => {
            if exclusive.is_truthy() && !minimum.less(element) {
                let message = format!("Must have a minimum value of {}", minimum.text());
                errors.push(error(path, message, "exclusiveMinimum", Some(minimum)));
            } else if element.less(minimum) {
                errors.push(below(minimum));
            }
        }
        (Some(_), None) => {
            let message = "Use of exclusiveMinimum requires presence of minimum".to_owned();
            errors.push(error(path, message, "missingMinimum", None));
        }
        (None, Some(minimum)) if element.less(minimum) => errors.push(below(minimum)),
        (None, _) => {}
    }

    // Verify maximum
    let maximum = schema.set("maximum");
    let above = |maximum: &Node| {
        let message = format!("Must have a maximum value of {}", maximum.text());
        error(path, message, "maximum", Some(maximum))
    };
    match (schema.set("exclusiveMaximum"), maximum) {
        (Some(exclusive), Some(maximum)) => {
            if exclusive.is_truthy() && !element.less(maximum) {
                let message = format!("Must have a maximum value of {}", maximum.text());
                errors.push(error(path, message, "exclusiveMaximum", Some(maximum)));
            } else if maximum.less(element) {
                errors.push(above(maximum));
            }
        }
        (Some(_), None) => {
            let message = "Use of exclusiveMaximum requires presence of maximum".to_owned();
            errors.push(error(path, message, "missingMaximum", None));
        }
        (None, Some(maximum)) if maximum.less(element) => errors.push(above(maximum)),
        (None, _) => {}
    }

    // Verify divisibleBy - Draft v3
    if let Some(divisor) = schema.set("divisibleBy")
        && !is_multiple(element, divisor)?
    {
        let message = format!("Is not divisible by {}", divisor.text());
        errors.push(error(path, message, "divisibleBy", Some(divisor)));
    }

    // Verify multipleOf - Draft v4
    if let Some(divisor) = schema.set("multipleOf")
        && !is_multiple(element, divisor)?
    {
        let message = format!("Must be a multiple of {}", divisor.text());
        errors.push(error(path, message, "multipleOf", Some(divisor)));
    }

    errors.extend(super::format::check(element, schema, path));

    Ok(errors)
}

fn is_multiple(element: &Node, divisor: &Node) -> Result<bool> {
    let element = ops::to_float(&element.to_value());
    let divisor = ops::to_float(&divisor.to_value());
    if divisor == 0.0 {
        return Err(Thrown::new("DivisionByZeroError", "Division by zero", 0));
    }
    #[expect(clippy::suboptimal_flops, reason = "PHP rounds the product")]
    let modulus = element - round(element / divisor, 0) * divisor;
    let precision = 0.000_000_000_1;

    Ok(-precision < modulus && modulus < precision)
}
