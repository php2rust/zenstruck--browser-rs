//! `JmesPath\search()`: the values of a decoded JSON document that a
//! [JMESPath](https://jmespath.org/) expression selects.
//!
//! The data holds what `json_decode($json, true)` gives: scalars, `null` and
//! arrays. PHP's version also takes `stdClass` and `ArrayAccess` objects.
//!
//! Upstream: mtdowling/jmespath.php src/JmesPath.php src/AstRuntime.php src/Env.php

mod functions;
mod interpreter;
mod lexer;
mod parser;
mod utils;

use php2rs_compatibility_tools::value::{Thrown, Value};

/// `search($expression, $data)`.
///
/// # Errors
///
/// `JmesPath\SyntaxErrorException` for an expression that is not valid, and
/// `RuntimeException` for a call with the wrong arguments, an unknown
/// function or an undefined variable.
pub fn search(expression: &str, data: &Value) -> Result<Value, Thrown> {
    let node = parser::parse(expression)?;

    interpreter::Interpreter::default().dispatch(&node, data)
}

pub(crate) fn runtime(message: impl Into<String>) -> Thrown {
    Thrown::new("RuntimeException", message.into(), 0)
}
